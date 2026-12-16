//! Orquestador asíncrono (`tokio`) y comandos/eventos IPC de telemetría (Ticket: LOL-002).
//!
//! Cumple estrictamente con los 5 Tauri Commands y 5 Tauri Events congelados en
//! `crate::contracts::telemetry`.

use std::sync::Arc;
use std::time::Duration;

use tauri::{AppHandle, Emitter, State};
use tokio::sync::{Mutex, RwLock, watch};
use tokio::task::JoinHandle;

use crate::contracts::telemetry::{
    ConnectionState, GameflowEvent, GameflowPhase, LiveMatchSnapshot, TelemetryConfig,
    TelemetryConnectionStatus, TelemetryError, TelemetryErrorCode, events,
};
use crate::telemetry::analysis::{AnalysisEngine, MatchAnalytics};
use crate::telemetry::lcu::LcuClient;
use crate::telemetry::live_client::LiveClient;
use crate::telemetry::{build_local_https_client, now_ms, validate_config};

struct TelemetryInner {
    config: TelemetryConfig,
    status: TelemetryConnectionStatus,
    latest_snapshot: Option<LiveMatchSnapshot>,
    latest_analytics: Option<MatchAnalytics>,
    last_lcu_error: Option<TelemetryErrorCode>,
    last_live_error: Option<TelemetryErrorCode>,
}

impl TelemetryInner {
    fn new(config: TelemetryConfig) -> Self {
        let active_poll_interval_ms = config.poll_interval_ms;
        Self {
            config,
            status: TelemetryConnectionStatus {
                lcu_state: ConnectionState::Disconnected,
                live_client_state: ConnectionState::Disconnected,
                gameflow_phase: GameflowPhase::None,
                is_running: false,
                active_poll_interval_ms,
                last_updated_ms: now_ms(),
            },
            latest_snapshot: None,
            latest_analytics: None,
            last_lcu_error: None,
            last_live_error: None,
        }
    }
}

struct WorkerHandle {
    shutdown_tx: watch::Sender<bool>,
    join_handle: JoinHandle<()>,
}

/// Estado administrado por Tauri para el servicio de telemetría local.
#[derive(Clone)]
pub struct TelemetryService {
    inner: Arc<RwLock<TelemetryInner>>,
    worker: Arc<Mutex<Option<WorkerHandle>>>,
}

impl Default for TelemetryService {
    fn default() -> Self {
        Self::new()
    }
}

