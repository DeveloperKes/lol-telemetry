//! Contrato IPC de Telemetría Local de League of Legends (Ticket: LOL-001).
//!
//! Espejo TypeScript: `src/contracts/telemetry.ts`.
//! Autor: Lead Architecture.

use serde::{Deserialize, Serialize};

pub const MIN_POLL_INTERVAL_MS: u64 = 250;
pub const DEFAULT_POLL_INTERVAL_MS: u64 = 500;
pub const MAX_POLL_INTERVAL_MS: u64 = 5000;

/// Nombres canónicos de Tauri Commands (`invoke`).
pub mod commands {
    pub const GET_STATUS: &str = "telemetry_get_status";
    pub const GET_SNAPSHOT: &str = "telemetry_get_snapshot";
    pub const START: &str = "telemetry_start";
    pub const STOP: &str = "telemetry_stop";
    pub const UPDATE_CONFIG: &str = "telemetry_update_config";
}

/// Nombres canónicos de Tauri Events (`listen` / `emit`).
pub mod events {
    pub const CONNECTION_CHANGED: &str = "lol:connection_changed";
    pub const GAMEFLOW_CHANGED: &str = "lol:gameflow_changed";
    pub const LIVE_SNAPSHOT_UPDATED: &str = "lol:live_snapshot_updated";
    pub const GAME_EVENT: &str = "lol:game_event";
    pub const TELEMETRY_ERROR: &str = "lol:telemetry_error";
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionState {
    Disconnected,
    Searching,
    Connected,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum GameflowPhase {
    None,
    Lobby,
    Matchmaking,
    ReadyCheck,
    ChampSelect,
    GameStart,
    InProgress,
    Reconnect,
    WaitingForStats,
    PreEndOfGame,
    EndOfGame,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TelemetryConfig {
    /// Intervalo de sondeo para Live Client Data (min: 250, default: 500, max: 5000).
    pub poll_interval_ms: u64,
    pub auto_start: bool,
    pub enable_lcu: bool,
    pub enable_live_client: bool,
    pub custom_lockfile_path: Option<String>,
}

impl Default for TelemetryConfig {
    fn default() -> Self {
        Self {
            poll_interval_ms: DEFAULT_POLL_INTERVAL_MS,
            auto_start: true,
            enable_lcu: true,
            enable_live_client: true,
            custom_lockfile_path: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TelemetryConnectionStatus {
    pub lcu_state: ConnectionState,
    pub live_client_state: ConnectionState,
    pub gameflow_phase: GameflowPhase,
    pub is_running: bool,
    pub active_poll_interval_ms: u64,
    pub last_updated_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GameflowEvent {
    pub previous_phase: GameflowPhase,
    pub current_phase: GameflowPhase,
    pub timestamp_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GameStats {
    pub game_mode: String,
    pub game_time_sec: f64,
    pub map_name: String,
    pub map_number: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ActivePlayerSnapshot {
    pub riot_id: String,
    pub champion_name: String,
    pub level: u32,
    pub current_gold: f64,
    pub current_health: f64,
    pub max_health: f64,
    pub resource_value: f64,
    pub resource_max: f64,
    pub resource_type: String,
    pub attack_damage: f64,
    pub ability_power: f64,
    pub armor: f64,
    pub magic_resist: f64,
    pub move_speed: f64,
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub creep_score: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlayerSummary {
    pub riot_id: String,
    pub champion_name: String,
    pub team: String,
    pub position: String,
    pub is_dead: bool,
    pub respawn_timer_sec: f64,
    pub level: u32,
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub creep_score: u32,
    pub ward_score: f64,
    pub is_active_player: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GameEvent {
    pub event_id: u64,
    pub event_name: String,
    pub event_time_sec: f64,
    pub killer_name: Option<String>,
    pub victim_name: Option<String>,
    pub assisters: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LiveMatchSnapshot {
    pub timestamp_ms: u64,
    pub game_stats: GameStats,
    pub active_player: ActivePlayerSnapshot,
    pub players: Vec<PlayerSummary>,
    pub recent_events: Vec<GameEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TelemetryErrorCode {
    LockfileNotFound,
    LcuUnreachable,
    LcuAuthFailed,
    LiveClientUnreachable,
    ParseError,
    InvalidConfig,
    InternalError,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TelemetryErrorSource {
    Lcu,
    LiveClient,
    Config,
    Internal,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TelemetryError {
    pub code: TelemetryErrorCode,
    pub source: TelemetryErrorSource,
    pub message: String,
    pub recoverable: bool,
    pub timestamp_ms: u64,
}
