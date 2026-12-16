//! Suite QA independiente de contratos Rust↔TS y mocks locales (Ticket: LOL-004).
//!
//! Autor: QA / DevOps (Sección 3.4 de `AGENTS.md`).
//! Referencia: `docs/architecture/LOL-001-local-telemetry-contracts.md`.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

use serde_json::{Value, json};
use tauri_app_lib::contracts::telemetry::{
    ActivePlayerSnapshot, ConnectionState, DEFAULT_POLL_INTERVAL_MS, GameEvent, GameStats,
    GameflowEvent, GameflowPhase, LiveMatchSnapshot, MAX_POLL_INTERVAL_MS, MIN_POLL_INTERVAL_MS,
    PlayerSummary, TelemetryConfig, TelemetryConnectionStatus, TelemetryError, TelemetryErrorCode,
    TelemetryErrorSource, commands, events,
};
use tauri_app_lib::telemetry::analysis::AnalysisEngine;
use tauri_app_lib::telemetry::lcu::LcuClient;
use tauri_app_lib::telemetry::live_client::LiveClient;
use tauri_app_lib::telemetry::lockfile::parse_lockfile_content;
use tauri_app_lib::telemetry::{build_local_https_client, ensure_loopback_url, validate_config};

/// Levanta un servidor HTTP mock de un solo uso en `127.0.0.1:0` y retorna `(puerto, JoinHandle<String>)`
/// donde el handle devuelve la petición HTTP cruda recibida.
fn spawn_single_http_mock(
    status_line: &'static str,
    extra_headers: &'static str,
    body: String,
) -> (u16, thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback mock server");
    let port = listener.local_addr().expect("local addr").port();

    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept client");
        let mut buf = [0u8; 4096];
        let n = stream.read(&mut buf).unwrap_or(0);
        let request = String::from_utf8_lossy(&buf[..n]).to_string();

        let response = format!(
            "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{extra_headers}Connection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.flush();
        request
    });

    (port, handle)
}

#[test]
fn contract_constants_match_frozen_spec() {
    assert_eq!(MIN_POLL_INTERVAL_MS, 250);
    assert_eq!(DEFAULT_POLL_INTERVAL_MS, 500);
    assert_eq!(MAX_POLL_INTERVAL_MS, 5000);

    assert_eq!(commands::GET_STATUS, "telemetry_get_status");
    assert_eq!(commands::GET_SNAPSHOT, "telemetry_get_snapshot");
    assert_eq!(commands::START, "telemetry_start");
    assert_eq!(commands::STOP, "telemetry_stop");
    assert_eq!(commands::UPDATE_CONFIG, "telemetry_update_config");

    assert_eq!(events::CONNECTION_CHANGED, "lol:connection_changed");
    assert_eq!(events::GAMEFLOW_CHANGED, "lol:gameflow_changed");
    assert_eq!(events::LIVE_SNAPSHOT_UPDATED, "lol:live_snapshot_updated");
    assert_eq!(events::GAME_EVENT, "lol:game_event");
    assert_eq!(events::TELEMETRY_ERROR, "lol:telemetry_error");
}