impl TelemetryService {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(TelemetryInner::new(TelemetryConfig::default()))),
            worker: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn get_status(&self) -> TelemetryConnectionStatus {
        self.inner.read().await.status.clone()
    }

    pub async fn get_snapshot(&self) -> Option<LiveMatchSnapshot> {
        self.inner.read().await.latest_snapshot.clone()
    }

    /// Acceso interno para el backend/motor de análisis (no expuesto en IPC congelado).
    pub async fn get_latest_analytics(&self) -> Option<MatchAnalytics> {
        self.inner.read().await.latest_analytics.clone()
    }

    pub async fn start(
        &self,
        app: &AppHandle,
        config: Option<TelemetryConfig>,
    ) -> Result<TelemetryConnectionStatus, TelemetryError> {
        if let Some(cfg) = config {
            if let Err(err) = validate_config(&cfg) {
                emit_telemetry_error(app, &err);
                return Err(err);
            }
            let mut guard = self.inner.write().await;
            guard.config = cfg;
            guard.status.active_poll_interval_ms = guard.config.poll_interval_ms;
            guard.status.last_updated_ms = now_ms();
        }

        let mut worker_guard = self.worker.lock().await;
        if let Some(handle) = worker_guard.as_ref() {
            if !handle.join_handle.is_finished() {
                let status = self.inner.read().await.status.clone();
                emit_connection_changed(app, &status);
                return Ok(status);
            }
        }

        let http_client = build_local_https_client()?;
        let status = {
            let mut guard = self.inner.write().await;
            guard.status.is_running = true;
            guard.status.lcu_state = if guard.config.enable_lcu {
                ConnectionState::Searching
            } else {
                ConnectionState::Disconnected
            };
            guard.status.live_client_state = if guard.config.enable_live_client {
                ConnectionState::Searching
            } else {
                ConnectionState::Disconnected
            };
            guard.status.active_poll_interval_ms = guard.config.poll_interval_ms;
            guard.status.last_updated_ms = now_ms();
            guard.last_lcu_error = None;
            guard.last_live_error = None;
            guard.status.clone()
        };

        emit_connection_changed(app, &status);

        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let inner_clone = Arc::clone(&self.inner);
        let app_clone = app.clone();

        let join_handle = tokio::spawn(async move {
            run_poller_loop(app_clone, inner_clone, http_client, shutdown_rx).await;
        });

        *worker_guard = Some(WorkerHandle {
            shutdown_tx,
            join_handle,
        });

        Ok(status)
    }

    pub async fn stop(&self, app: &AppHandle) -> Result<TelemetryConnectionStatus, TelemetryError> {
        let handle = self.worker.lock().await.take();
        if let Some(worker) = handle {
            let _ = worker.shutdown_tx.send(true);
            worker.join_handle.abort();
        }

        let (status, changed) = {
            let mut guard = self.inner.write().await;
            let prev = guard.status.clone();
            guard.status.is_running = false;
            guard.status.lcu_state = ConnectionState::Disconnected;
            guard.status.live_client_state = ConnectionState::Disconnected;
            guard.last_lcu_error = None;
            guard.last_live_error = None;

            let changed = status_semantically_changed(&prev, &guard.status);
            if changed {
                guard.status.last_updated_ms = now_ms();
            }
            (guard.status.clone(), changed)
        };

        if changed {
            emit_connection_changed(app, &status);
        }

        Ok(status)
    }

    pub async fn update_config(
        &self,
        app: &AppHandle,
        config: TelemetryConfig,
    ) -> Result<TelemetryConfig, TelemetryError> {
        if let Err(err) = validate_config(&config) {
            emit_telemetry_error(app, &err);
            return Err(err);
        }

        let (status, changed) = {
            let mut guard = self.inner.write().await;
            let prev = guard.status.clone();
            guard.config = config.clone();
            guard.status.active_poll_interval_ms = config.poll_interval_ms;

            if guard.status.is_running {
                if !config.enable_lcu {
                    guard.status.lcu_state = ConnectionState::Disconnected;
                    guard.status.gameflow_phase = GameflowPhase::None;
                    guard.last_lcu_error = None;
                } else if guard.status.lcu_state == ConnectionState::Disconnected {
                    guard.status.lcu_state = ConnectionState::Searching;
                }

                if !config.enable_live_client {
                    guard.status.live_client_state = ConnectionState::Disconnected;
                    guard.last_live_error = None;
                } else if guard.status.live_client_state == ConnectionState::Disconnected {
                    guard.status.live_client_state = ConnectionState::Searching;
                }
            }

            let changed = status_semantically_changed(&prev, &guard.status);
            if changed {
                guard.status.last_updated_ms = now_ms();
            }
            (guard.status.clone(), changed)
        };

        if changed {
            emit_connection_changed(app, &status);
        }

        Ok(config)
    }
}

fn status_semantically_changed(
    prev: &TelemetryConnectionStatus,
    next: &TelemetryConnectionStatus,
) -> bool {
    prev.lcu_state != next.lcu_state
        || prev.live_client_state != next.live_client_state
        || prev.gameflow_phase != next.gameflow_phase
        || prev.is_running != next.is_running
        || prev.active_poll_interval_ms != next.active_poll_interval_ms
}

fn emit_connection_changed(app: &AppHandle, status: &TelemetryConnectionStatus) {
    let _ = app.emit(events::CONNECTION_CHANGED, status);
}

fn emit_gameflow_changed(app: &AppHandle, event: &GameflowEvent) {
    let _ = app.emit(events::GAMEFLOW_CHANGED, event);
}

fn emit_live_snapshot_updated(app: &AppHandle, snapshot: &LiveMatchSnapshot) {
    let _ = app.emit(events::LIVE_SNAPSHOT_UPDATED, snapshot);
}

fn emit_game_event(app: &AppHandle, event: &crate::contracts::telemetry::GameEvent) {
    let _ = app.emit(events::GAME_EVENT, event);
}

fn emit_telemetry_error(app: &AppHandle, err: &TelemetryError) {
    let _ = app.emit(events::TELEMETRY_ERROR, err);
}

