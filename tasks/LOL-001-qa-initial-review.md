# Lista de Tareas — Revisión Inicial QA (`LOL-001` / `LOL-003`)

- **Autor:** QA / DevOps (Sección 3.4 de `AGENTS.md`)
- **Rama base de referencia:** `arch/LOL-001-local-telemetry-contracts`
- **Contrato de referencia:** `docs/architecture/LOL-001-local-telemetry-contracts.md`
- **Rama auditada en esta revisión:** `feat/frontend/LOL-003-telemetry-ipc-client` (commits `3df0574`, `88ceea4`, `c70e3d1`)
- **Estado general:** **APROBADO PARA MERGE A `develop`** (Todas las compuertas QA de `LOL-001`, `LOL-002`, `LOL-003` y `LOL-004` superadas en `test/qa/LOL-004-telemetry-contract-qa`).

---

## 1. Desarrollador Frontend (`LOL-003`)

- **Rama asignada:** `feat/frontend/LOL-003-telemetry-ipc-client`
- **Regla aplicable:** No alterar `src/contracts/telemetry.ts` ni añadir acceso directo a red local o lógica de negocio.

- [x] **[QA-001] [Media · Bloqueante] Corregir fuga de temporizador (`setInterval`) en cliente Mock:**
  - *Archivos:* `src/telemetry/mockClient.ts`, `src/telemetry/useTelemetry.ts`.
  - *Problema:* Al cambiar `sourceMode` o desmontar el componente con el mock iniciado, el `cleanup` de `useEffect` desuscribe los `unlisteners`, pero no detiene el `setInterval` (`stopLoop()`) de la instancia anterior de `mockClient`, manteniendo asignaciones periódicas en memoria.
  - *Criterio de aceptación:* Al cambiar de modo o desmontar el hook, el intervalo activo del mock se detiene sin dejar timers huérfanos.
  - *Validación QA:* Aprobado en commit `bc293bd` (`feat/frontend/LOL-003-telemetry-ipc-client`). `TelemetryClient.dispose?()` implementado en `mockClient.ts` (`stopLoop()` + limpieza de listeners) e invocado en el `cleanup` de `useEffect` en `useTelemetry.ts` (compatible con React StrictMode).
- [x] **[QA-002] [Baja] Evitar duplicación de errores en `errors` ante configuración inválida:**
  - *Archivos:* `src/telemetry/mockClient.ts`, `src/telemetry/useTelemetry.ts`.
  - *Problema:* `validateConfig` emite `lol:telemetry_error` y además lanza (`throw`) el mismo error; `useTelemetry` lo captura tanto en el listener del evento como en el `catch` de `start`/`updateConfig`, duplicando cada entrada.
  - *Criterio de aceptación:* Un error de validación genera un único registro en `errors`.
  - *Validación QA:* Aprobado en commit `bc293bd`. `validateConfig` ahora solo rechaza la promesa (`throw error`) sin emitir `lol:telemetry_error`, alineado con `[ARCH-01]`.
- [x] **[QA-003] [Baja] Limpiar estado residual y proteger `refresh()` ante cambio de `client`/`mode`:**
  - *Archivo:* `src/telemetry/useTelemetry.ts`.
  - *Problema:* Cambiar `sourceMode` no reinicia `snapshot`, `gameflowHistory` ni `gameEvents`, y `refresh()` no verifica si el efecto fue cancelado (`disposed`) antes de actualizar estado.
  - *Criterio de aceptación:* Al cambiar de modo se limpia el estado previo y las respuestas en vuelo de un cliente descartado se ignoran.
  - *Validación QA:* Aprobado en commit `bc293bd`. `useEffect` reinicia `status`, `snapshot`, `gameflowHistory`, `gameEvents`, `errors` e `isBusy`, y `activeClientRef` descarta respuestas en vuelo de clientes obsoletos en `refresh`, `start`, `stop` y `updateConfig`.
- [x] **[QA-004] [Informativa] Alinear valor por defecto de `autoStart` en modo Mock:**
  - *Archivo:* `src/telemetry/mockClient.ts`.
  - *Detalle:* `DEFAULT_TELEMETRY_CONFIG.autoStart` está en `false`, mientras `TelemetryConfig::default()` en `src-tauri/src/contracts/telemetry.rs` usa `auto_start: true`. Alinear o documentar explícitamente la excepción para el mock.
  - *Validación QA:* Aprobado en commit `bc293bd`. `DEFAULT_TELEMETRY_CONFIG.autoStart` alineado a `true` conforme a `TelemetryConfig::default()` en Rust.

---

## 2. Lead Architecture (`LOL-001`)

- **Rama asignada:** `arch/LOL-001-local-telemetry-contracts`

