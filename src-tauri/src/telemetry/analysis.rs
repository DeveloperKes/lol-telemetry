//! Normalización de snapshots y motor de análisis de partida en Rust (Ticket: LOL-002).
//!
//! Responsabilidades:
//! - Normalizar `RawAllGameData` al contrato congelado `LiveMatchSnapshot`.
//! - Detectar eventos incrementales (`GameEvent`) sin duplicados y reiniciar al cambiar de partida.
//! - Calcular métricas analíticas derivadas en el backend (CS/min, KDA, participación, etc.)
//!   sin alterar los esquemas IPC congelados.

use crate::contracts::telemetry::{
    ActivePlayerSnapshot, GameEvent, GameStats, LiveMatchSnapshot, PlayerSummary,
};
use crate::telemetry::live_client::{RawAllGameData, RawGameEvent, RawPlayer};

/// Máximo de eventos recientes incluidos dentro de `LiveMatchSnapshot.recent_events`.
pub const MAX_RECENT_EVENTS_IN_SNAPSHOT: usize = 25;

/// Métricas analíticas derivadas calculadas en el backend Rust para cada snapshot.
#[derive(Debug, Clone, PartialEq)]
pub struct MatchAnalytics {
    pub cs_per_minute: f64,
    pub kda_ratio: f64,
    pub kill_participation_pct: f64,
    pub health_pct: f64,
    pub resource_pct: f64,
    pub ally_team_kills: u32,
    pub enemy_team_kills: u32,
    pub team_kill_diff: i32,
}

/// Resultado de procesar un payload crudo de Live Client Data.
#[derive(Debug, Clone)]
pub struct AnalysisOutput {
    pub snapshot: LiveMatchSnapshot,
    pub new_events: Vec<GameEvent>,
    pub analytics: MatchAnalytics,
}

/// Motor de análisis y seguimiento incremental de eventos de partida.
#[derive(Debug, Default)]
pub struct AnalysisEngine {
    last_event_id: Option<u64>,
    last_game_time_sec: Option<f64>,
}

impl AnalysisEngine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reinicia el estado incremental al terminar o reiniciar una partida.
    pub fn reset(&mut self) {
        self.last_event_id = None;
        self.last_game_time_sec = None;
    }

    /// Normaliza `RawAllGameData`, extrae nuevos `GameEvent` incrementales y calcula `MatchAnalytics`.
    pub fn process(&mut self, raw: &RawAllGameData, timestamp_ms: u64) -> AnalysisOutput {
        // Detecta reinicio de partida (retroceso significativo de tiempo o reinicio de EventID).
        if let Some(prev_time) = self.last_game_time_sec {
            if raw.game_data.game_time + 1.0 < prev_time {
                self.reset();
            }
        }
        if let (Some(last_id), Some(max_raw_id)) = (
            self.last_event_id,
            raw.events.events.iter().map(|e| e.event_id).max(),
        ) {
            if max_raw_id < last_id {
                self.reset();
            }
        }

        let all_events: Vec<GameEvent> = raw
            .events
            .events
            .iter()
            .map(normalize_game_event)
            .collect();

        let new_events: Vec<GameEvent> = match self.last_event_id {
            Some(last_id) => all_events
                .iter()
                .filter(|ev| ev.event_id > last_id)
                .cloned()
                .collect(),
            None => all_events.clone(),
        };

        if let Some(max_id) = all_events.iter().map(|ev| ev.event_id).max() {
            self.last_event_id = Some(max_id);
        }
        self.last_game_time_sec = Some(raw.game_data.game_time);

        let recent_events = if all_events.len() > MAX_RECENT_EVENTS_IN_SNAPSHOT {
            all_events[all_events.len() - MAX_RECENT_EVENTS_IN_SNAPSHOT..].to_vec()
        } else {
            all_events
        };

        let snapshot = normalize_snapshot(raw, timestamp_ms, recent_events);
        let analytics = compute_match_analytics(&snapshot);

        AnalysisOutput {
            snapshot,
            new_events,
            analytics,
        }
    }
}

fn normalize_game_event(raw: &RawGameEvent) -> GameEvent {
    GameEvent {
        event_id: raw.event_id,
        event_name: raw.event_name.clone(),
        event_time_sec: raw.event_time,
        killer_name: raw.killer_name.clone(),
        victim_name: raw.victim_name.clone(),
        assisters: raw.assisters.clone(),
    }
}

fn matches_active_player(active_riot_id: &str, active_summoner: Option<&str>, player: &RawPlayer) -> bool {
    let player_riot_id = player.resolved_riot_id();
    if !active_riot_id.is_empty() && player_riot_id.eq_ignore_ascii_case(active_riot_id) {
        return true;
    }
    if let (Some(a_sum), Some(p_sum)) = (active_summoner, player.summoner_name.as_deref()) {
        if !a_sum.is_empty() && a_sum.eq_ignore_ascii_case(p_sum) {
            return true;
        }
    }
    false
}

