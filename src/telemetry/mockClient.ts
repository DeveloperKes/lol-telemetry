/**
 * Cliente Mock de Telemetría para desarrollo Frontend aislado (Ticket: LOL-003).
 *
 * Emula los 5 comandos y 5 eventos definidos en `src/contracts/telemetry.ts`
 * hasta la integración con el backend Rust (`LOL-002`) y QA (`LOL-004`).
 */

import type { UnlistenFn } from "@tauri-apps/api/event";
import {
  DEFAULT_POLL_INTERVAL_MS,
  MAX_POLL_INTERVAL_MS,
  MIN_POLL_INTERVAL_MS,
  TELEMETRY_EVENTS,
  type GameEvent,
  type GameflowEvent,
  type GameflowPhase,
  type LiveMatchSnapshot,
  type TelemetryConfig,
  type TelemetryConnectionStatus,
  type TelemetryError,
  type TelemetryEventName,
  type TelemetryEventPayloadMap,
} from "../contracts";
import type { TelemetryClient } from "./client";

type ListenerMap = {
  [K in TelemetryEventName]: Set<(payload: TelemetryEventPayloadMap[K]) => void>;
};

/**
 * Configuración por defecto alineada con `TelemetryConfig::default()` en Rust (`auto_start: true`).
 */
export const DEFAULT_TELEMETRY_CONFIG: TelemetryConfig = {
  pollIntervalMs: DEFAULT_POLL_INTERVAL_MS,
  autoStart: true,
  enableLcu: true,
  enableLiveClient: true,
  customLockfilePath: null,
};

function createInitialSnapshot(gameTimeSec: number, events: GameEvent[]): LiveMatchSnapshot {
  return {
    timestampMs: Date.now(),
    gameStats: {
      gameMode: "CLASSIC",
      gameTimeSec,
      mapName: "Map11",
      mapNumber: 11,
    },
    activePlayer: {
      riotId: "Summoner#LAN",
      championName: "Ahri",
      level: 9,
      currentGold: 1425,
      currentHealth: 1180,
      maxHealth: 1320,
      resourceValue: 640,
      resourceMax: 820,
      resourceType: "MANA",
      attackDamage: 84,
      abilityPower: 148,
      armor: 56,
      magicResist: 42,
      moveSpeed: 385,
      kills: 4,
      deaths: 1,
      assists: 5,
      creepScore: 112,
    },
    players: [
      {
        riotId: "Summoner#LAN",
        championName: "Ahri",
        team: "ORDER",
        position: "MIDDLE",
        isDead: false,
        respawnTimerSec: 0,
        level: 9,
        kills: 4,
        deaths: 1,
        assists: 5,
        creepScore: 112,
        wardScore: 14.5,
        isActivePlayer: true,
      },
      {
        riotId: "AllyJungle#LAN",
        championName: "LeeSin",
        team: "ORDER",
        position: "JUNGLE",
        isDead: false,
        respawnTimerSec: 0,
        level: 8,
        kills: 3,
        deaths: 2,
        assists: 6,
        creepScore: 88,
        wardScore: 18.0,
        isActivePlayer: false,
      },
      {
        riotId: "EnemyMid#LAN",
        championName: "Yasuo",
        team: "CHAOS",
        position: "MIDDLE",
        isDead: true,
        respawnTimerSec: 18,
        level: 8,
        kills: 2,
        deaths: 4,
        assists: 1,
        creepScore: 98,
        wardScore: 9.0,
        isActivePlayer: false,
      },
    ],
    recentEvents: events,
  };
}

