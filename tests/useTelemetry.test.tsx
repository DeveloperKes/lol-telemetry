/**
 * Suite QA del hook reactivo `useTelemetry` (Ticket: LOL-004).
 *
 * Verifica suscripción/limpieza de los 5 eventos, prevención de fugas de timers ([QA-001]),
 * no duplicación de errores ([QA-002]), limpieza de estado y protección contra carreras ([QA-003]).
 */

import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  TELEMETRY_EVENTS,
  type TelemetryConnectionStatus,
  type TelemetryEventName,
  type TelemetryEventPayloadMap,
} from "../src/contracts";
import {
  createMockTelemetryClient,
  DEFAULT_TELEMETRY_CONFIG,
  useTelemetry,
  type TelemetryClient,
} from "../src/telemetry";

afterEach(() => {
  vi.useRealTimers();
});

describe("useTelemetry (QA de ciclo de vida, memoria y contratos)", () => {
  it("suscribe los 5 eventos IPC y ejecuta todos los unlisteners + dispose() al desmontar ([QA-001])", async () => {
    const unlistenSpies = Array.from({ length: 5 }, () => vi.fn());
    let listenIdx = 0;
    const disposeSpy = vi.fn();

    const stubClient: TelemetryClient = {
      mode: "mock",
      getStatus: vi.fn(async () => ({
        lcuState: "disconnected",
        liveClientState: "disconnected",
        gameflowPhase: "None",
        isRunning: false,
        activePollIntervalMs: 500,
        lastUpdatedMs: 100,
      })),
      getSnapshot: vi.fn(async () => null),
      start: vi.fn(),
      stop: vi.fn(),
      updateConfig: vi.fn(),
      listen: vi.fn(async () => unlistenSpies[listenIdx++]),
      dispose: disposeSpy,
    };

    const { unmount } = renderHook(() => useTelemetry({ client: stubClient }));

    await waitFor(() => {
      expect(stubClient.listen).toHaveBeenCalledTimes(5);
      expect(stubClient.getStatus).toHaveBeenCalledTimes(1);
    });

    const listenedEvents = (stubClient.listen as ReturnType<typeof vi.fn>).mock.calls.map(
      (call) => call[0],
    );
    expect(new Set(listenedEvents)).toEqual(new Set(Object.values(TELEMETRY_EVENTS)));

    unmount();

    unlistenSpies.forEach((spy) => expect(spy).toHaveBeenCalledTimes(1));
    expect(disposeSpy).toHaveBeenCalledTimes(1);
  });

  it("registra un único error en configuración inválida sin duplicación ([QA-002] / [ARCH-01])", async () => {
    const mockClient = createMockTelemetryClient();
    const { result, unmount } = renderHook(() => useTelemetry({ client: mockClient }));

    await waitFor(() => {
      expect(result.current.isBusy).toBe(false);
    });

    await act(async () => {
      await result.current.updateConfig({
        ...DEFAULT_TELEMETRY_CONFIG,
        pollIntervalMs: 50,
      });
    });

    expect(result.current.errors).toHaveLength(1);
    expect(result.current.errors[0].code).toBe("INVALID_CONFIG");

    unmount();
  });

  it("limpia estado residual e ignora respuestas en vuelo al cambiar de cliente ([QA-003])", async () => {
    let resolveSlowStatus!: (val: TelemetryConnectionStatus) => void;
    const slowStatusPromise = new Promise<TelemetryConnectionStatus>((resolve) => {
      resolveSlowStatus = resolve;
    });

    const listenersA = new Map<
      TelemetryEventName,
      (payload: TelemetryEventPayloadMap[TelemetryEventName]) => void
    >();

    const clientA: TelemetryClient = {
      mode: "mock",
      getStatus: vi.fn(() => slowStatusPromise),
      getSnapshot: vi.fn(async () => null),
      start: vi.fn(),
      stop: vi.fn(),
      updateConfig: vi.fn(),
      listen: vi.fn(async (event, handler) => {
        listenersA.set(event, handler as never);
        return () => listenersA.delete(event);
      }),
      dispose: vi.fn(),
    };

    const clientB: TelemetryClient = {
      mode: "tauri",
      getStatus: vi.fn(async () => ({
        lcuState: "connected",
        liveClientState: "disconnected",
        gameflowPhase: "Lobby",
        isRunning: true,
        activePollIntervalMs: 500,
        lastUpdatedMs: 999,
      })),
      getSnapshot: vi.fn(async () => null),
      start: vi.fn(),
      stop: vi.fn(),
      updateConfig: vi.fn(),
      listen: vi.fn(async () => () => {}),
      dispose: vi.fn(),
    };

    const { result, rerender, unmount } = renderHook(
      ({ client }) => useTelemetry({ client }),
      { initialProps: { client: clientA } },
    );

    await waitFor(() => {
      expect(clientA.listen).toHaveBeenCalledTimes(5);
    });

    // Cambia al cliente B mientras getStatus() de clientA sigue pendiente.
    rerender({ client: clientB });

    await waitFor(() => {
      expect(result.current.mode).toBe("tauri");
      expect(result.current.status.gameflowPhase).toBe("Lobby");
    });

    // Resuelve la promesa obsoleta de clientA: NO debe sobrescribir el estado de clientB.
    await act(async () => {
      resolveSlowStatus({
        lcuState: "error",
        liveClientState: "error",
        gameflowPhase: "EndOfGame",
        isRunning: false,
        activePollIntervalMs: 250,
        lastUpdatedMs: 1,
      });
      await Promise.resolve();
    });

    expect(result.current.status.gameflowPhase).toBe("Lobby");
    expect(result.current.status.lcuState).toBe("connected");
    expect(clientA.dispose).toHaveBeenCalledTimes(1);

    unmount();
  });
});
