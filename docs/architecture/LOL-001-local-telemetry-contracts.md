# Especificación Técnica — Acceso a Telemetría Local de League of Legends

- **Ticket:** `LOL-001`
- **Autor:** Lead Architecture (Sección 3.1 de `AGENTS.md`)
- **Rama asignada:** `arch/LOL-001-local-telemetry-contracts`
- **Estado:** Aprobado por el usuario (Fase 1 — Contratos congelados)
- **Contratos fuente:**
  - Rust: `src-tauri/src/contracts/telemetry.rs`
  - TypeScript: `src/contracts/telemetry.ts`

---

## 1. Objetivo y Alcance

Definir la arquitectura de ingestión local y los contratos IPC tipados entre el núcleo Rust (`src-tauri`) y el WebView TypeScript/React para consumir la telemetría local oficial de League of Legends en Windows, manteniendo desacoplamiento estricto entre células y cumplimiento total con las políticas de Riot Games / Vanguard.

## 2. Arquitectura de Ingestión Local (Rust Core)

Toda comunicación con el cliente de League of Legends ocurre exclusivamente dentro del proceso Rust (`src-tauri`) mediante tareas asíncronas en `tokio`:

1. **LCU (League Client Update — `127.0.0.1:<puerto_dinámico>`):**
   - Descubrimiento mediante lectura del `lockfile` (`process:pid:port:password:protocol`) en la ruta estándar de instalación o `customLockfilePath`.
   - Autenticación Basic (`riot:<password>`) confinada en memoria Rust; jamás se expone al WebView ni se persiste en logs.
   - Seguimiento de transiciones de `GameflowPhase` para activar/pausar el poller de partida.
2. **Live Client Data API (`https://127.0.0.1:2999/liveclientdata/allgamedata`):**
   - Activo durante `GameflowPhase::InProgress` (con *fallback* configurable si LCU no responde).
   - Poller asíncrono en `tokio` con `pollIntervalMs` acotado entre `250 ms` y `5000 ms` (por defecto `500 ms`).
   - Normalización de datos en `LiveMatchSnapshot` y emisión incremental de eventos `lol:game_event` y `lol:live_snapshot_updated`.

## 3. Seguridad, Capabilities y Cumplimiento Riot / Vanguard

- **Cero lectura de memoria / cero inyección:** Solo consumo read-only de endpoints HTTPS/WSS oficiales locales (`127.0.0.1`).
- **Aislamiento de WebView:** El Frontend no recibe permisos de red local ni acceso al filesystem para leer `lockfile`. Solo invoca los comandos Tauri registrados en este contrato.
- **TLS Local:** La aceptación del certificado autofirmado de Riot se limita estrictamente a `127.0.0.1` (preferiblemente fijando `riotgames.pem`).
- **Desacoplamiento entre células:** Frontend y Hardware (Ajazz) consumen únicamente los contratos de Tauri Commands/Events definidos aquí.

## 4. Contratos IPC Congelados

### 4.1. Tauri Commands (`invoke`)

| Comando | Entrada | Retorno (`Result<T, TelemetryError>`) |
| :--- | :--- | :--- |
| `telemetry_get_status` | — | `TelemetryConnectionStatus` |
| `telemetry_get_snapshot` | — | `Option<LiveMatchSnapshot>` |
| `telemetry_start` | `config?: TelemetryConfig` | `TelemetryConnectionStatus` |
| `telemetry_stop` | — | `TelemetryConnectionStatus` |
| `telemetry_update_config` | `config: TelemetryConfig` | `TelemetryConfig` |

### 4.2. Tauri Events (`listen` / `emit`)

| Evento | Payload |
| :--- | :--- |
| `lol:connection_changed` | `TelemetryConnectionStatus` |
| `lol:gameflow_changed` | `GameflowEvent` |
| `lol:live_snapshot_updated` | `LiveMatchSnapshot` |
| `lol:game_event` | `GameEvent` |
| `lol:telemetry_error` | `TelemetryError` |

## 5. Descomposición de Tickets y Ramas Git (Base: `develop`)

| Ticket | Célula / Rol | Rama Git Asignada | Criterios de Aceptación Principales |
| :--- | :--- | :--- | :--- |
| `LOL-001` | Lead Architecture | `arch/LOL-001-local-telemetry-contracts` | Contratos Rust/TS compilando y especificación congelada. |
| `LOL-002` | Desarrollador Backend | `feat/backend/LOL-002-local-telemetry-service` | Lectura segura de `lockfile`, cliente LCU (`GameflowPhase`), poller `127.0.0.1:2999`, validación de `TelemetryConfig` (`250..=5000 ms`), registro de los 5 comandos y emisión de los 5 eventos sin alterar `contracts/telemetry.rs`. |
| `LOL-003` | Desarrollador Frontend | `feat/frontend/LOL-003-telemetry-ipc-client` | Cliente tipado con `@tauri-apps/api`, hook/store reactivo y vista de diagnóstico de conexión/telemetría usando mocks hasta integración, sin lógica de negocio ni acceso directo a red local. |
| `LOL-004` | QA / DevOps | `test/qa/LOL-004-telemetry-contract-qa` | Mocks de LCU y Live Client Data (`2999`), tests de serialización/contrato Rust↔TS (`cargo test` + Vitest), verificación de fugas/recursos, auditoría de `capabilities` y aprobación de merge a `develop`. |
