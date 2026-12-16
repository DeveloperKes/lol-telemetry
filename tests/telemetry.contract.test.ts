/**
 * Suite QA de contratos IPC Rust↔TypeScript y cliente Mock/Tauri (Ticket: LOL-004).
 *
 * Autor: QA / DevOps (Sección 3.4 de `AGENTS.md`).
 * Referencia: `docs/architecture/LOL-001-local-telemetry-contracts.md`.
 */

import { afterEach, describe, expect, it, vi } from "vitest";
import {
  DEFAULT_POLL_INTERVAL_MS,
  MAX_POLL_INTERVAL_MS,
  MIN_POLL_INTERVAL_MS,
  TELEMETRY_COMMANDS,
  TELEMETRY_EVENTS,
  type LiveMatchSnapshot,
  type TelemetryConfig,
  type TelemetryConnectionStatus,
  type TelemetryError,
} from "../src/contracts";
import {
  createMockTelemetryClient,
  createTauriTelemetryClient,
  DEFAULT_TELEMETRY_CONFIG,
  normalizeTelemetryError,
} from "../src/telemetry";

const invokeMock = vi.fn();
const listenMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: (...args: unknown[]) => listenMock(...args),
}));

afterEach(() => {
  vi.useRealTimers();
  invokeMock.mockReset();
  listenMock.mockReset();
});

describe("LOL-001 Contrato IPC congelado (espejo Rust↔TypeScript)", () => {
  it("mantiene constantes de intervalo y nombres canónicos de 5 comandos y 5 eventos", () => {
    expect(MIN_POLL_INTERVAL_MS).toBe(250);
    expect(DEFAULT_POLL_INTERVAL_MS).toBe(500);
    expect(MAX_POLL_INTERVAL_MS).toBe(5000);

    expect(Object.values(TELEMETRY_COMMANDS)).toEqual([
      "telemetry_get_status",
      "telemetry_get_snapshot",
      "telemetry_start",
      "telemetry_stop",
      "telemetry_update_config",
    ]);

    expect(Object.values(TELEMETRY_EVENTS)).toEqual([
      "lol:connection_changed",
      "lol:gameflow_changed",
      "lol:live_snapshot_updated",
      "lol:game_event",
      "lol:telemetry_error",
    ]);
  });

  it("alinea DEFAULT_TELEMETRY_CONFIG con TelemetryConfig::default() en Rust", () => {
    expect(DEFAULT_TELEMETRY_CONFIG).toEqual<TelemetryConfig>({
      pollIntervalMs: 500,
      autoStart: true,
      enableLcu: true,
      enableLiveClient: true,
      customLockfilePath: null,
    });
  });

  it("normaliza errores nativos y conserva TelemetryError válidos", () => {
    const validErr: TelemetryError = {
      code: "INVALID_CONFIG",
      source: "config",
      message: "fuera de rango",
      recoverable: true,
      timestampMs: 1700000000000,
    };
    expect(normalizeTelemetryError(validErr)).toEqual(validErr);

    const wrapped = normalizeTelemetryError(new Error("IPC boom"));
    expect(wrapped.code).toBe("INTERNAL_ERROR");
    expect(wrapped.source).toBe("internal");
    expect(wrapped.message).toBe("IPC boom");
    expect(wrapped.recoverable).toBe(true);
    expect(typeof wrapped.timestampMs).toBe("number");
  });
});

