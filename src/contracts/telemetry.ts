/**
 * Contrato IPC de Telemetría Local de League of Legends (Ticket: LOL-001).
 *
 * Espejo Rust: `src-tauri/src/contracts/telemetry.rs`.
 * Autor: Lead Architecture.
 *
 * Regla 1 (AGENTS.md): Inviolabilidad del Contrato.
 * Ninguna célula puede alterar estos esquemas sin una solicitud formal aprobada
 * por Lead Architecture.
 */

export const MIN_POLL_INTERVAL_MS = 250;
export const DEFAULT_POLL_INTERVAL_MS = 500;
export const MAX_POLL_INTERVAL_MS = 5000;

export type ConnectionState = "disconnected" | "searching" | "connected" | "error";

export type GameflowPhase =
  | "None"
  | "Lobby"
  | "Matchmaking"
  | "ReadyCheck"
  | "ChampSelect"
  | "GameStart"
  | "InProgress"
  | "Reconnect"
  | "WaitingForStats"
  | "PreEndOfGame"
  | "EndOfGame";

export interface TelemetryConfig {
  /** Intervalo de sondeo para Live Client Data (min: 250, default: 500, max: 5000). */
  pollIntervalMs: number;
  autoStart: boolean;
  enableLcu: boolean;
  enableLiveClient: boolean;
  customLockfilePath: string | null;
}

export interface TelemetryConnectionStatus {
  lcuState: ConnectionState;
  liveClientState: ConnectionState;
  gameflowPhase: GameflowPhase;
  isRunning: boolean;
  activePollIntervalMs: number;
  lastUpdatedMs: number;
}

export interface GameflowEvent {
  previousPhase: GameflowPhase;
  currentPhase: GameflowPhase;
  timestampMs: number;
}

export interface GameStats {
  gameMode: string;
  gameTimeSec: number;
  mapName: string;
  mapNumber: number;
}

export interface ActivePlayerSnapshot {
  riotId: string;
  championName: string;
  level: number;
  currentGold: number;
  currentHealth: number;
  maxHealth: number;
  resourceValue: number;
  resourceMax: number;
  resourceType: string;
  attackDamage: number;
  abilityPower: number;
  armor: number;
  magicResist: number;
  moveSpeed: number;
  kills: number;
  deaths: number;
  assists: number;
  creepScore: number;
}

export interface PlayerSummary {
  riotId: string;
  championName: string;
  team: string;
  position: string;
  isDead: boolean;
  respawnTimerSec: number;
  level: number;
  kills: number;
  deaths: number;
  assists: number;
  creepScore: number;
  wardScore: number;
  isActivePlayer: boolean;
}

export interface GameEvent {
  eventId: number;
  eventName: string;
  eventTimeSec: number;
  killerName: string | null;
  victimName: string | null;
  assisters: string[];
}

export interface LiveMatchSnapshot {
  timestampMs: number;
  gameStats: GameStats;
  activePlayer: ActivePlayerSnapshot;
  players: PlayerSummary[];
  recentEvents: GameEvent[];
}

export type TelemetryErrorCode =
  | "LOCKFILE_NOT_FOUND"
  | "LCU_UNREACHABLE"
  | "LCU_AUTH_FAILED"
  | "LIVE_CLIENT_UNREACHABLE"
  | "PARSE_ERROR"
  | "INVALID_CONFIG"
  | "INTERNAL_ERROR";

export type TelemetryErrorSource = "lcu" | "live_client" | "config" | "internal";

export interface TelemetryError {
  code: TelemetryErrorCode;
  source: TelemetryErrorSource;
  message: string;
  recoverable: boolean;
  timestampMs: number;
}

export const TELEMETRY_COMMANDS = {
  GET_STATUS: "telemetry_get_status",
  GET_SNAPSHOT: "telemetry_get_snapshot",
  START: "telemetry_start",
  STOP: "telemetry_stop",
  UPDATE_CONFIG: "telemetry_update_config",
} as const;

export const TELEMETRY_EVENTS = {
  CONNECTION_CHANGED: "lol:connection_changed",
  GAMEFLOW_CHANGED: "lol:gameflow_changed",
  LIVE_SNAPSHOT_UPDATED: "lol:live_snapshot_updated",
  GAME_EVENT: "lol:game_event",
  TELEMETRY_ERROR: "lol:telemetry_error",
} as const;

export type TelemetryCommandName =
  (typeof TELEMETRY_COMMANDS)[keyof typeof TELEMETRY_COMMANDS];

export type TelemetryEventName =
  (typeof TELEMETRY_EVENTS)[keyof typeof TELEMETRY_EVENTS];

export interface TelemetryEventPayloadMap {
  [TELEMETRY_EVENTS.CONNECTION_CHANGED]: TelemetryConnectionStatus;
  [TELEMETRY_EVENTS.GAMEFLOW_CHANGED]: GameflowEvent;
  [TELEMETRY_EVENTS.LIVE_SNAPSHOT_UPDATED]: LiveMatchSnapshot;
  [TELEMETRY_EVENTS.GAME_EVENT]: GameEvent;
  [TELEMETRY_EVENTS.TELEMETRY_ERROR]: TelemetryError;
}
