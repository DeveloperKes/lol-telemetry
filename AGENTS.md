# Arquitectura de Equipo de Desarrollo y Agentes — Proyecto Tauri + Rust & TypeScript (League of Legends & Ajazz)

Este documento define la estructura organizativa del equipo de desarrollo bajo una **jerarquía tradicional de ingeniería de software**, adaptada a agentes de IA para el diseño, implementación y validación de una aplicación de escritorio de alto rendimiento en **Tauri (Rust + TypeScript/React)** integrada con las APIs de **League of Legends** y periféricos **Ajazz**.

---

## 1. Jerarquía del Equipo de Desarrollo y Segregación de Fases

El flujo operativo separa estrictamente las fases de **Planificación**, **Ejecución/Desarrollo** y **Verificación/Pruebas** para evitar decisiones arquitectónicas improvisadas, código acoplado y auto-aprobación de errores:

1. **Nivel Directivo — Planificación y Diseño Técnico:**
   * **Lead Architecture:** Define la arquitectura del sistema, los contratos de comunicación entre Rust y TypeScript (Tauri Commands, Events y DTOs tipados), los estándares de seguridad de Tauri (Capabilities/Permissions, CSP) y descompone los requerimientos en especificaciones técnicas atómicas. No escribe código de producción de módulos finales ni aprueba sus propias entregas sin pasar por QA.
2. **Nivel de Ejecución — Desarrollo Especializado (Células Desacopladas):**
   * **Desarrolladores Backend (Core / Tauri Rust & APIs):** Implementan el núcleo nativo en Rust (`src-tauri`), servicios de ingestión de datos (LCU, Live Client Data, Riot API) y el motor estadístico/de decisión concurrente.
   * **Desarrolladores Frontend (Tauri WebView / React + TypeScript):** Implementan la lógica de estado de la interfaz, integración con `@tauri-apps/api` (`invoke` y `listen`) y renderizado de vistas y overlays.
   * **Desarrolladores Hardware (HID / Ajazz en Rust):** Implementan los drivers de comunicación USB/HID nativos en Rust (`hidapi` / `rusb`), renderizado de bitmaps para teclas/pantallas LCD y control de iluminación RGB en dispositivos Ajazz.
   * **Interfaz / UI-UX:** Diseña los sistemas visuales, flujos de interacción, ergonomía del overlay no intrusivo, activos gráficos y layouts responsivos tanto para escritorio como para las pantallas integradas Ajazz.
3. **Nivel Independiente — Verificación, Calidad y Empaquetado:**
   * **QA / DevOps:** Audita de forma independiente los entregables contra los contratos definidos por Lead Architecture. Ejecuta pruebas unitarias (Rust `cargo test` y Vitest), de integración con mocks, End-to-End (E2E) y gestiona el empaquetado/compilación para Windows 11. Tiene capacidad de bloqueo (veto) sobre cualquier merge a producción.

### Regla de Segregación entre Planificación, Desarrollo y Pruebas

* **Planificación → Desarrollo:** Ningún desarrollador inicia implementación sin una especificación y contrato de datos aprobados por **Lead Architecture**.
* **Desarrollo → Pruebas:** Ningún agente de desarrollo escribe ni modifica las suites de aceptación finales que validan su propio código; **QA / DevOps** mantiene los tests de contrato y regresión de forma independiente.
* **Comunicación entre Células:** Los desarrolladores Frontend, Backend y Hardware no acoplan llamadas directas entre sí; toda interacción ocurre exclusivamente mediante los contratos de Comandos y Eventos de Tauri definidos por Lead Architecture.

---

## 2. Flujo de Trabajo Operativo (Ciclo de Vida de Tareas)

1. **Fase 1 — Definición y Arquitectura (Lead Architecture + Interfaz/UI-UX):**
   * Lead Architecture recibe el requerimiento funcional, diseña la solución, define los esquemas compartidos Rust/TypeScript (structs con `serde`, `TauriCommands`, `TauriEvents`), especifica la nomenclatura de ramas Git y divide el trabajo en tickets técnicos independientes.
   * En paralelo, Interfaz/UI-UX define los wireframes, tokens de diseño, componentes base y especificaciones visuales para pantalla y hardware LCD.
2. **Fase 2 — Implementación Paralela (Desarrolladores Backend, Frontend y Hardware):**
   * Cada célula implementa su módulo dentro de su rama o *worktree* asignado, siguiendo estrictamente las interfaces acordadas y utilizando mocks de los demás módulos cuando aún no están listos.
3. **Fase 3 — Validación, Auditoría y Empaquetado (QA / DevOps):**
   * QA ejecuta la batería automatizada (`cargo test` + Vitest + WebDriver/Playwright para Tauri), verifica el cumplimiento de permisos (Tauri Capabilities), ausencia de fugas de memoria y respeto a los límites de Riot Games / Vanguard.
   * Si falla una validación, el ticket regresa a la célula correspondiente con un reporte reproducible; si pasa, se aprueba la integración de la rama y el empaquetado.