#[test]
fn contract_enums_serialize_to_exact_typescript_union_literals() {
    let states = [
        (ConnectionState::Disconnected, "disconnected"),
        (ConnectionState::Searching, "searching"),
        (ConnectionState::Connected, "connected"),
        (ConnectionState::Error, "error"),
    ];
    for (variant, expected) in states {
        assert_eq!(serde_json::to_value(&variant).unwrap(), json!(expected));
    }

    let phases = [
        (GameflowPhase::None, "None"),
        (GameflowPhase::Lobby, "Lobby"),
        (GameflowPhase::Matchmaking, "Matchmaking"),
        (GameflowPhase::ReadyCheck, "ReadyCheck"),
        (GameflowPhase::ChampSelect, "ChampSelect"),
        (GameflowPhase::GameStart, "GameStart"),
        (GameflowPhase::InProgress, "InProgress"),
        (GameflowPhase::Reconnect, "Reconnect"),
        (GameflowPhase::WaitingForStats, "WaitingForStats"),
        (GameflowPhase::PreEndOfGame, "PreEndOfGame"),
        (GameflowPhase::EndOfGame, "EndOfGame"),
    ];
    for (variant, expected) in phases {
        assert_eq!(serde_json::to_value(&variant).unwrap(), json!(expected));
    }

    let error_codes = [
        (TelemetryErrorCode::LockfileNotFound, "LOCKFILE_NOT_FOUND"),
        (TelemetryErrorCode::LcuUnreachable, "LCU_UNREACHABLE"),
        (TelemetryErrorCode::LcuAuthFailed, "LCU_AUTH_FAILED"),
        (
            TelemetryErrorCode::LiveClientUnreachable,
            "LIVE_CLIENT_UNREACHABLE",
        ),
        (TelemetryErrorCode::ParseError, "PARSE_ERROR"),
        (TelemetryErrorCode::InvalidConfig, "INVALID_CONFIG"),
        (TelemetryErrorCode::InternalError, "INTERNAL_ERROR"),
    ];
    for (variant, expected) in error_codes {
        assert_eq!(serde_json::to_value(&variant).unwrap(), json!(expected));
    }

    let error_sources = [
        (TelemetryErrorSource::Lcu, "lcu"),
        (TelemetryErrorSource::LiveClient, "live_client"),
        (TelemetryErrorSource::Config, "config"),
        (TelemetryErrorSource::Internal, "internal"),
    ];
    for (variant, expected) in error_sources {
        assert_eq!(serde_json::to_value(&variant).unwrap(), json!(expected));
    }
}

