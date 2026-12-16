//! Cliente Live Client Data API (`https://127.0.0.1:2999/liveclientdata/allgamedata`)
//! (Ticket: LOL-002).
//!
//! Solo lectura sobre `127.0.0.1:2999`, sin acceso a memoria ni inyección.

use serde::Deserialize;

use crate::contracts::telemetry::{TelemetryError, TelemetryErrorCode, TelemetryErrorSource};
use crate::telemetry::{ensure_loopback_url, make_error};

pub const DEFAULT_LIVE_CLIENT_URL: &str = "https://127.0.0.1:2999/liveclientdata/allgamedata";

/// Payload crudo devuelto por `/liveclientdata/allgamedata`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawAllGameData {
    pub active_player: RawActivePlayer,
    #[serde(default)]
    pub all_players: Vec<RawPlayer>,
    #[serde(default)]
    pub events: RawEventsContainer,
    pub game_data: RawGameData,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawActivePlayer {
    #[serde(default)]
    pub riot_id: Option<String>,
    #[serde(default)]
    pub riot_id_game_name: Option<String>,
    #[serde(default)]
    pub riot_id_tag_line: Option<String>,
    #[serde(default)]
    pub summoner_name: Option<String>,
    #[serde(default)]
    pub level: u32,
    #[serde(default)]
    pub current_gold: f64,
    #[serde(default)]
    pub champion_stats: RawChampionStats,
}

impl RawActivePlayer {
    /// Resuelve el Riot ID canónico (`Name#Tag`), con fallback a `summonerName`.
    pub fn resolved_riot_id(&self) -> String {
        if let Some(ref id) = self.riot_id {
            if !id.trim().is_empty() {
                return id.clone();
            }
        }
        if let (Some(name), Some(tag)) = (&self.riot_id_game_name, &self.riot_id_tag_line) {
            if !name.trim().is_empty() {
                return if tag.trim().is_empty() {
                    name.clone()
                } else {
                    format!("{name}#{tag}")
                };
            }
        }
        self.summoner_name.clone().unwrap_or_default()
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawChampionStats {
    #[serde(default)]
    pub current_health: f64,
    #[serde(default)]
    pub max_health: f64,
    #[serde(default)]
    pub resource_value: f64,
    #[serde(default)]
    pub resource_max: f64,
    #[serde(default)]
    pub resource_type: String,
    #[serde(default)]
    pub attack_damage: f64,
    #[serde(default)]
    pub ability_power: f64,
    #[serde(default)]
    pub armor: f64,
    #[serde(default)]
    pub magic_resist: f64,
    #[serde(default)]
    pub move_speed: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawPlayer {
    #[serde(default)]
    pub riot_id: Option<String>,
    #[serde(default)]
    pub riot_id_game_name: Option<String>,
    #[serde(default)]
    pub riot_id_tag_line: Option<String>,
    #[serde(default)]
    pub summoner_name: Option<String>,
    #[serde(default)]
    pub champion_name: String,
    #[serde(default)]
    pub team: String,
    #[serde(default)]
    pub position: String,
    #[serde(default)]
    pub is_dead: bool,
    #[serde(default)]
    pub respawn_timer: f64,
    #[serde(default)]
    pub level: u32,
    #[serde(default)]
    pub scores: RawScores,
}

impl RawPlayer {
    /// Resuelve el Riot ID canónico del jugador, con fallback a `summonerName`.
    pub fn resolved_riot_id(&self) -> String {
        if let Some(ref id) = self.riot_id {
            if !id.trim().is_empty() {
                return id.clone();
            }
        }
        if let (Some(name), Some(tag)) = (&self.riot_id_game_name, &self.riot_id_tag_line) {
            if !name.trim().is_empty() {
                return if tag.trim().is_empty() {
                    name.clone()
                } else {
                    format!("{name}#{tag}")
                };
            }
        }
        self.summoner_name.clone().unwrap_or_default()
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawScores {
    #[serde(default)]
    pub kills: u32,
    #[serde(default)]
    pub deaths: u32,
    #[serde(default)]
    pub assists: u32,
    #[serde(default)]
    pub creep_score: u32,
    #[serde(default)]
    pub ward_score: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RawEventsContainer {
    #[serde(rename = "Events", default)]
    pub events: Vec<RawGameEvent>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawGameEvent {
    #[serde(rename = "EventID")]
    pub event_id: u64,
    #[serde(rename = "EventName")]
    pub event_name: String,
    #[serde(rename = "EventTime")]
    pub event_time: f64,
    #[serde(rename = "KillerName", default)]
    pub killer_name: Option<String>,
    #[serde(rename = "VictimName", default)]
    pub victim_name: Option<String>,
    #[serde(rename = "Assisters", default)]
    pub assisters: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawGameData {
    #[serde(default)]
    pub game_mode: String,
    #[serde(default)]
    pub game_time: f64,
    #[serde(default)]
    pub map_name: String,
    #[serde(default)]
    pub map_number: u32,
}

/// Cliente local read-only para el API Live Client Data (`127.0.0.1:2999`).
#[derive(Clone)]
pub struct LiveClient {
    http: reqwest::Client,
    endpoint_url: String,
}

impl LiveClient {
    pub fn new(http: reqwest::Client) -> Self {
        Self {
            http,
            endpoint_url: DEFAULT_LIVE_CLIENT_URL.to_string(),
        }
    }

    /// Permite inyectar un endpoint loopback (`127.0.0.1:<puerto>`) para pruebas locales.
    pub fn with_endpoint(http: reqwest::Client, endpoint_url: String) -> Result<Self, TelemetryError> {
        ensure_loopback_url(&endpoint_url)?;
        Ok(Self { http, endpoint_url })
    }

    /// Consulta `/liveclientdata/allgamedata` y deserializa la estructura cruda.
    pub async fn fetch_all_game_data(&self) -> Result<RawAllGameData, TelemetryError> {
        ensure_loopback_url(&self.endpoint_url)?;

        let response = self.http.get(&self.endpoint_url).send().await.map_err(|err| {
            make_error(
                TelemetryErrorCode::LiveClientUnreachable,
                TelemetryErrorSource::LiveClient,
                format!("No se pudo contactar Live Client Data en 127.0.0.1:2999: {err}"),
                true,
            )
        })?;

        let status = response.status();
        if !status.is_success() {
            return Err(make_error(
                TelemetryErrorCode::LiveClientUnreachable,
                TelemetryErrorSource::LiveClient,
                format!(
                    "Live Client Data respondió con estado no exitoso (HTTP {})",
                    status.as_u16()
                ),
                true,
            ));
        }

        let body = response.text().await.map_err(|err| {
            make_error(
                TelemetryErrorCode::ParseError,
                TelemetryErrorSource::LiveClient,
                format!("Error leyendo respuesta de Live Client Data: {err}"),
                true,
            )
        })?;

        parse_all_game_data_json(&body)
    }
}

/// Parsea el JSON crudo de `/liveclientdata/allgamedata`.
pub fn parse_all_game_data_json(raw: &str) -> Result<RawAllGameData, TelemetryError> {
    serde_json::from_str(raw).map_err(|err| {
        make_error(
            TelemetryErrorCode::ParseError,
            TelemetryErrorSource::LiveClient,
            format!("Payload inválido en Live Client Data allgamedata: {err}"),
            true,
        )
    })
}
