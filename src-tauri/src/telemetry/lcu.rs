//! Cliente LCU (League Client Update) sobre `127.0.0.1:<puerto_dinámico>` (Ticket: LOL-002).
//!
//! Consulta de solo lectura `/lol-gameflow/v1/gameflow-phase` autenticada con
//! Basic (`riot:<password>`) exclusivamente en memoria Rust.

use reqwest::StatusCode;
use reqwest::header::AUTHORIZATION;

use crate::contracts::telemetry::{
    GameflowPhase, TelemetryError, TelemetryErrorCode, TelemetryErrorSource,
};
use crate::telemetry::lockfile::{LockfileCredentials, discover_lockfile};
use crate::telemetry::{ensure_loopback_url, make_error};

const LCU_GAMEFLOW_PHASE_PATH: &str = "/lol-gameflow/v1/gameflow-phase";

/// Cliente local read-only para el API LCU.
#[derive(Clone)]
pub struct LcuClient {
    http: reqwest::Client,
}

impl LcuClient {
    pub fn new(http: reqwest::Client) -> Self {
        Self { http }
    }

    /// Descubre el lockfile y consulta la fase actual de Gameflow.
    pub async fn fetch_gameflow_phase(
        &self,
        custom_lockfile_path: Option<&str>,
    ) -> Result<GameflowPhase, TelemetryError> {
        let creds = discover_lockfile(custom_lockfile_path).await?;
        self.fetch_gameflow_phase_with_creds(&creds).await
    }

    /// Consulta `/lol-gameflow/v1/gameflow-phase` usando credenciales ya resueltas.
    pub async fn fetch_gameflow_phase_with_creds(
        &self,
        creds: &LockfileCredentials,
    ) -> Result<GameflowPhase, TelemetryError> {
        let url = format!("{}{}", creds.base_url(), LCU_GAMEFLOW_PHASE_PATH);
        ensure_loopback_url(&url)?;

        let response = self
            .http
            .get(&url)
            .header(AUTHORIZATION, creds.basic_auth_header())
            .send()
            .await
            .map_err(|err| {
                make_error(
                    TelemetryErrorCode::LcuUnreachable,
                    TelemetryErrorSource::Lcu,
                    format!("No se pudo contactar LCU en 127.0.0.1:{}: {err}", creds.port),
                    true,
                )
            })?;

        let status = response.status();
        if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            return Err(make_error(
                TelemetryErrorCode::LcuAuthFailed,
                TelemetryErrorSource::Lcu,
                format!("Autenticación rechazada por LCU (HTTP {})", status.as_u16()),
                true,
            ));
        }

        if !status.is_success() {
            return Err(make_error(
                TelemetryErrorCode::LcuUnreachable,
                TelemetryErrorSource::Lcu,
                format!("LCU respondió con estado inesperado (HTTP {})", status.as_u16()),
                true,
            ));
        }

        let body = response.text().await.map_err(|err| {
            make_error(
                TelemetryErrorCode::ParseError,
                TelemetryErrorSource::Lcu,
                format!("Error leyendo respuesta de LCU gameflow-phase: {err}"),
                true,
            )
        })?;

        parse_gameflow_phase_json(&body)
    }
}

/// Parsea el JSON retornado por `/lol-gameflow/v1/gameflow-phase` (e.g. `"InProgress"`).
pub fn parse_gameflow_phase_json(raw: &str) -> Result<GameflowPhase, TelemetryError> {
    let phase_str: String = serde_json::from_str(raw.trim()).map_err(|err| {
        make_error(
            TelemetryErrorCode::ParseError,
            TelemetryErrorSource::Lcu,
            format!("Payload inválido en LCU gameflow-phase: {err}"),
            true,
        )
    })?;

    match phase_str.as_str() {
        "None" => Ok(GameflowPhase::None),
        "Lobby" => Ok(GameflowPhase::Lobby),
        "Matchmaking" => Ok(GameflowPhase::Matchmaking),
        "ReadyCheck" => Ok(GameflowPhase::ReadyCheck),
        "ChampSelect" => Ok(GameflowPhase::ChampSelect),
        "GameStart" => Ok(GameflowPhase::GameStart),
        "InProgress" => Ok(GameflowPhase::InProgress),
        "Reconnect" => Ok(GameflowPhase::Reconnect),
        "WaitingForStats" => Ok(GameflowPhase::WaitingForStats),
        "PreEndOfGame" => Ok(GameflowPhase::PreEndOfGame),
        "EndOfGame" => Ok(GameflowPhase::EndOfGame),
        other => Err(make_error(
            TelemetryErrorCode::ParseError,
            TelemetryErrorSource::Lcu,
            format!("Fase Gameflow desconocida recibida desde LCU: {other}"),
            true,
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_known_gameflow_phases() {
        assert_eq!(parse_gameflow_phase_json("\"None\"").unwrap(), GameflowPhase::None);
        assert_eq!(parse_gameflow_phase_json("\"Lobby\"").unwrap(), GameflowPhase::Lobby);
        assert_eq!(
            parse_gameflow_phase_json("\"ChampSelect\"").unwrap(),
            GameflowPhase::ChampSelect
        );
        assert_eq!(
            parse_gameflow_phase_json("\"InProgress\"").unwrap(),
            GameflowPhase::InProgress
        );
        assert_eq!(
            parse_gameflow_phase_json("\"EndOfGame\"").unwrap(),
            GameflowPhase::EndOfGame
        );
    }

    #[test]
    fn rejects_unknown_or_malformed_phase() {
        let err = parse_gameflow_phase_json("\"UnknownPhase\"").unwrap_err();
        assert_eq!(err.code, TelemetryErrorCode::ParseError);
        assert_eq!(err.source, TelemetryErrorSource::Lcu);

        let err2 = parse_gameflow_phase_json("not-json").unwrap_err();
        assert_eq!(err2.code, TelemetryErrorCode::ParseError);
    }
}
