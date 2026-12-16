/**
 * Hook reactivo de estado para Telemetría Local (Ticket: LOL-003).
 *
 * Gestiona la suscripción/limpieza de los 5 eventos IPC y expone los 5 comandos
 * tipados del contrato sin recalcular métricas de negocio ni acceder a red local.
 */

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import {
  DEFAULT_POLL_INTERVAL_MS,
  TELEMETRY_EVENTS,
  type GameEvent,
  type GameflowEvent,
  type LiveMatchSnapshot,
  type TelemetryConfig,
  type TelemetryConnectionStatus,
  type TelemetryError,
} from "../contracts";
import {
  createTauriTelemetryClient,
  isTauriRuntime,
  normalizeTelemetryError,
  type TelemetryClient,
  type TelemetryClientMode,
} from "./client";
import { createMockTelemetryClient, DEFAULT_TELEMETRY_CONFIG } from "./mockClient";

export type TelemetrySourceMode = "auto" | TelemetryClientMode;

export interface UseTelemetryOptions {
  /** Modo de cliente: `auto` usa Tauri si está disponible o `mock` en navegador. */
  mode?: TelemetrySourceMode;
  /** Permite inyectar un cliente personalizado (útil para integración o QA). */
  client?: TelemetryClient;
}

export interface UseTelemetryResult {
  mode: TelemetryClientMode;
  status: TelemetryConnectionStatus;
  config: TelemetryConfig;
  snapshot: LiveMatchSnapshot | null;
  gameflowHistory: GameflowEvent[];
  gameEvents: GameEvent[];
  errors: TelemetryError[];
  isBusy: boolean;
  start: (config?: TelemetryConfig) => Promise<void>;
  stop: () => Promise<void>;
  updateConfig: (config: TelemetryConfig) => Promise<void>;
  refresh: () => Promise<void>;
  clearErrors: () => void;
}

const MAX_HISTORY_ITEMS = 25;

const INITIAL_STATUS: TelemetryConnectionStatus = {
  lcuState: "disconnected",
  liveClientState: "disconnected",
  gameflowPhase: "None",
  isRunning: false,
  activePollIntervalMs: DEFAULT_POLL_INTERVAL_MS,
  lastUpdatedMs: 0,
};