4. **Fase 4 — Resolución de Excepciones (Escalamiento):**
   * Ante bloqueos técnicos complejos, cuellos de botella críticos o rediseños estructurales, el incidente escala a Lead Architecture (o al especialista correspondiente) con autorización temporal de potencia alta.

---

## 3. Definición Detallada de Roles, Responsabilidades y Límites

### 3.1. Lead Architecture

* **Responsabilidad Principal:** Gobernanza técnica, diseño de la arquitectura de Tauri (Rust Core / IPC / WebView), definición de contratos Rust-TypeScript y revisión estructural de código.
* **Alcances:**
  * Diseño de topología de procesos/hilos en Rust, canales de comandos/eventos tipados y políticas de seguridad (Capabilities, ACLs, CSP).
  * Definición de contratos de datos entre Backend, Frontend y Hardware.
  * Descomposición de épicas en tareas acotadas para los agentes de desarrollo, asignación explícita de ramas Git por ticket y revisión de Pull Requests críticos.
* **Límites:** No implementa componentes visuales ni lógica rutinaria de endpoints; no ejecuta ni aprueba la certificación final de QA.

### 3.2. Desarrolladores (Frontend / Backend / Hardware)

* **Desarrollador Backend (Tauri Rust Core, APIs LoL & Motor de Análisis):**
  * *Alcances:* Conexión asíncrona (`tokio` / `reqwest` / `tokio-tungstenite`) con LCU, Live Client Data (puerto 2999) y Riot API; gestión de caché, rate limits y tareas concurrentes en Rust para cálculos estadísticos y recomendaciones de partida.
  * *Límites:* Prohibido manipular el DOM o incluir lógica de presentación visual; prohibido acceder directamente a puertos USB/HID (delega al módulo de Hardware).
* **Desarrollador Frontend (Tauri WebView / React + TypeScript):**
  * *Alcances:* Implementación de componentes reactivos, gestión de ventanas `WebviewWindow` y overlays transparentes (`setIgnoreCursorEvents`), consumo seguro de comandos y eventos de Tauri (`@tauri-apps/api`).
  * *Límites:* Prohibido ejecutar lógica nativa de sistema fuera de los comandos autorizados, almacenar credenciales sensibles en el cliente o recalcular métricas de negocio.
* **Desarrollador Hardware (Integración Ajazz en Rust):**
  * *Alcances:* Detección hot-plug USB/HID mediante crates nativos (`hidapi` / `rusb`), envío de paquetes binarios, generación de bitmaps para teclas/pantallas LCD, perfiles RGB y emisión limpia de pulsaciones físicas hacia el bus de eventos de Tauri.
  * *Límites:* Prohibido consultar APIs de red directamente o implementar macros automatizadas dentro de League of Legends que infrinjan políticas anti-cheat (Vanguard).

### 3.3. Interfaz / UI-UX

* **Responsabilidad Principal:** Diseño de experiencia de usuario, arquitectura de información visual y sistemas de diseño para escritorio y micro-pantallas Ajazz.
* **Alcances:**
  * Diseño de paneles de configuración, HUD/overlays superpuestos de baja distracción visual y estados de alerta.
  * Creación de sistemas de diseño (Tailwind/CSS), iconografía, paletas de color, tipografía y layouts adaptados a las resoluciones específicas de las teclas LCD de Ajazz.
  * Definición de estados de interacción (hover, activo, alerta crítica, desconectado).
* **Límites:** No escribe lógica de acceso a datos, comandos en Rust, drivers USB ni suites de pruebas automatizadas.

### 3.4. QA / DevOps

* **Responsabilidad Principal:** Aseguramiento de calidad, validación de contratos, pruebas de integración, rendimiento, seguridad y empaquetado multiplataforma.
* **Alcances:**
  * Diseño y ejecución de pruebas unitarias (`cargo test` y Vitest), pruebas de contrato Rust-TS y pruebas E2E para Tauri.
  * Creación de simuladores (mocks) de LCU/Live Client Data y dispositivos virtuales Ajazz.
  * Auditoría de memoria, latencia de renderizado, configuración de permisos en `tauri.conf.json`, aprobación de merges de ramas validadas, empaquetado de instaladores (Windows 11) y cumplimiento normativo de Riot Games.
* **Límites:** No modifica código fuente de producción para corregir bugs (reporta y bloquea para que el desarrollador lo resuelva).

---

## 4. Política de Asignación de Potencia de Modelos (Eficiencia por Defecto)