describe("createTauriTelemetryClient (contrato @tauri-apps/api)", () => {
  it("invoca los 5 comandos con las claves de argumento exactas del contrato Rust", async () => {
    const status: TelemetryConnectionStatus = {
      lcuState: "connected",
      liveClientState: "connected",
      gameflowPhase: "InProgress",
      isRunning: true,
      activePollIntervalMs: 500,
      lastUpdatedMs: 1700000000000,
    };
    const cfg: TelemetryConfig = { ...DEFAULT_TELEMETRY_CONFIG, pollIntervalMs: 750 };

    invokeMock
      .mockResolvedValueOnce(status)
      .mockResolvedValueOnce(null)
      .mockResolvedValueOnce(status)
      .mockResolvedValueOnce(status)
      .mockResolvedValueOnce(cfg);

    const client = createTauriTelemetryClient();

    expect(await client.getStatus()).toEqual(status);
    expect(await client.getSnapshot()).toBeNull();
    expect(await client.start(cfg)).toEqual(status);
    expect(await client.stop()).toEqual(status);
    expect(await client.updateConfig(cfg)).toEqual(cfg);

    expect(invokeMock).toHaveBeenNthCalledWith(1, "telemetry_get_status");
    expect(invokeMock).toHaveBeenNthCalledWith(2, "telemetry_get_snapshot");
    expect(invokeMock).toHaveBeenNthCalledWith(3, "telemetry_start", { config: cfg });
    expect(invokeMock).toHaveBeenNthCalledWith(4, "telemetry_stop");
    expect(invokeMock).toHaveBeenNthCalledWith(5, "telemetry_update_config", { config: cfg });
  });

  it("suscribe eventos IPC y propaga UnlistenFn limpiamente", async () => {
    const unlistenSpy = vi.fn();
    listenMock.mockImplementation(
      async (_event: string, cb: (ev: { payload: TelemetryConnectionStatus }) => void) => {
        cb({
          payload: {
            lcuState: "connected",
            liveClientState: "searching",
            gameflowPhase: "Lobby",
            isRunning: true,
            activePollIntervalMs: 500,
            lastUpdatedMs: 1234,
          },
        });
        return unlistenSpy;
      },
    );

    const client = createTauriTelemetryClient();
    const handler = vi.fn();
    const unlisten = await client.listen(TELEMETRY_EVENTS.CONNECTION_CHANGED, handler);

    expect(listenMock).toHaveBeenCalledWith(
      "lol:connection_changed",
      expect.any(Function),
    );
    expect(handler).toHaveBeenCalledWith(
      expect.objectContaining({ gameflowPhase: "Lobby", isRunning: true }),
    );

    unlisten();
    expect(unlistenSpy).toHaveBeenCalledTimes(1);
  });
});

describe("createMockTelemetryClient (cumplimiento [ARCH-01] y [QA-001])", () => {
  it("rechaza configuración inválida sin emitir lol:telemetry_error ([ARCH-01])", async () => {
    const client = createMockTelemetryClient();
    const errorListener = vi.fn();
    await client.listen(TELEMETRY_EVENTS.TELEMETRY_ERROR, errorListener);

    await expect(
      client.updateConfig({ ...DEFAULT_TELEMETRY_CONFIG, pollIntervalMs: 100 }),
    ).rejects.toMatchObject({
      code: "INVALID_CONFIG",
      source: "config",
    });

    await expect(
      client.start({ ...DEFAULT_TELEMETRY_CONFIG, pollIntervalMs: 6000 }),
    ).rejects.toMatchObject({
      code: "INVALID_CONFIG",
      source: "config",
    });

    expect(errorListener).not.toHaveBeenCalled();
    client.dispose?.();
  });

  it("emite snapshots/eventos en ticks y detiene timers por completo en dispose() ([QA-001])", async () => {
    vi.useFakeTimers();
    const client = createMockTelemetryClient();
    const snapshots: LiveMatchSnapshot[] = [];
    const gameflowEvents: unknown[] = [];

    await client.listen(TELEMETRY_EVENTS.LIVE_SNAPSHOT_UPDATED, (s) => snapshots.push(s));
    await client.listen(TELEMETRY_EVENTS.GAMEFLOW_CHANGED, (g) => gameflowEvents.push(g));

    await client.start({ ...DEFAULT_TELEMETRY_CONFIG, pollIntervalMs: 250 });
    vi.advanceTimersByTime(500);

    expect(snapshots.length).toBe(2);
    expect(gameflowEvents.length).toBe(1);

    client.dispose?.();
    vi.advanceTimersByTime(2000);

    expect(snapshots.length).toBe(2);
  });
});
