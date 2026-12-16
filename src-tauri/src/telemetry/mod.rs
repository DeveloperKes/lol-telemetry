//! Servicio de telemetría local de League of Legends (Ticket: LOL-002).
//!
//! Implementa la ingestión local read-only (LCU + Live Client Data API en `127.0.0.1`),
//! normalización, motor de análisis y comandos/eventos IPC siguiendo estrictamente
//! los contratos congelados en `crate::contracts::telemetry`.

pub mod analysis;
pub mod lcu;
pub mod live_client;
pub mod lockfile;
pub mod service;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::contracts::telemetry::{
    MAX_POLL_INTERVAL_MS, MIN_POLL_INTERVAL_MS, TelemetryConfig, TelemetryError,
    TelemetryErrorCode, TelemetryErrorSource,
};

/// Host permitido estrictamente para comunicaciones locales con Riot / LoL.
pub const LOCAL_LOOPBACK_HOST: &str = "127.0.0.1";

/// Timeout por defecto para peticiones HTTP locales (LCU / Live Client Data).
pub const LOCAL_HTTP_TIMEOUT_MS: u64 = 1500;

/// Retorna el timestamp actual en milisegundos desde UNIX_EPOCH.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Construye un `TelemetryError` tipado con timestamp actual.
pub fn make_error(
    code: TelemetryErrorCode,
    source: TelemetryErrorSource,
    message: impl Into<String>,
    recoverable: bool,
) -> TelemetryError {
    TelemetryError {
        code,
        source,
        message: message.into(),
        recoverable,
        timestamp_ms: now_ms(),
    }
}

/// Valida `TelemetryConfig` conforme a los límites del contrato (`250..=5000 ms`).
pub fn validate_config(config: &TelemetryConfig) -> Result<(), TelemetryError> {
    if config.poll_interval_ms < MIN_POLL_INTERVAL_MS
        || config.poll_interval_ms > MAX_POLL_INTERVAL_MS
    {
        return Err(make_error(
            TelemetryErrorCode::InvalidConfig,
            TelemetryErrorSource::Config,
            format!(
                "pollIntervalMs ({}) fuera de rango permitido ({MIN_POLL_INTERVAL_MS}..={MAX_POLL_INTERVAL_MS})",
                config.poll_interval_ms
            ),
            true,
        ));
    }

    if let Some(ref custom_path) = config.custom_lockfile_path {
        if custom_path.trim().is_empty() {
            return Err(make_error(
                TelemetryErrorCode::InvalidConfig,
                TelemetryErrorSource::Config,
                "customLockfilePath no puede estar vacío cuando se especifica",
                true,
            ));
        }
    }

    Ok(())
}

/// Construye un cliente HTTPS dedicado exclusivamente a endpoints locales de Riot (`127.0.0.1`).
///
/// La aceptación del certificado autofirmado de Riot se restringe mediante validación
/// estricta de host (`127.0.0.1`) en cada invocación de cliente local.
pub fn build_local_https_client() -> Result<reqwest::Client, TelemetryError> {
    reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_millis(LOCAL_HTTP_TIMEOUT_MS))
        .no_proxy()
        .build()
        .map_err(|err| {
            make_error(
                TelemetryErrorCode::InternalError,
                TelemetryErrorSource::Internal,
                format!("No se pudo inicializar el cliente HTTPS local: {err}"),
                false,
            )
        })
}

/// Valida que una URL apunte estrictamente a `127.0.0.1` antes de emitir cualquier request.
pub fn ensure_loopback_url(url: &str) -> Result<(), TelemetryError> {
    let parsed = reqwest::Url::parse(url).map_err(|err| {
        make_error(
            TelemetryErrorCode::InternalError,
            TelemetryErrorSource::Internal,
            format!("URL local inválida: {err}"),
            false,
        )
    })?;

    if parsed.host_str() != Some(LOCAL_LOOPBACK_HOST) {
        return Err(make_error(
            TelemetryErrorCode::InternalError,
            TelemetryErrorSource::Internal,
            format!("Destino bloqueado por política local: solo se permite {LOCAL_LOOPBACK_HOST}"),
            false,
        ));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_poll_interval_bounds() {
        let mut cfg = TelemetryConfig::default();
        assert!(validate_config(&cfg).is_ok());

        cfg.poll_interval_ms = MIN_POLL_INTERVAL_MS;
        assert!(validate_config(&cfg).is_ok());

        cfg.poll_interval_ms = MAX_POLL_INTERVAL_MS;
        assert!(validate_config(&cfg).is_ok());

        cfg.poll_interval_ms = MIN_POLL_INTERVAL_MS - 1;
        let err = validate_config(&cfg).unwrap_err();
        assert_eq!(err.code, TelemetryErrorCode::InvalidConfig);
        assert_eq!(err.source, TelemetryErrorSource::Config);

        cfg.poll_interval_ms = MAX_POLL_INTERVAL_MS + 1;
        let err = validate_config(&cfg).unwrap_err();
        assert_eq!(err.code, TelemetryErrorCode::InvalidConfig);
    }

    #[test]
    fn rejects_blank_custom_lockfile_path() {
        let cfg = TelemetryConfig {
            custom_lockfile_path: Some("   ".to_string()),
            ..TelemetryConfig::default()
        };
        let err = validate_config(&cfg).unwrap_err();
        assert_eq!(err.code, TelemetryErrorCode::InvalidConfig);
    }

    #[test]
    fn enforces_loopback_host_only() {
        assert!(ensure_loopback_url("https://127.0.0.1:2999/liveclientdata/allgamedata").is_ok());
        assert!(ensure_loopback_url("https://example.com/test").is_err());
        assert!(ensure_loopback_url("https://localhost:2999/test").is_err());
    }
}
