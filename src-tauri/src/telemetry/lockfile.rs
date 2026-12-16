//! Descubrimiento y lectura segura del `lockfile` de League of Legends (Ticket: LOL-002).
//!
//! Formato oficial de Riot: `process:pid:port:password:protocol`.
//! Las credenciales permanecen confinadas en memoria Rust y jamás se exponen en logs ni IPC.

use std::fmt;
use std::path::{Path, PathBuf};

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64_STANDARD};

use crate::contracts::telemetry::{TelemetryError, TelemetryErrorCode, TelemetryErrorSource};
use crate::telemetry::make_error;

/// Rutas estándar de instalación de League of Legends en Windows.
const DEFAULT_WINDOWS_LOCKFILE_PATHS: &[&str] = &[
    r"C:\Riot Games\League of Legends\lockfile",
    r"D:\Riot Games\League of Legends\lockfile",
    r"E:\Riot Games\League of Legends\lockfile",
    r"F:\Riot Games\League of Legends\lockfile",
];

/// Credenciales efímeras del cliente LCU local.
///
/// Implementa `Debug` de forma segura redactando `password`.
#[derive(Clone, PartialEq, Eq)]
pub struct LockfileCredentials {
    pub process_name: String,
    pub pid: u32,
    pub port: u16,
    password: String,
    pub protocol: String,
}

impl fmt::Debug for LockfileCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LockfileCredentials")
            .field("process_name", &self.process_name)
            .field("pid", &self.pid)
            .field("port", &self.port)
            .field("password", &"[REDACTED]")
            .field("protocol", &self.protocol)
            .finish()
    }
}

impl LockfileCredentials {
    /// Construye el valor del encabezado HTTP `Authorization: Basic <base64(riot:password)>`.
    pub fn basic_auth_header(&self) -> String {
        let raw = format!("riot:{}", self.password);
        format!("Basic {}", BASE64_STANDARD.encode(raw.as_bytes()))
    }

    /// URL base estrictamente en `127.0.0.1` para el cliente LCU.
    pub fn base_url(&self) -> String {
        format!("{}://127.0.0.1:{}", self.protocol, self.port)
    }
}

/// Parsea el contenido crudo de un `lockfile` (`process:pid:port:password:protocol`).
pub fn parse_lockfile_content(content: &str) -> Result<LockfileCredentials, TelemetryError> {
    let trimmed = content.trim();
    let parts: Vec<&str> = trimmed.split(':').collect();
    if parts.len() != 5 {
        return Err(make_error(
            TelemetryErrorCode::ParseError,
            TelemetryErrorSource::Lcu,
            "Formato inválido de lockfile: se esperaban 5 campos separados por ':'",
            true,
        ));
    }

    let process_name = parts[0].trim();
    let pid: u32 = parts[1].trim().parse().map_err(|_| {
        make_error(
            TelemetryErrorCode::ParseError,
            TelemetryErrorSource::Lcu,
            "PID inválido en lockfile",
            true,
        )
    })?;
    let port: u16 = parts[2].trim().parse().map_err(|_| {
        make_error(
            TelemetryErrorCode::ParseError,
            TelemetryErrorSource::Lcu,
            "Puerto inválido en lockfile",
            true,
        )
    })?;
    let password = parts[3].trim();
    let protocol = parts[4].trim().to_ascii_lowercase();

    if process_name.is_empty() || port == 0 || password.is_empty() {
        return Err(make_error(
            TelemetryErrorCode::ParseError,
            TelemetryErrorSource::Lcu,
            "Campos obligatorios vacíos o puerto cero en lockfile",
            true,
        ));
    }

    if protocol != "https" && protocol != "http" {
        return Err(make_error(
            TelemetryErrorCode::ParseError,
            TelemetryErrorSource::Lcu,
            format!("Protocolo no soportado en lockfile: {protocol}"),
            true,
        ));
    }

    Ok(LockfileCredentials {
        process_name: process_name.to_string(),
        pid,
        port,
        password: password.to_string(),
        protocol,
    })
}

/// Resuelve las rutas candidatas de `lockfile` según la configuración actual.
pub fn candidate_lockfile_paths(custom_path: Option<&str>) -> Vec<PathBuf> {
    if let Some(path) = custom_path.map(str::trim).filter(|p| !p.is_empty()) {
        return vec![PathBuf::from(path)];
    }

    let mut paths: Vec<PathBuf> = DEFAULT_WINDOWS_LOCKFILE_PATHS
        .iter()
        .map(PathBuf::from)
        .collect();

    if let Ok(program_files) = std::env::var("ProgramFiles") {
        paths.push(
            Path::new(&program_files)
                .join("Riot Games")
                .join("League of Legends")
                .join("lockfile"),
        );
    }

    paths
}

/// Busca y lee de forma asíncrona el `lockfile` de League of Legends.
pub async fn discover_lockfile(
    custom_path: Option<&str>,
) -> Result<LockfileCredentials, TelemetryError> {
    let candidates = candidate_lockfile_paths(custom_path);

    for path in &candidates {
        if let Ok(content) = tokio::fs::read_to_string(path).await {
            return parse_lockfile_content(&content);
        }
    }

    Err(make_error(
        TelemetryErrorCode::LockfileNotFound,
        TelemetryErrorSource::Lcu,
        "No se encontró el lockfile de League of Legends (cliente cerrado o ruta personalizada requerida)",
        true,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_lockfile_and_redacts_password() {
        let creds = parse_lockfile_content("LeagueClient:12345:54321:superSecretToken:https\n")
            .expect("valid lockfile");
        assert_eq!(creds.process_name, "LeagueClient");
        assert_eq!(creds.pid, 12345);
        assert_eq!(creds.port, 54321);
        assert_eq!(creds.protocol, "https");
        assert_eq!(creds.base_url(), "https://127.0.0.1:54321");

        let debug_str = format!("{creds:?}");
        assert!(!debug_str.contains("superSecretToken"));
        assert!(debug_str.contains("[REDACTED]"));

        // "riot:superSecretToken" en base64
        let expected_auth = format!(
            "Basic {}",
            BASE64_STANDARD.encode("riot:superSecretToken".as_bytes())
        );
        assert_eq!(creds.basic_auth_header(), expected_auth);
    }

    #[test]
    fn rejects_malformed_lockfile() {
        assert!(parse_lockfile_content("invalid").is_err());
        assert!(parse_lockfile_content("LeagueClient:notapid:54321:pw:https").is_err());
        assert!(parse_lockfile_content("LeagueClient:123:0:pw:https").is_err());
        assert!(parse_lockfile_content("LeagueClient:123:54321::https").is_err());
        assert!(parse_lockfile_content("LeagueClient:123:54321:pw:ftp").is_err());
    }

    #[test]
    fn uses_custom_path_exclusively_when_provided() {
        let paths = candidate_lockfile_paths(Some(r"G:\Games\LoL\lockfile"));
        assert_eq!(paths, vec![PathBuf::from(r"G:\Games\LoL\lockfile")]);
    }
}