/// Normaliza el payload crudo de Riot a `LiveMatchSnapshot`.
pub fn normalize_snapshot(
    raw: &RawAllGameData,
    timestamp_ms: u64,
    recent_events: Vec<GameEvent>,
) -> LiveMatchSnapshot {
    let active_riot_id = raw.active_player.resolved_riot_id();
    let active_summoner = raw.active_player.summoner_name.as_deref();

    let mut active_champion_name = String::new();
    let mut active_kills = 0u32;
    let mut active_deaths = 0u32;
    let mut active_assists = 0u32;
    let mut active_cs = 0u32;

    let players: Vec<PlayerSummary> = raw
        .all_players
        .iter()
        .map(|p| {
            let is_active = matches_active_player(&active_riot_id, active_summoner, p);
            if is_active {
                active_champion_name = p.champion_name.clone();
                active_kills = p.scores.kills;
                active_deaths = p.scores.deaths;
                active_assists = p.scores.assists;
                active_cs = p.scores.creep_score;
            }

            PlayerSummary {
                riot_id: p.resolved_riot_id(),
                champion_name: p.champion_name.clone(),
                team: p.team.clone(),
                position: p.position.clone(),
                is_dead: p.is_dead,
                respawn_timer_sec: p.respawn_timer,
                level: p.level,
                kills: p.scores.kills,
                deaths: p.scores.deaths,
                assists: p.scores.assists,
                creep_score: p.scores.creep_score,
                ward_score: p.scores.ward_score,
                is_active_player: is_active,
            }
        })
        .collect();

    let stats = &raw.active_player.champion_stats;
    let active_player = ActivePlayerSnapshot {
        riot_id: active_riot_id,
        champion_name: active_champion_name,
        level: raw.active_player.level,
        current_gold: raw.active_player.current_gold,
        current_health: stats.current_health,
        max_health: stats.max_health,
        resource_value: stats.resource_value,
        resource_max: stats.resource_max,
        resource_type: stats.resource_type.clone(),
        attack_damage: stats.attack_damage,
        ability_power: stats.ability_power,
        armor: stats.armor,
        magic_resist: stats.magic_resist,
        move_speed: stats.move_speed,
        kills: active_kills,
        deaths: active_deaths,
        assists: active_assists,
        creep_score: active_cs,
    };

    let game_stats = GameStats {
        game_mode: raw.game_data.game_mode.clone(),
        game_time_sec: raw.game_data.game_time,
        map_name: raw.game_data.map_name.clone(),
        map_number: raw.game_data.map_number,
    };

    LiveMatchSnapshot {
        timestamp_ms,
        game_stats,
        active_player,
        players,
        recent_events,
    }
}

