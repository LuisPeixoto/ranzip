<!-- ranzip-readme-version: 0.28.0 -->
<p align="center">
<a href="https://ranzip.com/es/"><img src="docs/readme/hero-es.svg" width="100%" alt="Ranzip. Agentes que hacen trabajo real, bajo las reglas que tú pones." /></a>
</p>

<h1 align="center"><img src="docs/images/icon.png" width="32" height="32" align="top" alt="" /> Ranzip</h1>

<p align="center"><a href="README.md">English</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · Español · <a href="README.zh-CN.md">简体中文</a></p>

<p align="center">
  <a href="https://github.com/LuisPeixoto/ranzip/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/LuisPeixoto/ranzip?style=flat-square&color=960756&labelColor=210120&label=release" /></a>
  <a href="https://github.com/LuisPeixoto/ranzip/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/LuisPeixoto/ranzip/ci.yml?branch=main&style=flat-square&labelColor=210120&label=CI" /></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-960756?style=flat-square&labelColor=210120" /></a>
  <a href="https://github.com/LuisPeixoto/ranzip/releases/latest"><img alt="macOS, Windows and Linux" src="https://img.shields.io/badge/macOS%20%C2%B7%20Windows%20%C2%B7%20Linux-790355?style=flat-square" /></a>
  <a href="https://ranzip.com/es/"><img alt="ranzip.com" src="https://img.shields.io/badge/ranzip.com-cd274f?style=flat-square" /></a>
</p>

<p align="center">
  <a href="https://ranzip.com/es/"><strong>Sitio web</strong></a> ·
  <a href="https://ranzip.com/docs/getting-started/"><strong>Documentación</strong></a> ·
  <a href="https://github.com/LuisPeixoto/ranzip/releases/latest"><strong>Descargar</strong></a> ·
  <a href="docs/roadmap.md"><strong>Hoja de ruta</strong></a>
</p>

Ranzip es el harness que va debajo del modelo. Decide qué puede ver y hacer un agente, se detiene y llama a una persona cuando importa, y guarda el registro de todo. Sea cual sea el modelo que piensa.

