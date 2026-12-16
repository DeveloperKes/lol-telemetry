/**
 * Cliente IPC tipado para Telemetría Local de League of Legends (Ticket: LOL-003).
 *
 * Consume exclusivamente los comandos y eventos congelados en `src/contracts/telemetry.ts`
 * mediante `@tauri-apps/api` (`invoke` y `listen`), sin acceso directo a red local ni lógica nativa.
 */

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  TELEMETRY_COMMANDS,
  type LiveMatchSnapshot,
  type TelemetryConfig,
  type TelemetryConnectionStatus,
  type TelemetryError,
  type TelemetryEventName,
  type TelemetryEventPayloadMap,
} from "../contracts";

export type TelemetryClientMode = "tauri" | "mock";

export interface TelemetryClient {
  readonly mode: TelemetryClientMode;
  getStatus(): Promise<TelemetryConnectionStatus>;
  getSnapshot(): Promise<LiveMatchSnapshot | null>;
  start(config?: TelemetryConfig): Promise<TelemetryConnectionStatus>;
  stop(): Promise<TelemetryConnectionStatus>;
  updateConfig(config: TelemetryConfig): Promise<TelemetryConfig>;
  listen<K extends TelemetryEventName>(
    event: K,
    handler: (payload: TelemetryEventPayloadMap[K]) => void,
  ): Promise<UnlistenFn>;
  /** Libera recursos locales del cliente (p. ej. temporizadores en modo mock). */
  dispose?(): void;
}

/**
 * Detecta si la aplicación se está ejecutando dentro del WebView de Tauri v2.
 */
export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/**
 * Normaliza errores devueltos por `invoke` al contrato `TelemetryError`.
 */
export function normalizeTelemetryError(err: unknown): TelemetryError {
  if (
    typeof err === "object" &&
    err !== null &&
    "code" in err &&
    "source" in err &&
    "message" in err &&
    "recoverable" in err &&
    "timestampMs" in err
  ) {
    return err as TelemetryError;
  }

  return {
    code: "INTERNAL_ERROR",
    source: "internal",
    message: err instanceof Error ? err.message : String(err),
    recoverable: true,
    timestampMs: Date.now(),
  };
}

/**
 * Crea el cliente IPC real respaldado por `@tauri-apps/api`.
 */
export function createTauriTelemetryClient(): TelemetryClient {
  return {
    mode: "tauri",

    async getStatus(): Promise<TelemetryConnectionStatus> {
      try {
        return await invoke<TelemetryConnectionStatus>(TELEMETRY_COMMANDS.GET_STATUS);
      } catch (err) {
        throw normalizeTelemetryError(err);
      }
    },

    async getSnapshot(): Promise<LiveMatchSnapshot | null> {
      try {
        return await invoke<LiveMatchSnapshot | null>(TELEMETRY_COMMANDS.GET_SNAPSHOT);
      } catch (err) {
        throw normalizeTelemetryError(err);
      }
    },

    async start(config?: TelemetryConfig): Promise<TelemetryConnectionStatus> {
      try {
        const args = config ? { config } : {};
        return await invoke<TelemetryConnectionStatus>(TELEMETRY_COMMANDS.START, args);
      } catch (err) {
        throw normalizeTelemetryError(err);
      }
    },

    async stop(): Promise<TelemetryConnectionStatus> {
      try {
        return await invoke<TelemetryConnectionStatus>(TELEMETRY_COMMANDS.STOP);
      } catch (err) {
        throw normalizeTelemetryError(err);
      }
    },

    async updateConfig(config: TelemetryConfig): Promise<TelemetryConfig> {
      try {
        return await invoke<TelemetryConfig>(TELEMETRY_COMMANDS.UPDATE_CONFIG, { config });
      } catch (err) {
        throw normalizeTelemetryError(err);
      }
    },

    async listen<K extends TelemetryEventName>(
      event: K,
      handler: (payload: TelemetryEventPayloadMap[K]) => void,
    ): Promise<UnlistenFn> {
      return listen<TelemetryEventPayloadMap[K]>(event, (tauriEvent) => {
        handler(tauriEvent.payload);
      });
    },
  };
}