export function useTelemetry(options: UseTelemetryOptions = {}): UseTelemetryResult {
  const { mode = "auto", client: injectedClient } = options;

  const client = useMemo<TelemetryClient>(() => {
    if (injectedClient) return injectedClient;
    const resolvedMode: TelemetryClientMode =
      mode === "auto" ? (isTauriRuntime() ? "tauri" : "mock") : mode;
    return resolvedMode === "tauri"
      ? createTauriTelemetryClient()
      : createMockTelemetryClient();
  }, [injectedClient, mode]);

  const [status, setStatus] = useState<TelemetryConnectionStatus>(INITIAL_STATUS);
  const [config, setConfig] = useState<TelemetryConfig>(DEFAULT_TELEMETRY_CONFIG);
  const [snapshot, setSnapshot] = useState<LiveMatchSnapshot | null>(null);
  const [gameflowHistory, setGameflowHistory] = useState<GameflowEvent[]>([]);
  const [gameEvents, setGameEvents] = useState<GameEvent[]>([]);
  const [errors, setErrors] = useState<TelemetryError[]>([]);
  const [isBusy, setIsBusy] = useState(false);

  const activeClientRef = useRef<TelemetryClient | null>(client);

  const pushError = useCallback((err: unknown) => {
    const normalized = normalizeTelemetryError(err);
    setErrors((prev) => [normalized, ...prev].slice(0, MAX_HISTORY_ITEMS));
  }, []);

  const refresh = useCallback(async () => {
    setIsBusy(true);
    try {
      const [nextStatus, nextSnapshot] = await Promise.all([
        client.getStatus(),
        client.getSnapshot(),
      ]);
      if (activeClientRef.current !== client) return;
      setStatus(nextStatus);
      setSnapshot(nextSnapshot);
    } catch (err) {
      if (activeClientRef.current !== client) return;
      pushError(err);
    } finally {
      if (activeClientRef.current === client) {
        setIsBusy(false);
      }
    }
  }, [client, pushError]);

  const start = useCallback(
    async (nextConfig?: TelemetryConfig) => {
      setIsBusy(true);
      try {
        const nextStatus = await client.start(nextConfig);
        if (activeClientRef.current !== client) return;
        if (nextConfig) {
          setConfig(nextConfig);
        }
        setStatus(nextStatus);
      } catch (err) {
        if (activeClientRef.current !== client) return;
        pushError(err);
      } finally {
        if (activeClientRef.current === client) {
          setIsBusy(false);
        }
      }
    },
    [client, pushError],
  );

  const stop = useCallback(async () => {
    setIsBusy(true);
    try {
      const nextStatus = await client.stop();
      if (activeClientRef.current !== client) return;
      setStatus(nextStatus);
    } catch (err) {
      if (activeClientRef.current !== client) return;
      pushError(err);
    } finally {
      if (activeClientRef.current === client) {
        setIsBusy(false);
      }
    }
  }, [client, pushError]);

  const updateConfig = useCallback(
    async (nextConfig: TelemetryConfig) => {
      setIsBusy(true);
      try {
        const applied = await client.updateConfig(nextConfig);
        if (activeClientRef.current !== client) return;
        setConfig(applied);
      } catch (err) {
        if (activeClientRef.current !== client) return;
        pushError(err);
      } finally {
        if (activeClientRef.current === client) {
          setIsBusy(false);
        }
      }
    },
    [client, pushError],
  );

  const clearErrors = useCallback(() => {
    setErrors([]);
  }, []);

  useEffect(() => {
    let disposed = false;
    const unlisteners: UnlistenFn[] = [];

    activeClientRef.current = client;
    setStatus(INITIAL_STATUS);
    setSnapshot(null);
    setGameflowHistory([]);
    setGameEvents([]);
    setErrors([]);
    setIsBusy(false);

    async function subscribe() {
      try {
        const registered = await Promise.all([
          client.listen(TELEMETRY_EVENTS.CONNECTION_CHANGED, (payload) => {
            if (!disposed) setStatus(payload);
          }),
          client.listen(TELEMETRY_EVENTS.GAMEFLOW_CHANGED, (payload) => {
            if (!disposed) {
              setGameflowHistory((prev) => [payload, ...prev].slice(0, MAX_HISTORY_ITEMS));
            }
          }),
          client.listen(TELEMETRY_EVENTS.LIVE_SNAPSHOT_UPDATED, (payload) => {
            if (!disposed) setSnapshot(payload);
          }),
          client.listen(TELEMETRY_EVENTS.GAME_EVENT, (payload) => {
            if (!disposed) {
              setGameEvents((prev) => [payload, ...prev].slice(0, MAX_HISTORY_ITEMS));
            }
          }),
          client.listen(TELEMETRY_EVENTS.TELEMETRY_ERROR, (payload) => {
            if (!disposed) {
              setErrors((prev) => [payload, ...prev].slice(0, MAX_HISTORY_ITEMS));
            }
          }),
        ]);

        if (disposed) {
          registered.forEach((unlisten) => unlisten());
          return;
        }

        unlisteners.push(...registered);
        await refresh();
      } catch (err) {
        if (!disposed) pushError(err);
      }
    }

    void subscribe();

    return () => {
      disposed = true;
      if (activeClientRef.current === client) {
        activeClientRef.current = null;
      }
      unlisteners.forEach((unlisten) => unlisten());
      client.dispose?.();
    };
  }, [client, pushError, refresh]);

  return {
    mode: client.mode,
    status,
    config,
    snapshot,
    gameflowHistory,
    gameEvents,
    errors,
    isBusy,
    start,
    stop,
    updateConfig,
    refresh,
    clearErrors,
  };
}