> [!NOTE]
> **En desarrollo inicial.** Descarga la [versión más reciente](https://github.com/LuisPeixoto/ranzip/releases/latest), o sigue lo hecho y lo que viene en la [hoja de ruta](docs/roadmap.md).
> **Un proveedor en la nube recibe la conversación de una ejecución**; usa `--local-only` para mantenerlo todo en tu computadora.

<p align="center">
<img src="docs/screenshots/work-plan-light.png" width="100%" alt="El plan en revisión: quién hace qué, qué alcanza cada uno, las tareas en orden, la API y los datos" />
<br /><sub>El plan que lees antes de que se construya nada.</sub>
</p>

## La idea

Un modelo puede ser potente. La fuerza está en la *integración, la orquestación y el control.*

Ranzip es la infraestructura que va debajo. No depende de un modelo, y su núcleo no sabe cuál hay detrás.

<table>
<tr>
<td width="33%" valign="top">
<img src="docs/readme/icon-see.svg" width="40" height="40" alt="" />
<p><strong>Qué puede ver</strong><br />Cada ejecución tiene permisos explícitos: carpetas, sitios, herramientas. Lo que nunca se le dio no lo alcanza, aunque lo pida, y una instrucción escondida en el resultado de una herramienta no desbloquea nada.</p>
</td>
<td width="33%" valign="top">
<img src="docs/readme/icon-act.svg" width="40" height="40" alt="" />
<p><strong>Qué puede hacer</strong><br />Cada llamada a una herramienta se comprueba con las reglas antes de ejecutarse. El dinero, el tiempo, los pasos y el tamaño tienen un límite, y una ejecución que pasa de un límite se detiene con un motivo.</p>
</td>
<td width="33%" valign="top">
<img src="docs/readme/icon-approve.svg" width="40" height="40" alt="" />
<p><strong>Cuándo una persona dice que sí</strong><br />Una llamada que cambia algo te espera. Tu respuesta queda atada a esa llamada exacta, vale una vez y sobrevive a cerrar el programa.</p>
</td>
</tr>
</table>

## Cómo funciona

<p align="center"><img src="docs/readme/journey-es.svg" width="100%" alt="Tú lo describes. Un equipo lo planifica. Tú apruebas una vez." /></p>

En un sistema nuevo no se escribe código primero. El equipo anota lo que pediste, dibuja las pantallas, planifica el trabajo, y tú lo lees todo antes de que se construya nada.

1. **Anota lo que pediste.** El asistente te entrevista y después un analista escribe los requisitos: quién lo usa, qué puede hacer, las reglas y criterios de aceptación numerados. No se construye nada a ojo.
2. **Dibuja las pantallas.** Un diseñador dibuja cada pantalla en HTML y CSS simples, enlazada a los requisitos. Navegas por ellas en una vista previa que no ejecuta scripts y no alcanza nada.
3. **Los arquitectos planifican la construcción.** Los arquitectos cierran la API y el modelo de datos y dividen el trabajo en tareas pequeñas, cada una con un responsable, lo que espera y cómo saber que está hecha.
4. **Una aprobación, atada a lo que leíste.** Ves el coste, los límites y el sobre de lo que los agentes pueden alcanzar. Pulsar Start aprueba exactamente eso, y nada más.
5. **Construye en una copia, y nada sale.** El trabajo ocurre en una copia de tu repositorio, dentro del sandbox del sistema. Un push, una pull request o un mensaje esperan en una bandeja de salida hasta que los envíes.

[Lee cómo se ejecuta el trabajo](docs/work.md)

## Control

Nada está permitido por defecto, y todo queda registrado. Esta es la tarjeta de aprobación de la app, en pequeño: una aprobación, para una llamada exacta.

<p align="center"><img src="docs/readme/approval-es.svg" width="88%" alt="Se necesita aprobación: notes.put. rechazada · esta aprobación ya se usó. Vuelve a preguntar." /></p>

- **Atada a la llamada exacta.** Una aprobación queda atada a la herramienta y a sus argumentos por una huella. Cambia una letra y vuelve a preguntar.
- **Vale una vez.** Una respuesta no se puede reutilizar en otra llamada, y un modelo no puede falsificar una.
- **Sobrevive a una caída.** El estado se guarda tras cada paso. Una herramienta que terminó nunca se ejecuta dos veces, y una que no se puede repetir pregunta antes.
- **Deja un registro.** Eventos ordenados que se pueden reproducir, con los secretos eliminados de los eventos y de los logs.

[Lee cómo funcionan los permisos](docs/permissions.md)

## Lo más destacado

### <img src="docs/readme/icon-approve.svg" width="24" height="24" align="top" alt="" /> Control y seguridad

- **Nada está permitido por defecto.** Una ejecución tiene permisos explícitos. Una herramienta que nunca se le dio al modelo se rechaza aunque la pida, y un prompt inyectado en el resultado de una herramienta no desbloquea nada.
- **Una persona en el circuito, imposible de falsificar.** Una llamada que cambia algo suspende la ejecución hasta que una persona responde. La respuesta queda ligada a la herramienta y los argumentos exactos (con un hash), se da una sola vez y sobrevive al cierre del programa.
- **Sobrevive a los fallos.** El estado se guarda en SQLite tras cada paso. Una ejecución detenida continúa desde su punto de control; una herramienta terminada nunca se ejecuta dos veces, y una que no puede repetirse con seguridad te pregunta primero.
- **Tú decides cuánto pregunta cada agente.** Cuatro [niveles](docs/agents.md#what-it-may-do-without-asking), de *solo sugiere* a *de confianza*, con excepciones por herramienta y la opción *aprobar y no volver a preguntar*. Sus servidores MCP, herramientas, sitios y carpetas se [eligen en una sola pantalla](docs/agents.md#choosing-what-it-may-do-in-the-app), resumidos en una frase.
- **Todo queda registrado.** Eventos ordenados y reproducibles; un resumen de modelo, herramientas, tiempos y uso; spans que siguen los nombres de OpenTelemetry GenAI (y pueden ir a tu colector, desactivado por defecto); secretos ocultos en eventos y registros.
- **Borra lo que quieras.** Ejecuciones, conversaciones, agentes, flujos, evaluaciones, recuerdos y proveedores; el [contenido desaparece del archivo de la base de datos](docs/persistence.md#deleting-runs) y solo quedan fechas y costo, para que un presupuesto no se reinicie.
- **Acotado.** Iteraciones, llamadas a herramientas, tokens, costo, tiempo, tamaño de la salida: cada límite es explícito y falla con un motivo claro.

### <img src="docs/readme/icon-agents.svg" width="24" height="24" align="top" alt="" /> Agentes y equipos

- **Agentes en los que puedes confiar para cambiar.** [Agentes](docs/agents.md) reutilizables con instrucciones, [habilidades](docs/skills.md) (con [paquetes](docs/skills.md#packages) fijados y en sandbox cuando los necesitan), herramientas, memoria propia y una lista de modelos. Cada cambio es una versión, cada ejecución registra cuál usó y las [evaluaciones](docs/evals.md) dicen si un cambio empeoró al agente. Empieza de cero, desde una descripción o desde veinticinco agentes listos, conversa con ellos en la app o llámalos por MCP.
- **Agentes que trabajan juntos.** Un agente consulta a otros, varios a la vez y varios niveles abajo, con una sola herramienta, `agents.delegate`. Los [equipos](docs/teams.md) dicen quién dirige y a quién se puede consultar. El padre espera sin ocupar un worker, lo que gasta y puede hacer solo **se reduce** árbol abajo, una aprobación pedida en cualquier nivel llega hasta ti y la app dibuja el [árbol](docs/orchestration.md) completo.
- **Una organización de colaboradores con la correa que tú pones.** Los [colaboradores](docs/workforce.md) son tus agentes con un rol, un departamento y alguien ante quien responder. Cinco niveles de autonomía, un presupuesto semanal y un tiempo por tarea deciden lo que hacen sin preguntar; las herramientas que siempre preguntan siguen preguntando. Un gestor virtual planifica la semana y escribe el informe del viernes, con un horario apagado hasta que lo enciendas.
- **Ver por qué, y volver a intentarlo.** El [razonamiento](docs/providers.md#reasoning) de un modelo aparece a medida que llega; una ejecución terminada se puede [repetir con otro modelo](docs/runtime.md#replaying-a-run) sin ejecutar nada dos veces; las [suites](docs/evals.md#suites-and-regressions) detectan respuestas que empeoraron.

### <img src="docs/readme/icon-work.svg" width="24" height="24" align="top" alt="" /> Trabajo y entrega

- **Entrega un objetivo; revisa lo que vuelve.** El [trabajo](docs/work.md) lo hacen agentes en rondas, sobre una copia de tu repositorio, dentro de un sobre que apruebas una vez: dinero, tiempo, agentes, quién puede usar qué y qué puede esperar para enviarse. **Nada lo interrumpe.** Los comandos corren en la copia y en el sandbox del sistema operativo, sin red; los agentes de arriba aprueban lo que necesitan los de abajo, y cada rechazo dice qué hacer; lo que saldría de tu computadora (push, pull request, mensaje) espera en una **bandeja de salida**. Al final, una confirmación entrega la rama y envía lo que elegiste. Donde el sistema no puede confinar comandos (Windows, por ahora), siguen preguntando.
- **Un sistema nuevo empieza por sus requisitos y pantallas.** El asistente te entrevista con palabras sencillas; el equipo escribe [requisitos numerados y pantallas HTML](docs/requirements-and-screens.md) que recorres en una vista previa aislada. Nada se construye hasta que pulsas Iniciar sobre lo que revisaste.
- **Los arquitectos planifican antes del código.** La API y el modelo de datos se cierran y la construcción se divide en [tareas pequeñas con responsable y dependencias](docs/planning.md), visibles antes de empezar y en un tablero; un cambio posterior replanifica solo lo que toca.
- **Probado, no solo en verde.** Un sistema nuevo se ejecuta en el sandbox y se usa en un navegador que no alcanza nada más: cada criterio de aceptación necesita prueba, cada pantalla aprobada se compara con la construida, una página rota impide la entrega y el código lo revisa un agente que no lo escribió ([calidad verificada](docs/verification.md)).
- **Di lo que quieres; aprueba lo que se hace.** El [asistente](docs/assistant.md) lee tus agentes, equipos, flujos, proyectos y ejecuciones, y cuando algo debe cambiar escribe un **plan** que lees antes: qué crea, qué reutiliza, qué no puede y qué te seguirá preguntando. No tiene herramientas que escriban; solo tú apruebas un plan, y borrar, ampliar accesos, conectar, gastar y los disparadores sin supervisión preguntan otra vez. En la app (⌘J), con `ranzip assistant` o por MCP.
- **Trabajo que corre solo y se detiene por ti.** Los [flujos](docs/workflows.md) unen disparadores (horario, webhook, evento), agentes, condiciones y aprobaciones en un grafo que dibujas. Tienen versiones, la prueba pregunta antes de cada acción, un paso que envía sin preguntar se confirma al publicar, la aprobación queda ligada a lo que viste y un presupuesto diario, semanal o mensual les impide gastar más.
- **Tareas que tus agentes toman.** Los [proyectos](docs/projects.md) reúnen tareas tuyas y de tus agentes en tablero, lista y línea de tiempo. Mover la tarea de un agente a *En curso* inicia su ejecución, la terminada llega a *Revisión* con su respuesta, los tableros aceptan columnas propias, las tareas pueden repetirse y el gestor planifica con herramientas que preguntan antes de cambiar.

### <img src="docs/readme/icon-memory.svg" width="24" height="24" align="top" alt="" /> Modelos, memoria y conexiones

- **Independiente del modelo.** El bucle habla con un pequeño contrato, `ModelGateway`. [Anthropic, OpenAI, Gemini, servidores compatibles y Ollama](docs/providers.md) se conectan detrás; las claves quedan en el llavero del sistema; las rutas pasan a una alternativa cuando un proveedor falla.
- **Una memoria que tú controlas.** Hechos y preferencias que una persona aprueba (durante una ejecución el modelo solo propone), lo que un agente al que dejas [aprender](docs/memory.md#memory-that-learns) toma de tus palabras, ejecuciones anteriores, carpetas de documentos citados (al día, con PDF escaneados leídos en tu equipo) y un registro del trabajo pasado, por palabra clave o, si eliges un modelo, por significado. Un [grafo](docs/memory.md#the-memory-graph) muestra cómo se relaciona todo. Lo que recibe una ejecución queda registrado y visible. Ver [memoria](docs/memory.md) y [conocimiento](docs/knowledge.md).
- **Se conecta con el exterior, bajo tus reglas.** Un [cliente MCP](docs/mcp.md) (stdio y HTTP, OAuth) con herramientas fijadas y revisadas por ti, servidores locales en [sandbox](docs/mcp.md#the-sandbox-of-a-local-server), [integraciones nativas](docs/integrations.md) (HTTP, GitHub, GitLab, Jira, Slack, Discord, SQLite, Postgres) con permisos por recurso, inicio de sesión y pull requests, [herramientas de git](docs/tools.md#git) que impiden que un repositorio ejecute nada, un [sandbox WebAssembly](docs/sandbox.md) para código y `ranzip mcp serve` para compartir tu memoria o ejecutar y aprobar desde otras herramientas.

### <img src="docs/readme/icon-platform.svg" width="24" height="24" align="top" alt="" /> Plataforma

- **En tu idioma.** La app sigue el idioma del sistema y habla inglés, [Português (Brasil), Español y 简体中文](docs/translating.md), con fechas, números y dinero como los escribe tu idioma. Las correcciones de hablantes nativos son bienvenidas.
- **Una sola base de código, tres sistemas.** Núcleo en Rust, shell en Tauri, probado en macOS, Windows y Linux.

## Capturas de pantalla

Las imágenes de abajo son anteriores a la versión 0.27.0: la barra superior, Inicio, Ajustes, los modelos de IA y la caja de mensaje del asistente se ven distintos.

### Asistente y trabajo

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/assistant-plan-dark.png" alt="Un plan del asistente: los pasos en orden, los que vuelven a preguntar, lo que solo tú puedes hacer y el botón de aprobar" />
<br /><sub>El asistente propone; tú lees el plan.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/assistant-done-light.png" alt="Un plan que la plataforma aplicó: todos los pasos hechos, con la huella de lo que se aprobó" />
<br /><sub>Un plan aprobado, aplicado paso a paso.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/assistant-panel-light.png" alt="El panel del asistente sobre la pantalla de Ejecuciones, abierto con ⌘J" />
<br /><sub>⌘J abre la misma conversación en cualquier pantalla.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/work-proofs-light.png" alt="Las pruebas de un trabajo terminado: cada pantalla aprobada junto a la construida, y la revisión de un agente que no escribió nada de él" />
<br /><sub>Prueba: pantallas aprobadas junto a las construidas.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/work-replan-light.png" alt="Un cambio pedido durante la construcción: solo la tarea nueva espera tu aprobación" />
<br /><sub>Un cambio replanifica solo lo que toca.</sub>
</td>
<td width="50%"></td>
</tr>
</table>

### Ejecuciones y aprobaciones

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/images/ui-new-run.png" alt="Nueva ejecución" />
<br /><sub>Elige lo que una ejecución puede usar. Lo que cambia algo avisa que pregunta antes.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/run-approval-es-light.png" alt="Tarjeta de aprobación" />
<br /><sub>La herramienta, los argumentos exactos, por qué se te pregunta y la huella de la llamada.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/approval-git-push-light.png" alt="Un git push esperando aprobación, con el remoto, la rama, el commit y el diff" />
<br /><sub>El push pregunta con el commit exacto y su diff, y nunca fuerza.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/approval-db-light.png" alt="Un cambio en la base de datos esperando aprobación" />
<br /><sub>Lo que haría un cambio, con el SQL resaltado.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/replay-compare-light.png" alt="Una repetición comparada lado a lado con la ejecución original" />
<br /><sub>Una ejecución repetida con otro modelo, con las herramientas respondidas desde el registro.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/run-notes-reasoning-dark.png" alt="Una ejecución con las notas que comparten sus agentes y el razonamiento de cada paso" />
<br /><sub>Notas compartidas y lo que pensó el modelo en cada paso.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/run-tree-light.png" alt="Una ejecución y los agentes a los que consultó" />
<br /><sub>El árbol de trabajo: a quién se consultó, cuánto costó y cómo terminó.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/runs-delete-dark.png" alt="Borrando tres ejecuciones, con lo que se va para siempre y lo que se conserva" />
<br /><sub>Borrar indica qué se va para siempre y qué se queda.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/inbox-dark.png" alt="La Bandeja de entrada" />
<br /><sub>Todo lo que espera una decisión, lo más antiguo primero, en un solo lugar.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/new-run-attachments-dark.png" alt="Nueva ejecución con archivos adjuntos y su costo previsto" />
<br /><sub>Archivos adjuntos con <code>@</code> o soltándolos, y el costo previsto.</sub>
</td>
</tr>
</table>

### Agentes y equipos

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/agents-new-light.png" alt="Creando un agente desde cero, desde una descripción o desde una plantilla" />
<br /><sub>Un agente nuevo desde cero, desde una descripción o ya preparado.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/agent-access-light.png" alt="Con cuánta libertad trabaja un agente y un resumen de lo que puede hacer" />
<br /><sub>Lo que un agente puede hacer se elige, no se escribe.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/agent-chat-light.png" alt="El chat de un agente" />
<br /><sub>Habla con un agente: llamadas y aprobaciones quedan en la conversación.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/agent-versions-light.png" alt="Versiones de un agente" />
<br /><sub>Cada cambio es una versión que puedes comparar y revertir.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/agent-evals-light.png" alt="Las evaluaciones de un agente, con el juicio en lote" />
<br /><sub>Casos de evaluación, juzgados en lote a mitad de precio.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/agent-skill-packages-light.png" alt="Los paquetes que necesita una habilidad, esperando aprobación" />
<br /><sub>Paquetes de una habilidad, fijados por hash y aprobados antes de ejecutar.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/team-page-dark.png" alt="Un equipo: su líder, los miembros que consulta y sus versiones" />
<br /><sub>Quién dirige, a quién se consulta y todas las versiones.</sub>
</td>
<td width="50%"></td>
</tr>
</table>

### Flujos, proyectos y colaboradores

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/workflow-editor-light.png" alt="El editor de flujos" />
<br /><sub>Disparadores, un agente, una condición, una aprobación y acciones en un lienzo.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/workflow-run-dark.png" alt="Una ejecución de flujo esperando aprobación" />
<br /><sub>La ejecución se detiene: la tarjeta muestra exactamente lo que se aprueba.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/workflow-budget-dark.png" alt="Un flujo que empieza al terminar una tarea, ejecuta otro y crea una tarea, con un presupuesto semanal" />
<br /><sub>Empieza al entregar una tarea, dentro del presupuesto semanal.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/workflow-new-ticket-dark.png" alt="Un flujo que empieza con un ticket nuevo y abre un pull request" />
<br /><sub>Empieza con un issue nuevo y abre un pull request.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/projects-board-es-light.png" alt="Un tablero de proyecto" />
<br /><sub>Tareas tuyas y de tus agentes, con lo que te necesita.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/projects-lanes-light.png" alt="Un tablero de proyecto con columnas propias" />
<br /><sub>Columnas propias, cada una cuenta como uno de cuatro estados.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/projects-timeline-dark.png" alt="La línea de tiempo de un proyecto" />
<br /><sub>Barras por avance, el día de hoy y flechas entre tareas.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/workforce-chart-es-light.png" alt="El organigrama" />
<br /><sub>Tú arriba, quién responde ante ti debajo y las cifras de cada uno.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/workforce-departments-light.png" alt="Colaboradores agrupados por departamento, uno de ellos un equipo" />
<br /><sub>Agentes y equipos como colaboradores, movidos entre departamentos.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/worker-page-dark.png" alt="Un colaborador" />
<br /><sub>Autonomía, límites, horario, tareas y lo hecho esta semana.</sub>
</td>
</tr>
</table>

### Memoria y documentos

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/memory-graph-es-light.png" alt="El grafo de memoria: quién recuerda qué, los temas, las conversaciones donde se aprendió y lo que espera a una persona" />
<br /><sub>Qué aprendió cada agente, dónde y qué aún te espera.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/documents-light.png" alt="Documentos: carpetas vigiladas, con PDF escaneados leídos en este equipo" />
<br /><sub>Carpetas al día, archivos leídos de escaneos y uno ilegible.</sub>
</td>
</tr>
</table>

### Integraciones y ajustes

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/integrations-connected-light.png" alt="Integraciones" />
<br /><sub>Servidores y servicios en vivo. Las herramientas esperan tu revisión.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/server-sandbox-light.png" alt="El sandbox de un servidor MCP local" />
<br /><sub>Un servidor local arranca en sandbox: carpetas, red y lo que se aplica.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/settings-mcp-serve-dark.png" alt="El comando que permite a otros clientes MCP usar Ranzip" />
<br /><sub>Iniciar ejecuciones y responder aprobaciones están desactivados hasta que elijas.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/settings-general-dark.png" alt="Ajustes: conversaciones largas, cuánto se conservan las ejecuciones y telemetría" />
<br /><sub>Resúmenes, retención con vista previa y telemetría apagada hasta dar una dirección.</sub>
</td>
</tr>
</table>

## Qué hace

| Área | Qué hace | Guía |
|---|---|---|
| Motor de ejecución y ciclo de vida | Crear, iniciar, pausar, reanudar, cancelar, recuperar. Once estados, transiciones validadas | [Runtime](docs/runtime.md) |
| El bucle | Contexto, llamada al modelo, herramientas, validación, límites, reintentos, tiempos de espera | [Runtime](docs/runtime.md) |
| Constructor de contexto | Fuentes ordenadas y con presupuesto; la memoria entra por aquí | [ADR-0007](docs/adr/0007-context-builder.md) |
| Herramientas | Contrato con forma MCP, validación por schema, tiempos de espera, tope de salida, ocho herramientas de demostración | [Herramientas](docs/tools.md) |
| Permisos y política | Permisos, reglas, aprobaciones, contención de prompt injection, inquilinos | [Permisos](docs/permissions.md) |
| Eventos y observabilidad | Eventos versionados, persistidos y reproducibles; spans, ocultación de secretos, resumen de ejecución | [Eventos](docs/events.md), [Permisos](docs/permissions.md#credentials) |
| Persistencia | SQLite, commits atómicos, checkpoints, leases, idempotencia, recuperación | [Persistencia](docs/persistence.md) |
| Línea de comandos y escritorio | `ranzip run`, `approve`, `events`, `recover`…; ejecuciones, vista en vivo, tarjeta de aprobación, proveedores y claves | [Línea de comandos](docs/cli.md), [App de escritorio](docs/desktop.md) |
| Proveedores | Anthropic, OpenAI, Gemini, Ollama, LM Studio, vLLM, Azure, Amazon Bedrock, Vertex AI, Claude Code y unos trescientos más por su nombre; rutas y alternativas | [Proveedores](docs/providers.md), [Conexiones](docs/connections.md) |
| Memoria y documentos | Conversación, hechos aprobados, trabajo pasado, recuerdo congelado; carpetas de texto, código, HTML y PDF con citas | [Memoria](docs/memory.md), [Documentos](docs/knowledge.md) |
| MCP e integraciones | Las dos eras del protocolo, stdio y HTTP, OAuth, herramientas fijadas, Ranzip como servidor; HTTP, webhooks, GitHub, GitLab, Jira, Slack, Discord, SQLite, Postgres | [MCP](docs/mcp.md), [Integraciones](docs/integrations.md) |
| Sandbox de código | JavaScript (QuickJS) y Python en WebAssembly: sin red, límites estrictos | [Sandbox de código](docs/sandbox.md) |
| Agentes y equipos | Agentes versionados, habilidades, evaluaciones, delegación con presupuestos y permisos que solo se reducen, aprobaciones que suben | [Agentes](docs/agents.md), [Orquestación](docs/orchestration.md), [Equipos](docs/teams.md) |
| Flujos, proyectos y colaboradores | Disparadores y grafos con aprobaciones; tableros, listas y líneas de tiempo; colaboradores en departamentos con autonomía y presupuestos | [Flujos](docs/workflows.md), [Proyectos](docs/projects.md), [Organización de colaboradores](docs/workforce.md) |
| Trabajo | Agentes en rondas sobre una copia de tu repositorio, en un sobre aprobado una vez; requisitos, pantallas, plan y prueba | [Trabajo](docs/work.md), [Requisitos y pantallas](docs/requirements-and-screens.md), [Arquitectos y el plan](docs/planning.md), [Calidad verificada](docs/verification.md) |
| Asistente | Propone planes de pasos tipados; tú apruebas, un ejecutor determinista aplica, los pasos sensibles preguntan otra vez | [El asistente](docs/assistant.md) |

## Instalación

Los instaladores, los archivos de línea de comandos y `SHA256SUMS` están en la [versión más reciente](https://github.com/LuisPeixoto/ranzip/releases/latest).

| Sistema | App | Línea de comandos |
|---|---|---|
| **macOS** | `.dmg` para Apple silicon e Intel | `tar.gz`, arm64 y x86_64 |
| **Windows** | `.msi` o `.exe` | `.zip`, x86_64 |
| **Linux** | `.AppImage`, `.deb` o `.rpm` | `tar.gz`, x86_64 (estático) y arm64 |

Los paquetes **aún no están firmados**, así que el sistema avisa la primera vez. [Qué hacer con el aviso](docs/distribution.md).

O compila desde el código fuente, con Rust 1.97 o más reciente y, para la app de escritorio, Node.js 22 o más reciente:

```bash
git clone https://github.com/LuisPeixoto/ranzip.git && cd ranzip
cargo build --release -p ranzip-cli        # target/release/ranzip
cd apps/desktop && npm install && npm run tauri build
```

## Inicio rápido

Pruébalo en una carpeta de datos desechable:

```bash
export RANZIP_HOME=$(mktemp -d)/ranzip                 # a throwaway data folder

ranzip run "What is 17*23 and save it as result" \
  --allow math.evaluate --allow notes.put --approve never
# runs math.evaluate, then stops: notes.put changes something and asks first (exit code 3)

ranzip list
ranzip approve <execution-id>                          # from another process; continues from the checkpoint
ranzip events  <execution-id>                          # the complete, ordered record
```

Con un modelo real (la conversación va a ese proveedor, o se queda aquí con Ollama):

```bash
ranzip provider set-key anthropic                      # hidden prompt; kept in the system keychain
ranzip run "What is 17*23?" --allow math.evaluate      # uses Anthropic when it has a key, else the demo model
ranzip run "What time is it?" --allow clock.now --model ollama/qwen3:1.7b --local-only
```

Más en [primeros pasos](docs/getting-started.md). Para usar el runtime desde Rust:

```bash
cargo run -p ranzip-runtime --example embed
```

## Documentación

Las guías están escritas en inglés.

| | |
|---|---|
| **Empezar** | [Primeros pasos](docs/getting-started.md) · [App de escritorio](docs/desktop.md) · [Línea de comandos](docs/cli.md) · [Solución de problemas](docs/troubleshooting.md) |
| **Runtime y seguridad** | [Runtime](docs/runtime.md) · [Permisos](docs/permissions.md) · [Herramientas](docs/tools.md) · [Eventos](docs/events.md) · [Persistencia](docs/persistence.md) · [Sandbox de código](docs/sandbox.md) |
| **Modelos y memoria** | [Proveedores](docs/providers.md) · [Conexiones](docs/connections.md) · [Asignación de modelos](docs/allocation.md) · [Memoria](docs/memory.md) · [Documentos](docs/knowledge.md) |
| **Agentes** | [Agentes](docs/agents.md) · [Habilidades](docs/skills.md) · [Evaluaciones](docs/evals.md) · [Orquestación](docs/orchestration.md) · [Equipos](docs/teams.md) · [Organización de colaboradores](docs/workforce.md) · [El asistente](docs/assistant.md) · [Qué sabe hacer el asistente](docs/assistant-capabilities.md) |
| **Trabajo y entrega** | [Trabajo](docs/work.md) · [Requisitos y pantallas](docs/requirements-and-screens.md) · [Arquitectos y el plan](docs/planning.md) · [Calidad verificada](docs/verification.md) |
| **Automatización y conexiones** | [Flujos](docs/workflows.md) · [Proyectos](docs/projects.md) · [MCP](docs/mcp.md) · [Integraciones](docs/integrations.md) |
| **Proyecto** | [Arquitectura](docs/architecture.md) · [Sistema de diseño](docs/design-system.md) · [Pruebas](docs/testing.md) · [Guías de ingeniería](docs/engineering-guidelines.md) · [Distribución](docs/distribution.md) · [Sitio web](docs/website.md) · [Traducción](docs/translating.md) · [Hoja de ruta](docs/roadmap.md) |

Las decisiones quedan en los [ADRs](docs/adr), y hay una [comparación de tecnologías](docs/research/runtime-landscape.md).

## Estructura del proyecto

```
crates/
  # núcleo y runtime
  ranzip-core           modelo de ejecución, ciclo de vida y contratos
  ranzip-runtime        motor, bucle, herramientas, política, contexto, eventos
  ranzip-store          persistencia SQLite de ejecuciones, eventos, checkpoints
  ranzip-sandbox        JavaScript y Python en WebAssembly
  ranzip-net            guarda de red y descargas fijadas
  # modelos y memoria
  ranzip-providers      adaptadores detrás del contrato ModelGateway
  ranzip-connect        cuentas, inicio de sesión, catálogo de servicios
  ranzip-oauth          PKCE, respuesta por loopback, llamadas de token
  ranzip-memory         conversación, hechos, conocimiento, registros
  ranzip-sim            modelos simulados para pruebas y demos
  # agentes y trabajo
  ranzip-agents         agentes versionados, habilidades, evaluaciones
  ranzip-assistant      planes propuestos y aplicados
  ranzip-work           rondas sobre una copia, dentro de un sobre
  ranzip-browser        el navegador donde se usa el sistema construido
  ranzip-workflows      disparadores, grafos de pasos, personas que deciden
  ranzip-projects       tareas que inician ejecuciones, un gestor que planifica
  ranzip-workforce      colaboradores, autonomía y presupuestos
  # el mundo exterior
  ranzip-mcp            cliente del Model Context Protocol
  ranzip-integrations   integraciones nativas tras permisos
  ranzip-hub            ensambla las conexiones para CLI y app
  ranzip-tools          herramientas de demostración integradas
  # interfaces y mediciones
  ranzip-cli            la línea de comandos ranzip
  ranzip-bench          cronometra lo que la gente espera
apps/desktop            shell Tauri 2 e interfaz Svelte 5
docs/                   guías, arquitectura, registros de decisión
site/                   el sitio ranzip.com
```

## Cómo contribuir

Los informes de errores, la documentación, las pruebas y el código son bienvenidos. Lee [CONTRIBUTING.md](CONTRIBUTING.md), las [guías de ingeniería](docs/engineering-guidelines.md) y el [código de conducta](CODE_OF_CONDUCT.md).

Para saber cómo se hacen las traducciones, mira [docs/translating.md](docs/translating.md). Las correcciones de hablantes de español son bienvenidas, por pull request o en [Discussions](https://github.com/LuisPeixoto/ranzip/discussions).

## Seguridad

Informa las vulnerabilidades en privado, como describe [SECURITY.md](SECURITY.md).

## Licencia

[MIT](LICENSE)

<p align="center">
<a href="https://ranzip.com/es/"><img src="docs/readme/footer-es.svg" width="100%" alt="Descárgalo y pruébalo en una carpeta desechable. ranzip.com" /></a>
</p>