async fn run_poller_loop(
    app: AppHandle,
    inner: Arc<RwLock<TelemetryInner>>,
    http_client: reqwest::Client,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let lcu_client = LcuClient::new(http_client.clone());
    let live_client = LiveClient::new(http_client);
    let mut analysis_engine = AnalysisEngine::new();

    loop {
        if *shutdown_rx.borrow() {
            break;
        }

        let config = inner.read().await.config.clone();
        let prev_status = inner.read().await.status.clone();

        // 1. Sondeo LCU (GameflowPhase)
        if config.enable_lcu {
            match lcu_client
                .fetch_gameflow_phase(config.custom_lockfile_path.as_deref())
                .await
            {
                Ok(phase) => {
                    let gameflow_event = {
                        let mut guard = inner.write().await;
                        guard.status.lcu_state = ConnectionState::Connected;
                        guard.last_lcu_error = None;

                        if guard.status.gameflow_phase != phase {
                            let previous_phase = guard.status.gameflow_phase.clone();
                            guard.status.gameflow_phase = phase.clone();
                            if !matches!(
                                phase,
                                GameflowPhase::InProgress | GameflowPhase::Reconnect
                            ) {
                                analysis_engine.reset();
                            }
                            Some(GameflowEvent {
                                previous_phase,
                                current_phase: phase,
                                timestamp_ms: now_ms(),
                            })
                        } else {
                            None
                        }
                    };

                    if let Some(ev) = gameflow_event {
                        emit_gameflow_changed(&app, &ev);
                    }
                }
                Err(err) => {
                    let should_emit = {
                        let mut guard = inner.write().await;
                        guard.status.lcu_state = match err.code {
                            TelemetryErrorCode::LockfileNotFound => ConnectionState::Searching,
                            _ => ConnectionState::Error,
                        };
                        let emit = guard.last_lcu_error.as_ref() != Some(&err.code);
                        guard.last_lcu_error = Some(err.code.clone());
                        emit
                    };

                    if should_emit {
                        emit_telemetry_error(&app, &err);
                    }
                }
            }
        }

        // 2. Sondeo Live Client Data API (127.0.0.1:2999)
        if config.enable_live_client {
            let (in_match_phase, lcu_fallback_active) = {
                let guard = inner.read().await;
                let in_match = matches!(
                    guard.status.gameflow_phase,
                    GameflowPhase::InProgress | GameflowPhase::Reconnect
                );
                let fallback = !config.enable_lcu
                    || guard.status.lcu_state != ConnectionState::Connected;
                (in_match, fallback)
            };

            if in_match_phase || lcu_fallback_active {
                match live_client.fetch_all_game_data().await {
                    Ok(raw) => {
                        let ts = now_ms();
                        let output = analysis_engine.process(&raw, ts);

                        {
                            let mut guard = inner.write().await;
                            guard.status.live_client_state = ConnectionState::Connected;
                            guard.last_live_error = None;
                            guard.latest_snapshot = Some(output.snapshot.clone());
                            guard.latest_analytics = Some(output.analytics);
                        }

                        for game_event in &output.new_events {
                            emit_game_event(&app, game_event);
                        }
                        emit_live_snapshot_updated(&app, &output.snapshot);
                    }
                    Err(err) => {
                        let should_emit = {
                            let mut guard = inner.write().await;
                            guard.status.live_client_state = if in_match_phase {
                                ConnectionState::Error
                            } else {
                                ConnectionState::Searching
                            };
                            let emit = guard.last_live_error.as_ref() != Some(&err.code);
                            guard.last_live_error = Some(err.code.clone());
                            emit
                        };

                        if should_emit {
                            emit_telemetry_error(&app, &err);
                        }
                    }
                }
            } else {
                let mut guard = inner.write().await;
                guard.status.live_client_state = ConnectionState::Disconnected;
                guard.last_live_error = None;
            }
        }

        // 3. Emitir `lol:connection_changed` si cambió el estado agregado
        let changed_status = {
            let mut guard = inner.write().await;
            if status_semantically_changed(&prev_status, &guard.status) {
                guard.status.last_updated_ms = now_ms();
                Some(guard.status.clone())
            } else {
                None
            }
        };

        if let Some(status) = changed_status {
            emit_connection_changed(&app, &status);
        }

        // 4. Esperar `poll_interval_ms` con cancelación inmediata
        let sleep_ms = inner.read().await.config.poll_interval_ms;
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_millis(sleep_ms)) => {}
            res = shutdown_rx.changed() => {
                if res.is_err() || *shutdown_rx.borrow() {
                    break;
                }
            }
        }
    }
}

// ============================================================================
// Tauri Commands canónicos (ver `crate::contracts::telemetry::commands`)
// ============================================================================

#[tauri::command]
pub async fn telemetry_get_status(
    service: State<'_, TelemetryService>,
) -> Result<TelemetryConnectionStatus, TelemetryError> {
    Ok(service.get_status().await)
}

#[tauri::command]
pub async fn telemetry_get_snapshot(
    service: State<'_, TelemetryService>,
) -> Result<Option<LiveMatchSnapshot>, TelemetryError> {
    Ok(service.get_snapshot().await)
}

#[tauri::command]
pub async fn telemetry_start(
    app: AppHandle,
    service: State<'_, TelemetryService>,
    config: Option<TelemetryConfig>,
) -> Result<TelemetryConnectionStatus, TelemetryError> {
    service.start(&app, config).await
}

#[tauri::command]
pub async fn telemetry_stop(
    app: AppHandle,
    service: State<'_, TelemetryService>,
) -> Result<TelemetryConnectionStatus, TelemetryError> {
    service.stop(&app).await
}

#[tauri::command]
pub async fn telemetry_update_config(
    app: AppHandle,
    service: State<'_, TelemetryService>,
    config: TelemetryConfig,
) -> Result<TelemetryConfig, TelemetryError> {
    service.update_config(&app, config).await
}