/// Calcula métricas estadísticas en tiempo real a partir de un `LiveMatchSnapshot`.
pub fn compute_match_analytics(snapshot: &LiveMatchSnapshot) -> MatchAnalytics {
    let ap = &snapshot.active_player;
    let minutes = snapshot.game_stats.game_time_sec / 60.0;
    let cs_per_minute = if minutes > 0.0 {
        (ap.creep_score as f64) / minutes
    } else {
        0.0
    };

    let kda_ratio = if ap.deaths == 0 {
        (ap.kills + ap.assists) as f64
    } else {
        ((ap.kills + ap.assists) as f64) / (ap.deaths as f64)
    };

    let health_pct = if ap.max_health > 0.0 {
        ((ap.current_health / ap.max_health) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    let resource_pct = if ap.resource_max > 0.0 {
        ((ap.resource_value / ap.resource_max) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    let active_team = snapshot
        .players
        .iter()
        .find(|p| p.is_active_player)
        .map(|p| p.team.as_str());

    let mut ally_team_kills = 0u32;
    let mut enemy_team_kills = 0u32;

    if let Some(team) = active_team {
        for p in &snapshot.players {
            if p.team == team {
                ally_team_kills += p.kills;
            } else {
                enemy_team_kills += p.kills;
            }
        }
    }

    let kill_participation_pct = if ally_team_kills > 0 {
        (((ap.kills + ap.assists) as f64 / ally_team_kills as f64) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    MatchAnalytics {
        cs_per_minute,
        kda_ratio,
        kill_participation_pct,
        health_pct,
        resource_pct,
        ally_team_kills,
        enemy_team_kills,
        team_kill_diff: (ally_team_kills as i32) - (enemy_team_kills as i32),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::live_client::parse_all_game_data_json;

    const SAMPLE_ALL_GAME_DATA: &str = r#"{
        "activePlayer": {
            "riotId": "Faker#KR1",
            "level": 11,
            "currentGold": 1450.5,
            "championStats": {
                "currentHealth": 900.0,
                "maxHealth": 1200.0,
                "resourceValue": 300.0,
                "resourceMax": 600.0,
                "resourceType": "MANA",
                "attackDamage": 85.0,
                "abilityPower": 210.0,
                "armor": 62.0,
                "magicResist": 44.0,
                "moveSpeed": 385.0
            }
        },
        "allPlayers": [
            {
                "riotId": "Faker#KR1",
                "championName": "Ahri",
                "team": "ORDER",
                "position": "MIDDLE",
                "isDead": false,
                "respawnTimer": 0.0,
                "level": 11,
                "scores": { "kills": 4, "deaths": 1, "assists": 4, "creepScore": 120, "wardScore": 14.5 }
            },
            {
                "riotId": "Ally#KR1",
                "championName": "Lee Sin",
                "team": "ORDER",
                "position": "JUNGLE",
                "isDead": false,
                "respawnTimer": 0.0,
                "level": 10,
                "scores": { "kills": 6, "deaths": 2, "assists": 3, "creepScore": 95, "wardScore": 18.0 }
            },
            {
                "riotId": "Enemy#KR1",
                "championName": "Zed",
                "team": "CHAOS",
                "position": "MIDDLE",
                "isDead": true,
                "respawnTimer": 22.5,
                "level": 10,
                "scores": { "kills": 3, "deaths": 4, "assists": 1, "creepScore": 100, "wardScore": 9.0 }
            }
        ],
        "events": {
            "Events": [
                { "EventID": 0, "EventName": "GameStart", "EventTime": 0.0 },
                { "EventID": 1, "EventName": "ChampionKill", "EventTime": 310.2, "KillerName": "Faker#KR1", "VictimName": "Enemy#KR1", "Assisters": ["Ally#KR1"] }
            ]
        },
        "gameData": {
            "gameMode": "CLASSIC",
            "gameTime": 900.0,
            "mapName": "Map11",
            "mapNumber": 11
        }
    }"#;

    #[test]
    fn normalizes_snapshot_and_computes_analytics() {
        let raw = parse_all_game_data_json(SAMPLE_ALL_GAME_DATA).expect("valid json");
        let mut engine = AnalysisEngine::new();
        let out = engine.process(&raw, 1700000000000);

        assert_eq!(out.snapshot.active_player.riot_id, "Faker#KR1");
        assert_eq!(out.snapshot.active_player.champion_name, "Ahri");
        assert_eq!(out.snapshot.active_player.kills, 4);
        assert_eq!(out.snapshot.active_player.creep_score, 120);
        assert_eq!(out.snapshot.players.len(), 3);
        assert_eq!(out.new_events.len(), 2);

        // 120 CS en 15.0 min = 8.0 CS/min
        assert!((out.analytics.cs_per_minute - 8.0).abs() < 1e-6);
        // (4 + 4) / 1 = 8.0 KDA
        assert!((out.analytics.kda_ratio - 8.0).abs() < 1e-6);
        // 8 / 10 ally kills = 80% KP
        assert!((out.analytics.kill_participation_pct - 80.0).abs() < 1e-6);
        // 900 / 1200 = 75% HP
        assert!((out.analytics.health_pct - 75.0).abs() < 1e-6);
        assert_eq!(out.analytics.team_kill_diff, 7);
    }

    #[test]
    fn emits_events_incrementally_and_resets_on_new_match() {
        let mut raw = parse_all_game_data_json(SAMPLE_ALL_GAME_DATA).expect("valid json");
        let mut engine = AnalysisEngine::new();

        let first = engine.process(&raw, 1000);
        assert_eq!(first.new_events.len(), 2);

        // Sin nuevos eventos
        let second = engine.process(&raw, 1500);
        assert!(second.new_events.is_empty());

        // Nuevo evento con EventID 2
        raw.events.events.push(RawGameEvent {
            event_id: 2,
            event_name: "DragonKill".to_string(),
            event_time: 920.0,
            killer_name: Some("Ally#KR1".to_string()),
            victim_name: None,
            assisters: vec!["Faker#KR1".to_string()],
        });
        raw.game_data.game_time = 925.0;
        let third = engine.process(&raw, 2000);
        assert_eq!(third.new_events.len(), 1);
        assert_eq!(third.new_events[0].event_id, 2);

        // Simula nueva partida (game_time vuelve a 5.0 y eventos reinician en 0)
        raw.game_data.game_time = 5.0;
        raw.events.events.truncate(1);
        let reset_out = engine.process(&raw, 3000);
        assert_eq!(reset_out.new_events.len(), 1);
        assert_eq!(reset_out.new_events[0].event_id, 0);
    }
}