#[test]
fn contract_dtos_roundtrip_with_camel_case_json_for_typescript() {
    let config = TelemetryConfig::default();
    let cfg_json: Value = serde_json::to_value(&config).unwrap();
    assert_eq!(
        cfg_json,
        json!({
            "pollIntervalMs": 500,
            "autoStart": true,
            "enableLcu": true,
            "enableLiveClient": true,
            "customLockfilePath": null
        })
    );
    assert_eq!(
        serde_json::from_value::<TelemetryConfig>(cfg_json).unwrap(),
        config
    );

    let status = TelemetryConnectionStatus {
        lcu_state: ConnectionState::Connected,
        live_client_state: ConnectionState::Searching,
        gameflow_phase: GameflowPhase::ChampSelect,
        is_running: true,
        active_poll_interval_ms: 500,
        last_updated_ms: 1700000000000,
    };
    let status_json = serde_json::to_value(&status).unwrap();
    assert_eq!(status_json["lcuState"], "connected");
    assert_eq!(status_json["liveClientState"], "searching");
    assert_eq!(status_json["gameflowPhase"], "ChampSelect");
    assert_eq!(status_json["isRunning"], true);
    assert_eq!(status_json["activePollIntervalMs"], 500);
    assert_eq!(status_json["lastUpdatedMs"], 1700000000000u64);

    let gf_event = GameflowEvent {
        previous_phase: GameflowPhase::Lobby,
        current_phase: GameflowPhase::InProgress,
        timestamp_ms: 1700000001000,
    };
    let gf_json = serde_json::to_value(&gf_event).unwrap();
    assert_eq!(
        gf_json,
        json!({
            "previousPhase": "Lobby",
            "currentPhase": "InProgress",
            "timestampMs": 1700000001000u64
        })
    );

    let snapshot = LiveMatchSnapshot {
        timestamp_ms: 1700000002000,
        game_stats: GameStats {
            game_mode: "CLASSIC".to_string(),
            game_time_sec: 900.5,
            map_name: "Map11".to_string(),
            map_number: 11,
        },
        active_player: ActivePlayerSnapshot {
            riot_id: "Summoner#LAN".to_string(),
            champion_name: "Ahri".to_string(),
            level: 11,
            current_gold: 1450.5,
            current_health: 1100.0,
            max_health: 1300.0,
            resource_value: 500.0,
            resource_max: 800.0,
            resource_type: "MANA".to_string(),
            attack_damage: 85.0,
            ability_power: 210.0,
            armor: 60.0,
            magic_resist: 44.0,
            move_speed: 385.0,
            kills: 4,
            deaths: 1,
            assists: 5,
            creep_score: 120,
        },
        players: vec![PlayerSummary {
            riot_id: "Summoner#LAN".to_string(),
            champion_name: "Ahri".to_string(),
            team: "ORDER".to_string(),
            position: "MIDDLE".to_string(),
            is_dead: false,
            respawn_timer_sec: 0.0,
            level: 11,
            kills: 4,
            deaths: 1,
            assists: 5,
            creep_score: 120,
            ward_score: 14.5,
            is_active_player: true,
        }],
        recent_events: vec![GameEvent {
            event_id: 1,
            event_name: "ChampionKill".to_string(),
            event_time_sec: 310.2,
            killer_name: Some("Summoner#LAN".to_string()),
            victim_name: Some("Enemy#LAN".to_string()),
            assisters: vec!["Ally#LAN".to_string()],
        }],
    };
    let snap_json = serde_json::to_value(&snapshot).unwrap();
    assert_eq!(snap_json["gameStats"]["gameTimeSec"], 900.5);
    assert_eq!(snap_json["activePlayer"]["riotId"], "Summoner#LAN");
    assert_eq!(snap_json["players"][0]["isActivePlayer"], true);
    assert_eq!(snap_json["recentEvents"][0]["eventId"], 1);
    assert_eq!(
        serde_json::from_value::<LiveMatchSnapshot>(snap_json).unwrap(),
        snapshot
    );

    let err = TelemetryError {
        code: TelemetryErrorCode::InvalidConfig,
        source: TelemetryErrorSource::Config,
        message: "pollIntervalMs out of range".to_string(),
        recoverable: true,
        timestamp_ms: 1700000003000,
    };
    let err_json = serde_json::to_value(&err).unwrap();
    assert_eq!(
        err_json,
        json!({
            "code": "INVALID_CONFIG",
            "source": "config",
            "message": "pollIntervalMs out of range",
            "recoverable": true,
            "timestampMs": 1700000003000u64
        })
    );
}

#[tokio::test]
async fn mock_lcu_server_validates_basic_auth_and_parses_gameflow_phase() {
    let (port, handle) = spawn_single_http_mock("200 OK", "", "\"InProgress\"".to_string());
    let creds = parse_lockfile_content(&format!("LeagueClient:4321:{port}:secretPass123:http"))
        .expect("valid mock lockfile");

    let client = LcuClient::new(build_local_https_client().expect("http client"));
    let phase = client
        .fetch_gameflow_phase_with_creds(&creds)
        .await
        .expect("valid gameflow phase");
    assert_eq!(phase, GameflowPhase::InProgress);

    let raw_request = handle.join().expect("mock server thread");
    assert!(raw_request.starts_with("GET /lol-gameflow/v1/gameflow-phase HTTP/1.1"));
    assert!(
        raw_request
            .to_ascii_lowercase()
            .contains(&format!("authorization: {}", creds.basic_auth_header().to_ascii_lowercase()))
    );
}

#[tokio::test]
async fn mock_lcu_server_maps_unauthorized_to_lcu_auth_failed() {
    let (port, handle) = spawn_single_http_mock("401 Unauthorized", "", "{}".to_string());
    let creds = parse_lockfile_content(&format!("LeagueClient:4321:{port}:wrongPass:http"))
        .expect("valid mock lockfile");

    let client = LcuClient::new(build_local_https_client().expect("http client"));
    let err = client
        .fetch_gameflow_phase_with_creds(&creds)
        .await
        .unwrap_err();
    let _ = handle.join();

    assert_eq!(err.code, TelemetryErrorCode::LcuAuthFailed);
    assert_eq!(err.source, TelemetryErrorSource::Lcu);
    assert!(!err.message.contains("wrongPass"));
}