- [x] **[SEC-01] [Media · Bloqueante pre-empaquetado] Definir política CSP no nula en Tauri:**
  - *Archivo:* `src-tauri/tauri.conf.json` (`app.security.csp`).
  - *Problema:* Actualmente `"csp": null` deshabilita Content Security Policy en WebView2.
  - *Criterio de aceptación:* Política CSP explícita y mínima definida y aprobada antes de la integración/empaquetado.
  - *Validación QA:* Aprobado en commit `8d7fb0a`. Política mínima válida en Tauri v2 (`connect-src ipc: http://ipc.localhost`, sin `eval`/scripts inline, `object-src 'none'`, `frame-ancestors 'none'`); `cargo test` y `npm run build` pasan sin advertencias ni regresiones.
- [x] **[ARCH-01] [Baja] Precisar convención de propagación de `TelemetryError` entre comandos y eventos:**
  - *Archivo:* `docs/architecture/LOL-001-local-telemetry-contracts.md`.
  - *Detalle:* Definir si un comando Tauri que retorna `Err(TelemetryError)` debe además emitir `lol:telemetry_error` o reservar el evento únicamente para errores asíncronos de fondo (poller/LCU), asegurando consistencia entre `LOL-002` y `LOL-003`.
  - *Validación QA:* Aprobado en commit `8d7fb0a`. Regla de fuente única documentada en Sección 4.3 (`invoke` → solo `Err(TelemetryError)`; `lol:telemetry_error` → solo errores asíncronos de fondo) con trazabilidad en Sección 6 y cero alteraciones a contratos congelados.

---

## 3. Desarrollador Backend (`LOL-002`)

- **Rama asignada:** `feat/backend/LOL-002-local-telemetry-service`

- [x] **[QA-005] [Alta · Pendiente de auditoría] Preparar rama para auditoría QA independiente contra `LOL-001`:**
  - *Verificaciones requeridas:*
    - Inviolabilidad de `src-tauri/src/contracts/telemetry.rs`.
    - Lectura segura de `lockfile` sin exponer credenciales en logs ni al WebView.
    - TLS autofirmado restringido estrictamente a `127.0.0.1`.
    - Validación de `pollIntervalMs` en `250..=5000 ms`, registro de los 5 comandos y emisión de los 5 eventos.
    - Coherencia de emisión de `lol:telemetry_error` según definición de `[ARCH-01]`.
  - *Validación QA:* Aprobado en commit `2de0446` (`feat/backend/LOL-002-local-telemetry-service`). Resuelto `[QA-BE-01]` (`start()` y `update_config()` propagan errores solo vía `Err(TelemetryError)` sin emitir `lol:telemetry_error`), endurecido cliente HTTP con `Policy::none()` para redirecciones, contratos congelados intactos, `cargo test` (`10 passed; 0 failed`) y `npm run build` en verde. *(Nota opcional `[QA-BE-02]`: evaluar reinicio de `gameflow_phase` en `stop()`).*

---

## 4. QA / DevOps (`LOL-004`)

- **Rama asignada:** `test/qa/LOL-004-telemetry-contract-qa` (crear desde `arch/LOL-001-local-telemetry-contracts`)

- [x] **[QA-006] [Alta · Bloqueante para merge a `develop`] Configurar Vitest e implementar suite de pruebas de contrato Rust↔TS:**
  - Instalar y configurar **Vitest** (`npm test`) en el proyecto.
  - Implementar pruebas de serialización/contrato Rust (`cargo test`) y TypeScript (`Vitest`) con mocks de LCU y Live Client Data (`127.0.0.1:2999`).
  - Cubrir pruebas de limpieza de listeners/timers y validación de límites de `TelemetryConfig`.
  - *Validación QA:* Completado en `test/qa/LOL-004-telemetry-contract-qa`. Configurado `vitest.config.ts` y `npm test`; implementadas suites `src-tauri/tests/telemetry_contract_qa.rs` (8 tests de contratos `serde`, servidores HTTP mock loopback de LCU/Live Client, bloqueo de redirecciones y rangos) y `tests/telemetry.contract.test.ts` + `tests/useTelemetry.test.tsx` (10 tests Vitest cubriendo contratos IPC, `@tauri-apps/api`, `[ARCH-01]` y `[QA-001]`–`[QA-004]`).
- [x] **[QA-007] [Media] Ejecutar auditoría de `LOL-002` y re-auditoría de `LOL-003`:**
  - Auditar `feat/backend/LOL-002-local-telemetry-service` (`cargo test`, seguridad, concurrencia y cumplimiento Riot/Vanguard).
  - Re-auditar `feat/frontend/LOL-003-telemetry-ipc-client` tras la resolución de `[QA-001]`–`[QA-003]`.
  - Emitir aprobación formal de merge a `develop` una vez superadas todas las compuertas.
  - *Validación QA:* Todas las compuertas superadas (`cargo test`: 18/18 PASS; `npm test` Vitest: 10/10 PASS; `npm run build`: PASS; CSP y `capabilities` auditadas; cero modificaciones a código de producción). **Aprobado formalmente para integración en `develop`.**