export function createMockTelemetryClient(): TelemetryClient {
  let config: TelemetryConfig = { ...DEFAULT_TELEMETRY_CONFIG };
  let status: TelemetryConnectionStatus = {
    lcuState: "disconnected",
    liveClientState: "disconnected",
    gameflowPhase: "None",
    isRunning: false,
    activePollIntervalMs: config.pollIntervalMs,
    lastUpdatedMs: Date.now(),
  };

  let snapshot: LiveMatchSnapshot | null = null;
  let timerId: ReturnType<typeof setInterval> | null = null;
  let tickCount = 0;
  let nextEventId = 1;
  let recentEvents: GameEvent[] = [];

  const listeners: ListenerMap = {
    [TELEMETRY_EVENTS.CONNECTION_CHANGED]: new Set(),
    [TELEMETRY_EVENTS.GAMEFLOW_CHANGED]: new Set(),
    [TELEMETRY_EVENTS.LIVE_SNAPSHOT_UPDATED]: new Set(),
    [TELEMETRY_EVENTS.GAME_EVENT]: new Set(),
    [TELEMETRY_EVENTS.TELEMETRY_ERROR]: new Set(),
  };

  function emit<K extends TelemetryEventName>(
    event: K,
    payload: TelemetryEventPayloadMap[K],
  ): void {
    listeners[event].forEach((handler) => handler(payload));
  }

  function setPhase(nextPhase: GameflowPhase): void {
    const previousPhase = status.gameflowPhase;
    if (previousPhase === nextPhase) return;

    status = {
      ...status,
      gameflowPhase: nextPhase,
      lastUpdatedMs: Date.now(),
    };

    const event: GameflowEvent = {
      previousPhase,
      currentPhase: nextPhase,
      timestampMs: status.lastUpdatedMs,
    };
    emit(TELEMETRY_EVENTS.GAMEFLOW_CHANGED, event);
    emit(TELEMETRY_EVENTS.CONNECTION_CHANGED, { ...status });
  }

  function stopLoop(): void {
    if (timerId !== null) {
      clearInterval(timerId);
      timerId = null;
    }
  }

  function startLoop(): void {
    stopLoop();
    timerId = setInterval(() => {
      tickCount += 1;

      if (tickCount === 1) {
        status = {
          ...status,
          lcuState: config.enableLcu ? "connected" : "disconnected",
          liveClientState: config.enableLiveClient ? "connected" : "disconnected",
          lastUpdatedMs: Date.now(),
        };
        setPhase("InProgress");
      }

      if (!config.enableLiveClient) return;

      const gameTimeSec = 780 + tickCount * (config.pollIntervalMs / 1000);

      if (tickCount % 4 === 0) {
        const gameEvent: GameEvent = {
          eventId: nextEventId++,
          eventName: tickCount % 8 === 0 ? "DragonKill" : "ChampionKill",
          eventTimeSec: Math.round(gameTimeSec),
          killerName: "Summoner#LAN",
          victimName: tickCount % 8 === 0 ? null : "EnemyMid#LAN",
          assisters: ["AllyJungle#LAN"],
        };
        recentEvents = [gameEvent, ...recentEvents].slice(0, 20);
        emit(TELEMETRY_EVENTS.GAME_EVENT, gameEvent);
      }

      const base = createInitialSnapshot(Math.round(gameTimeSec), recentEvents);
      base.activePlayer.currentGold += tickCount * 12;
      base.activePlayer.creepScore += Math.floor(tickCount / 2);
      snapshot = base;

      emit(TELEMETRY_EVENTS.LIVE_SNAPSHOT_UPDATED, snapshot);
    }, config.pollIntervalMs);
  }

  function validateConfig(next: TelemetryConfig): void {
    if (
      !Number.isFinite(next.pollIntervalMs) ||
      next.pollIntervalMs < MIN_POLL_INTERVAL_MS ||
      next.pollIntervalMs > MAX_POLL_INTERVAL_MS
    ) {
      const error: TelemetryError = {
        code: "INVALID_CONFIG",
        source: "config",
        message: `pollIntervalMs debe estar entre ${MIN_POLL_INTERVAL_MS} y ${MAX_POLL_INTERVAL_MS} ms.`,
        recoverable: true,
        timestampMs: Date.now(),
      };
      // Convención [ARCH-01]: errores síncronos de comandos solo se propagan vía rechazo/Err,
      // reservando `lol:telemetry_error` para errores asíncronos de fondo.
      throw error;
    }
  }

  return {
    mode: "mock",

    async getStatus(): Promise<TelemetryConnectionStatus> {
      return { ...status };
    },

    async getSnapshot(): Promise<LiveMatchSnapshot | null> {
      return snapshot ? { ...snapshot } : null;
    },

    async start(nextConfig?: TelemetryConfig): Promise<TelemetryConnectionStatus> {
      if (nextConfig) {
        validateConfig(nextConfig);
        config = { ...nextConfig };
      }

      tickCount = 0;
      status = {
        lcuState: config.enableLcu ? "searching" : "disconnected",
        liveClientState: config.enableLiveClient ? "searching" : "disconnected",
        gameflowPhase: "Lobby",
        isRunning: true,
        activePollIntervalMs: config.pollIntervalMs,
        lastUpdatedMs: Date.now(),
      };

      emit(TELEMETRY_EVENTS.CONNECTION_CHANGED, { ...status });
      startLoop();
      return { ...status };
    },

    async stop(): Promise<TelemetryConnectionStatus> {
      stopLoop();
      status = {
        lcuState: "disconnected",
        liveClientState: "disconnected",
        gameflowPhase: "None",
        isRunning: false,
        activePollIntervalMs: config.pollIntervalMs,
        lastUpdatedMs: Date.now(),
      };
      emit(TELEMETRY_EVENTS.CONNECTION_CHANGED, { ...status });
      return { ...status };
    },

    async updateConfig(nextConfig: TelemetryConfig): Promise<TelemetryConfig> {
      validateConfig(nextConfig);
      config = { ...nextConfig };
      status = {
        ...status,
        activePollIntervalMs: config.pollIntervalMs,
        lastUpdatedMs: Date.now(),
      };
      if (status.isRunning) {
        startLoop();
      }
      emit(TELEMETRY_EVENTS.CONNECTION_CHANGED, { ...status });
      return { ...config };
    },

    async listen<K extends TelemetryEventName>(
      event: K,
      handler: (payload: TelemetryEventPayloadMap[K]) => void,
    ): Promise<UnlistenFn> {
      listeners[event].add(handler);
      return () => {
        listeners[event].delete(handler);
      };
    },

    dispose(): void {
      stopLoop();
      Object.values(listeners).forEach((set) => set.clear());
    },
  };
}