#[tokio::test]
async fn mock_live_client_server_fetches_and_normalizes_snapshot() {
    let body = r#"{
        "activePlayer": {
            "riotId": "Summoner#LAN",
            "level": 10,
            "currentGold": 1200.0,
            "championStats": {
                "currentHealth": 1000.0,
                "maxHealth": 1250.0,
                "resourceValue": 400.0,
                "resourceMax": 800.0,
                "resourceType": "MANA",
                "attackDamage": 80.0,
                "abilityPower": 190.0,
                "armor": 55.0,
                "magicResist": 42.0,
                "moveSpeed": 380.0
            }
        },
        "allPlayers": [
            {
                "riotId": "Summoner#LAN",
                "championName": "Ahri",
                "team": "ORDER",
                "position": "MIDDLE",
                "isDead": false,
                "respawnTimer": 0.0,
                "level": 10,
                "scores": { "kills": 3, "deaths": 1, "assists": 4, "creepScore": 110, "wardScore": 12.0 }
            }
        ],
        "events": {
            "Events": [
                { "EventID": 0, "EventName": "GameStart", "EventTime": 0.0 }
            ]
        },
        "gameData": {
            "gameMode": "CLASSIC",
            "gameTime": 600.0,
            "mapName": "Map11",
            "mapNumber": 11
        }
    }"#
    .to_string();

    let (port, handle) = spawn_single_http_mock("200 OK", "", body);
    let url = format!("http://127.0.0.1:{port}/liveclientdata/allgamedata");
    let live_client =
        LiveClient::with_endpoint(build_local_https_client().expect("http client"), url)
            .expect("loopback live client");

    let raw = live_client
        .fetch_all_game_data()
        .await
        .expect("live client data");
    let _ = handle.join();

    let mut engine = AnalysisEngine::new();
    let out = engine.process(&raw, 1700000010000);
    assert_eq!(out.snapshot.active_player.riot_id, "Summoner#LAN");
    assert_eq!(out.snapshot.active_player.champion_name, "Ahri");
    assert_eq!(out.snapshot.game_stats.game_mode, "CLASSIC");
    assert_eq!(out.new_events.len(), 1);
    assert_eq!(out.new_events[0].event_name, "GameStart");
}

#[tokio::test]
async fn local_http_client_blocks_redirects_and_non_loopback_targets() {
    assert!(ensure_loopback_url("https://127.0.0.1:2999/liveclientdata/allgamedata").is_ok());
    assert!(ensure_loopback_url("https://riotgames.com/test").is_err());
    assert!(ensure_loopback_url("https://localhost:2999/test").is_err());

    let (port, handle) = spawn_single_http_mock(
        "302 Found",
        "Location: https://example.com/leak\r\n",
        String::new(),
    );
    let url = format!("http://127.0.0.1:{port}/liveclientdata/allgamedata");
    let live_client =
        LiveClient::with_endpoint(build_local_https_client().expect("http client"), url)
            .expect("loopback live client");

    let err = live_client.fetch_all_game_data().await.unwrap_err();
    let _ = handle.join();

    assert_eq!(err.code, TelemetryErrorCode::LiveClientUnreachable);
    assert!(err.message.contains("302"));
}

#[test]
fn telemetry_config_validation_enforces_contract_bounds() {
    let mut cfg = TelemetryConfig::default();
    assert!(validate_config(&cfg).is_ok());

    cfg.poll_interval_ms = 249;
    assert_eq!(
        validate_config(&cfg).unwrap_err().code,
        TelemetryErrorCode::InvalidConfig
    );

    cfg.poll_interval_ms = 5001;
    assert_eq!(
        validate_config(&cfg).unwrap_err().code,
        TelemetryErrorCode::InvalidConfig
    );
}