Para optimizar costos, latencia y consumo energético durante el desarrollo asistido por agentes, se establece una **asignación escalonada conservadora (niveles bajos y medios por defecto)**, reservando los modelos de **potencia alta exclusivamente para excepciones justificadas**:

| Rol del Equipo | Potencia por Defecto | Tareas Cubiertas en Modo Normal | Criterio de Escalamiento a Potencia Alta (Solo Excepciones) |
| :--- | :--- | :--- | :--- |
| **Lead Architecture** | **Media** | Redacción de contratos Rust/TS, descomposición de tareas, revisión estándar de PRs y documentación técnica. | Diseño inicial de arquitectura crítica, resolución de condiciones de carrera en Rust/async o auditoría profunda de seguridad. |
| **Desarrollador Backend** | **Media** | Implementación de clientes HTTP/WS en Rust, mapeo de structs `serde`, manejo de errores estándar y reglas estadísticas lineales. | Optimización de concurrencia en `tokio`, depuración de deadlocks/borrowing complejo o fallos intermitentes de red. |
| **Desarrollador Frontend** | **Baja / Media** | Maquetación de componentes (**Baja**), enlace de comandos/eventos Tauri, gestión de estado de vistas y ajustes de estilos (**Media**). | Depuración de fugas de memoria en WebView2, problemas complejos de transparencia click-through multi-monitor o rendimiento GPU. |
| **Desarrollador Hardware** | **Media** | Mapeo de eventos de teclas, actualización de estados RGB predefinidos y envío de buffers estándar vía `hidapi`. | Ingeniería inversa de protocolos binarios HID propietarios de Ajazz o resolución de conflictos de drivers nativos en Windows. |
| **Interfaz / UI-UX** | **Baja / Media** | Generación de variantes de estilo, tokens CSS/Tailwind, micro-copys e iconos SVG simples (**Baja**); flujos completos de usuario y layouts LCD (**Media**). | Rediseño integral de la experiencia de usuario tras pruebas de usabilidad fallidas o sistemas visuales multi-dispositivo complejos. |
| **QA / DevOps** | **Baja / Media** | Generación de datos mock, tests unitarios repetitivos y ejecución de regresiones (**Baja**); diseño de suites E2E, CI/CD y validación de contratos (**Media**). | Análisis de causa raíz (RCA) de fallos no deterministas (flaky tests), profiling avanzado de memoria o problemas de firma/empaquetado nativo. |

### Reglas de Gobernanza sobre el Uso de Potencia Alta

1. **Desactivación Automática:** Toda elevación a potencia alta aplica únicamente al ticket o sub-tarea excepcional; al cerrarse, el agente retorna inmediatamente a su nivel **Bajo** o **Medio** asignado.
2. **Justificación Explícita:** Ningún rol puede auto-escalarse a potencia alta para tareas rutinarias (CRUD, estilos básicos, mocks simples o documentación estándar).

---

## 5. Restricciones Globales Obligatorias (Aplicables a Todos los Roles)

Estas cinco restricciones transversales son de cumplimiento estricto e innegociable para cualquier agente o miembro del equipo en todas las fases del proyecto:

1. **Inviolabilidad del Contrato:** Ningún rol puede alterar, omitir o eludir los esquemas de datos, structs de Rust, interfaces TypeScript, comandos/eventos de Tauri ni criterios de aceptación previamente aprobados por **Lead Architecture**. Cualquier modificación requiere una solicitud formal de cambio aprobada antes de tocar código o pruebas.
2. **Autonomía y Delegación Estricta:** Cada rol ejecuta exclusivamente las tareas dentro de su ámbito definido y nunca invade responsabilidades de otra célula o fase. Ante requerimientos o bloqueos fuera de su competencia, debe delegar o escalar formalmente al rol correspondiente en lugar de improvisar soluciones.
3. **Trazabilidad Obligatoria:** Toda decisión arquitectónica, cambio de código, ejecución de prueba, escalamiento de potencia o bloqueo debe quedar registrado con identificador de tarea/ticket, autor, justificación y referencia al contrato o requerimiento que lo origina.
4. **Lectura Previa Antes de Ejecutar:** Ningún agente puede crear, modificar o validar código, contratos o configuraciones sin haber leído e inspeccionado previamente los archivos existentes, especificaciones técnicas, interfaces y el estado actual del repositorio relevantes para su tarea.
5. **Control de Versiones y Aislamiento de Ramas (Git):** Ningún agente puede realizar commits o merges directos sobre `main` o `develop`. **Lead Architecture** define la nomenclatura de la rama en el plan de acción de cada ticket; los agentes de ejecución trabajan exclusivamente dentro de esa rama asignada (o su *worktree* correspondiente) con commits atómicos y trazables, y solo **QA / DevOps** puede aprobar su integración tras superar las validaciones.