/**
 * Vista de diagnóstico de conexión y telemetría local (Ticket: LOL-003).
 *
 * Muestra únicamente los datos emitidos por el contrato IPC (`src/contracts/telemetry.ts`)
 * sin recalcular métricas de negocio ni acceder directamente a la red local.
 */

import { useEffect, useState, type FormEvent } from "react";
import {
  MAX_POLL_INTERVAL_MS,
  MIN_POLL_INTERVAL_MS,
  type ConnectionState,
  type TelemetryConfig,
} from "../contracts";
import {
  isTauriRuntime,
  useTelemetry,
  type TelemetrySourceMode,
} from "../telemetry";

function formatTimestamp(ms: number): string {
  if (!ms) return "—";
  return new Date(ms).toLocaleTimeString();
}

function formatSeconds(sec: number): string {
  const total = Math.max(0, Math.floor(sec));
  const mins = Math.floor(total / 60);
  const rem = total % 60;
  return `${String(mins).padStart(2, "0")}:${String(rem).padStart(2, "0")}`;
}

function StateBadge({ state }: { state: ConnectionState }) {
  return <span className={`badge badge--${state}`}>{state}</span>;
}

export function TelemetryDiagnostics() {
  const [sourceMode, setSourceMode] = useState<TelemetrySourceMode>("auto");
  const tauriAvailable = isTauriRuntime();

  const {
    mode,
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
  } = useTelemetry({ mode: sourceMode });

  const [draftConfig, setDraftConfig] = useState<TelemetryConfig>(config);

  useEffect(() => {
    setDraftConfig(config);
  }, [config]);

  async function handleApplyConfig(e: FormEvent) {
    e.preventDefault();
    await updateConfig(draftConfig);
  }

  return (
    <main className="diag-shell">
      <header className="diag-header">
        <div>
          <h1>LoL Telemetry — Diagnóstico IPC</h1>
          <p className="diag-subtitle">
            Ticket <code>LOL-003</code> · Modo activo:{" "}
            <strong className="mode-pill">{mode.toUpperCase()}</strong>
            {!tauriAvailable && " (WebView Tauri no detectado; usando mock local)"}
          </p>
        </div>

        <div className="diag-toolbar">
          <label className="mode-select">
            <span>Origen IPC</span>
            <select
              value={sourceMode}
              onChange={(e) => setSourceMode(e.target.value as TelemetrySourceMode)}
            >
              <option value="auto">Auto</option>
              <option value="mock">Mock</option>
              <option value="tauri" disabled={!tauriAvailable}>
                Tauri IPC
              </option>
            </select>
          </label>

          <button
            type="button"
            className="btn btn--primary"
            disabled={isBusy || status.isRunning}
            onClick={() => void start(draftConfig)}
          >
            Iniciar
          </button>
          <button
            type="button"
            className="btn btn--danger"
            disabled={isBusy || !status.isRunning}
            onClick={() => void stop()}
          >
            Detener
          </button>
          <button
            type="button"
            className="btn"
            disabled={isBusy}
            onClick={() => void refresh()}
          >
            Refrescar
          </button>
        </div>
      </header>

      <section className="diag-grid">
        <article className="card">
          <h2>Estado de Conexión</h2>
          <dl className="kv-list">
            <div>
              <dt>Servicio activo</dt>
              <dd>{status.isRunning ? "Sí" : "No"}</dd>
            </div>
            <div>
              <dt>LCU</dt>
              <dd>
                <StateBadge state={status.lcuState} />
              </dd>
            </div>
            <div>
              <dt>Live Client (2999)</dt>
              <dd>
                <StateBadge state={status.liveClientState} />
              </dd>
            </div>
            <div>
              <dt>Gameflow Phase</dt>
              <dd>
                <code>{status.gameflowPhase}</code>
              </dd>
            </div>
            <div>
              <dt>Intervalo activo</dt>
              <dd>{status.activePollIntervalMs} ms</dd>
            </div>
            <div>
              <dt>Última actualización</dt>
              <dd>{formatTimestamp(status.lastUpdatedMs)}</dd>
            </div>
          </dl>
        </article>

        <article className="card">
          <h2>Configuración (`TelemetryConfig`)</h2>
          <form className="config-form" onSubmit={(e) => void handleApplyConfig(e)}>
            <label>
              <span>
                Poll Interval ({MIN_POLL_INTERVAL_MS}–{MAX_POLL_INTERVAL_MS} ms)
              </span>
              <input
                type="number"
                min={MIN_POLL_INTERVAL_MS}
                max={MAX_POLL_INTERVAL_MS}
                step={50}
                value={draftConfig.pollIntervalMs}
                onChange={(e) =>
                  setDraftConfig((prev) => ({
                    ...prev,
                    pollIntervalMs: Number(e.target.value),
                  }))
                }
              />
            </label>

            <label>
              <span>Ruta personalizada de lockfile (opcional)</span>
              <input
                type="text"
                placeholder="Por defecto (instalación estándar)"
                value={draftConfig.customLockfilePath ?? ""}
                onChange={(e) =>
                  setDraftConfig((prev) => ({
                    ...prev,
                    customLockfilePath: e.target.value.trim() || null,
                  }))
                }
              />
            </label>

            <div className="checkbox-row">
              <label>
                <input
                  type="checkbox"
                  checked={draftConfig.enableLcu}
                  onChange={(e) =>
                    setDraftConfig((prev) => ({ ...prev, enableLcu: e.target.checked }))
                  }
                />
                <span>Habilitar LCU</span>
              </label>

              <label>
                <input
                  type="checkbox"
                  checked={draftConfig.enableLiveClient}
                  onChange={(e) =>
                    setDraftConfig((prev) => ({
                      ...prev,
                      enableLiveClient: e.target.checked,
                    }))
                  }
                />
                <span>Habilitar Live Client</span>
              </label>

              <label>
                <input
                  type="checkbox"
                  checked={draftConfig.autoStart}
                  onChange={(e) =>
                    setDraftConfig((prev) => ({ ...prev, autoStart: e.target.checked }))
                  }
                />
                <span>Auto-inicio</span>
              </label>
            </div>

            <button type="submit" className="btn btn--primary" disabled={isBusy}>
              Aplicar configuración
            </button>
          </form>
        </article>
      </section>

      <section className="card">
        <h2>Último Snapshot (`LiveMatchSnapshot`)</h2>
        {!snapshot ? (
          <p className="empty-state">
            Sin snapshot activo. Inicia la telemetría para recibir datos en vivo.
          </p>
        ) : (
          <div className="snapshot-grid">
            <div>
              <h3>Partida</h3>
              <dl className="kv-list">
                <div>
                  <dt>Modo</dt>
                  <dd>{snapshot.gameStats.gameMode}</dd>
                </div>
                <div>
                  <dt>Tiempo</dt>
                  <dd>{formatSeconds(snapshot.gameStats.gameTimeSec)}</dd>
                </div>
                <div>
                  <dt>Mapa</dt>
                  <dd>
                    {snapshot.gameStats.mapName} (#{snapshot.gameStats.mapNumber})
                  </dd>
                </div>
                <div>
                  <dt>Timestamp</dt>
                  <dd>{formatTimestamp(snapshot.timestampMs)}</dd>
                </div>
              </dl>
            </div>

            <div>
              <h3>Jugador Activo</h3>
              <dl className="kv-list">
                <div>
                  <dt>Riot ID</dt>
                  <dd>{snapshot.activePlayer.riotId}</dd>
                </div>
                <div>
                  <dt>Campeón / Nivel</dt>
                  <dd>
                    {snapshot.activePlayer.championName} (Nv. {snapshot.activePlayer.level})
                  </dd>
                </div>
                <div>
                  <dt>K / D / A · CS</dt>
                  <dd>
                    {snapshot.activePlayer.kills} / {snapshot.activePlayer.deaths} /{" "}
                    {snapshot.activePlayer.assists} · {snapshot.activePlayer.creepScore} CS
                  </dd>
                </div>
                <div>
                  <dt>Oro actual</dt>
                  <dd>{snapshot.activePlayer.currentGold}</dd>
                </div>
                <div>
                  <dt>Vida / Recurso</dt>
                  <dd>
                    {snapshot.activePlayer.currentHealth}/{snapshot.activePlayer.maxHealth} HP ·{" "}
                    {snapshot.activePlayer.resourceValue}/{snapshot.activePlayer.resourceMax}{" "}
                    {snapshot.activePlayer.resourceType}
                  </dd>
                </div>
              </dl>
            </div>

            <div className="players-table-wrap">
              <h3>Jugadores ({snapshot.players.length})</h3>
              <table className="players-table">
                <thead>
                  <tr>
                    <th>Jugador</th>
                    <th>Campeón</th>
                    <th>Equipo</th>
                    <th>Rol</th>
                    <th>K/D/A</th>
                    <th>CS</th>
                    <th>Estado</th>
                  </tr>
                </thead>
                <tbody>
                  {snapshot.players.map((p) => (
                    <tr key={p.riotId} className={p.isActivePlayer ? "is-active-player" : ""}>
                      <td>{p.riotId}</td>
                      <td>
                        {p.championName} (Nv.{p.level})
                      </td>
                      <td>{p.team}</td>
                      <td>{p.position || "—"}</td>
                      <td>
                        {p.kills}/{p.deaths}/{p.assists}
                      </td>
                      <td>{p.creepScore}</td>
                      <td>
                        {p.isDead ? `Muerto (${Math.ceil(p.respawnTimerSec)}s)` : "Vivo"}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        )}
      </section>

      <section className="diag-grid diag-grid--3">
        <article className="card">
          <h2>Eventos de Partida ({gameEvents.length})</h2>
          {gameEvents.length === 0 ? (
            <p className="empty-state">Sin eventos recibidos.</p>
          ) : (
            <ul className="event-list">
              {gameEvents.map((ev) => (
                <li key={`${ev.eventId}-${ev.eventTimeSec}`}>
                  <code>{formatSeconds(ev.eventTimeSec)}</code>{" "}
                  <strong>{ev.eventName}</strong>
                  {ev.killerName ? ` · ${ev.killerName}` : ""}
                  {ev.victimName ? ` → ${ev.victimName}` : ""}
                </li>
              ))}
            </ul>
          )}
        </article>

        <article className="card">
          <h2>Transiciones Gameflow ({gameflowHistory.length})</h2>
          {gameflowHistory.length === 0 ? (
            <p className="empty-state">Sin transiciones registradas.</p>
          ) : (
            <ul className="event-list">
              {gameflowHistory.map((gf, idx) => (
                <li key={`${gf.timestampMs}-${idx}`}>
                  <code>{formatTimestamp(gf.timestampMs)}</code>{" "}
                  {gf.previousPhase} → <strong>{gf.currentPhase}</strong>
                </li>
              ))}
            </ul>
          )}
        </article>

        <article className="card">
          <div className="card-header-row">
            <h2>Errores IPC ({errors.length})</h2>
            {errors.length > 0 && (
              <button type="button" className="btn btn--sm" onClick={clearErrors}>
                Limpiar
              </button>
            )}
          </div>
          {errors.length === 0 ? (
            <p className="empty-state">Sin errores registrados.</p>
          ) : (
            <ul className="event-list event-list--error">
              {errors.map((err, idx) => (
                <li key={`${err.timestampMs}-${idx}`}>
                  <code>[{err.code}]</code> ({err.source}) {err.message}
                </li>
              ))}
            </ul>
          )}
        </article>
      </section>
    </main>
  );
}
