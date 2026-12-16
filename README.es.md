<!-- ranzip-readme-version: 0.26.0 -->
<p align="center"><img src="docs/images/icon.png" width="96" alt="Ranzip logo" /></p>

<h1 align="center">Ranzip</h1>

<p align="center">English · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.es.md">Español</a> · <a href="README.zh-CN.md">简体中文</a></p>

<p align="center"><a href="https://ranzip.com/es/"><strong>ranzip.com</strong></a></p>

<p align="center"><strong>Un arnés para la IA.</strong> Ejecuta actividades con permisos explícitos, aprobación humana, límites,<br/>
puntos de control y un registro completo, sin importar qué modelo haga el trabajo de pensar.</p>

<p align="center">
  <a href="https://github.com/LuisPeixoto/ranzip/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/LuisPeixoto/ranzip/actions/workflows/ci.yml/badge.svg" /></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue.svg" /></a>
  <img alt="Rust and Tauri" src="https://img.shields.io/badge/Rust%20%2B%20Tauri-macOS%20%C2%B7%20Windows%20%C2%B7%20Linux-5b4bdb" />
</p>

![Ranzip esperando tu aprobación antes de que una herramienta cambie algo](docs/screenshots/run-approval-es-light.png)

> **Estado: desarrollo temprano.** Las fases 1 a 26 están terminadas: el **runtime**, los **proveedores**, la **memoria**, las **herramientas e integraciones**, los **agentes**,
> la **orquestación**, los **flujos**, los **proyectos** y la **organización de colaboradores**; las fases 10 a 14 los auditaron contra las
> [pautas de ingeniería](docs/engineering-guidelines.md) y terminaron lo que había quedado pendiente; la fase 15 amplió las
> [formas de llegar a un modelo](docs/connections.md); la fase 16 puso bajo tu control a los agentes, su memoria y lo que se conserva; la fase 17 auditó cada pantalla y añadió
> **Português (Brasil), Español y 简体中文**; la fase 18 añadió el [asistente](docs/assistant.md), una conversación que lo prepara todo con planes que tú apruebas, y la fase 19 añadió el [trabajo](docs/work.md): agentes que hacen una tarea en rondas, dentro de límites que apruebas una vez. La fase 20 dio al producto su nuevo nombre, marca y colores, y pantallas que usan toda la ventana. La fase 21 dio a los trabajadores un rango, y a los modelos del trabajo delegado una clase: cada tarea recibe la clase más barata que basta, y se muestra cuánto cuesta cada modelo y qué tan bien rinde ([asignación de modelos](docs/allocation.md)). La fase 22 construyó software real con modelos reales y corrigió lo que eso mostró, y la fase 23 deja que un trabajo corra con una sola aprobación, sin interrupciones. La fase 24 pone [requisitos y pantallas](docs/requirements-and-screens.md) antes de cualquier código de un sistema nuevo, la fase 25 hace que la entrega [demuestre](docs/verification.md) que lo construido funciona, y la fase 26 pone un equipo de arquitectos y un [plan](docs/planning.md) entre las pantallas y el código. A continuación vienen el Command Center y el Marketplace (consulta la [hoja de ruta](docs/roadmap.md)).
> **Un proveedor en la nube recibe la conversación de una ejecución**; usa `--local-only` para mantenerlo todo en tu computadora.

Un modelo puede ser muy potente, pero la verdadera fortaleza está en la **integración, la orquestación y el control**. Ranzip es la
infraestructura que hay debajo: decide qué puede ver un modelo, qué puede hacer, cuándo una persona debe decir que sí, y lo
registra todo. No depende de un modelo ni de un proveedor en particular, y el núcleo ni siquiera sabe cuál hay detrás.

## Lo más destacado

- **Nada está permitido por defecto.** Una ejecución tiene permisos explícitos. Una herramienta que nunca se le dio al modelo se rechaza
  aunque el modelo la pida, y un prompt inyectado a través del resultado de una herramienta no puede desbloquear nada.
- **Una persona en el circuito, imposible de falsificar.** Una llamada que cambia algo suspende la ejecución hasta que una persona responde.
  La respuesta queda ligada a la herramienta y los argumentos exactos (mediante un hash), se puede dar una sola vez y sobrevive al cierre del programa.
- **Sobrevive a los fallos.** El estado se guarda en SQLite después de cada paso. Una ejecución detenida continúa desde su punto de control; una
  herramienta que ya terminó nunca se ejecuta dos veces, y una que no se puede repetir con seguridad te pregunta primero.
- **Tú decides cuánto pregunta cada agente.** Cuatro [niveles](docs/agents.md#what-it-may-do-without-asking), desde *solo sugiere* hasta
  *de confianza*, con excepciones por herramienta y la opción *aprobar y no volver a preguntar* en una aprobación. Sus servidores MCP, herramientas, sitios web y
  carpetas se [eligen en una sola pantalla](docs/agents.md#choosing-what-it-may-do-in-the-app), con lo que suman todos juntos resumido en una frase.
- **Borra lo que quieras.** Ejecuciones, conversaciones, agentes, flujos, evaluaciones, recuerdos y proveedores; el
  [contenido desaparece del archivo de la base de datos](docs/persistence.md#deleting-runs) y solo quedan las fechas y el costo, para que un presupuesto no se reinicie.
- **Todo queda registrado.** Eventos ordenados y reproducibles; un resumen del modelo, las herramientas, los tiempos y el uso; spans de traza
  que siguen los nombres de OpenTelemetry GenAI (y pueden ir a tu propio colector, desactivado por defecto); secretos ocultos en los eventos y los registros.
- **Independiente del modelo.** El bucle habla con un pequeño contrato, `ModelGateway`. [Anthropic, OpenAI, Gemini, servidores compatibles y
  Ollama](docs/providers.md) se conectan detrás de él; las claves se quedan en el llavero de tu sistema; las rutas pasan a una alternativa cuando un proveedor falla.
- **Una memoria que tú controlas.** Hechos y preferencias que una persona aprueba (durante una ejecución un modelo solo puede proponerlos), lo que un agente
  al que le permites [aprender](docs/memory.md#memory-that-learns) toma de tus propias palabras, las ejecuciones anteriores de una
  conversación, carpetas de documentos que las ejecuciones citan (se mantienen al día cuando cambian, y los PDF escaneados se leen en tu computadora) y un registro del
  trabajo pasado, que se encuentra por palabra clave y, si eliges un modelo, por significado. Un [grafo](docs/memory.md#the-memory-graph) muestra cómo
  se relaciona todo y cómo fue creciendo. Dale un archivo a una ejecución con `@`, con el botón Adjuntar o soltándolo.
  Lo que se le dio a una ejecución queda registrado y se muestra. Consulta [memoria](docs/memory.md) y [conocimiento](docs/knowledge.md).
- **Se conecta con el exterior, bajo tus reglas.** Un [cliente MCP](docs/mcp.md) (stdio y HTTP, OAuth) cuyas herramientas quedan fijadas y
  revisadas por ti, con los servidores locales dentro de un [sandbox](docs/mcp.md#the-sandbox-of-a-local-server) y todo lo que pidan te lo consultan a ti,
  [integraciones nativas](docs/integrations.md) (HTTP, GitHub, GitLab, Jira, Slack, Discord, SQLite, Postgres) detrás de permisos por
  recurso, con inicio de sesión y pull requests, [herramientas de git](docs/tools.md#git) que impiden que un repositorio ejecute nada, un
  [sandbox de WebAssembly](docs/sandbox.md) para el código, y `ranzip mcp serve` para compartir tu memoria con otras herramientas, o para ejecutar y
  aprobar desde ellas.
- **Agentes en los que puedes confiar para cambiar.** [Agentes](docs/agents.md) reutilizables con instrucciones, [habilidades](docs/skills.md) (con [paquetes](docs/skills.md#packages) fijados y en sandbox cuando los necesitan), herramientas, memoria propia y
  una lista de los modelos que pueden usar. Cada cambio es una versión, cada ejecución registra cuál usó, y las [evaluaciones](docs/evals.md) te dicen si un cambio empeoró
  al agente. Empieza desde cero, desde una descripción o desde veinticinco agentes ya preparados, conversa con ellos en la app o llámalos por MCP.
- **Agentes que trabajan juntos.** Un agente puede consultar a otros agentes, varios a la vez y varios niveles hacia abajo, mediante una sola herramienta, `agents.delegate`.
  Los [equipos](docs/teams.md) dicen quién dirige y a quién se puede consultar. Un agente padre espera sin ocupar un proceso de trabajo, lo que gasta y lo que puede hacer solo
  **se reduce** a medida que baja por el árbol, una aprobación pedida en cualquier punto más abajo llega hasta ti, arriba del todo, y la app dibuja el [árbol](docs/orchestration.md) completo.
- **Ver por qué, y volver a intentarlo.** El [razonamiento](docs/providers.md#reasoning) de un modelo aparece a medida que llega; una ejecución terminada se puede [repetir con otro modelo](docs/runtime.md#replaying-a-run) sin ejecutar nada dos veces; las [suites](docs/evals.md#suites-and-regressions) detectan las respuestas que empeoraron.
- **Trabajo que corre solo y se detiene por ti.** Los [flujos](docs/workflows.md) unen disparadores (un horario, un webhook, un evento), agentes, condiciones y aprobaciones en un grafo que tú dibujas. Tienen
  versiones, una ejecución de prueba pregunta antes de cada acción, un paso que envía sin preguntar se confirma al publicar, una aprobación queda ligada exactamente a lo que se te mostró, y un presupuesto por día, semana o mes les impide gastar más.
- **Tareas que tus agentes toman.** Los [proyectos](docs/projects.md) reúnen tareas para ti y tus agentes en un tablero, una lista y una línea de tiempo. Mover la tarea de un agente a *En curso* inicia su ejecución, una
  ejecución terminada llega a *Revisión* con su respuesta, los tableros aceptan columnas propias, las tareas pueden repetirse, y el gestor de un proyecto planifica con herramientas que preguntan antes de cambiar algo.
- **Una organización de colaboradores con la correa que tú pones.** Los [colaboradores](docs/workforce.md) son tus agentes con un rol, un departamento y alguien ante quien responder. Cinco niveles de autonomía, un presupuesto semanal y un tiempo por tarea deciden
  lo que un colaborador hace sin preguntar; las herramientas que siempre preguntan siguen preguntando. Un gestor virtual planifica la semana y escribe el informe del viernes, con un horario que permanece desactivado hasta que tú lo enciendas.
- **Di lo que quieres; aprueba lo que se hace.** El [asistente](docs/assistant.md) lee tus agentes, equipos, flujos, proyectos y ejecuciones, y cuando algo debe cambiar
  escribe un **plan** que lees antes: qué crea, qué reutiliza, qué no puede hacer y qué te seguirá preguntando. No tiene ninguna herramienta que escriba; solo tú apruebas un plan, y borrar,
  ampliar accesos, conectar, gastar y los disparadores sin supervisión preguntan cada uno otra vez. Desde la app (⌘J en cualquier pantalla), con `ranzip assistant` o por MCP.
- **Entrega un objetivo; revisa lo que vuelve.** El [trabajo](docs/work.md) lo hacen agentes en rondas, sobre una copia de tu repositorio, dentro de un sobre que apruebas una vez: dinero, tiempo,
  agentes, quién puede usar qué y lo que puede esperar para enviarse. **Nada lo interrumpe.** Cualquier comando corre en la copia y en el sandbox del sistema operativo, sin red; los agentes de arriba aprueban lo que necesitan los de abajo, y cada rechazo dice qué hacer en su lugar; lo que saldría de tu computadora (un push, un pull request, un mensaje) espera en una **bandeja de salida**. Al final ves qué cambió y qué espera, y una confirmación entrega la branch y envía lo que elegiste, desde la app. Donde el sistema no puede confinar comandos (Windows, por ahora), siguen preguntando.
  Push, pull requests, mensajes, eliminar y descargar dependencias siempre preguntan. Cierra la app y continúa después; desde la app, con `ranzip work` o por MCP.
- **Un sistema nuevo empieza por sus requisitos y pantallas.** El asistente te entrevista con palabras sencillas; el equipo escribe [requisitos numerados y pantallas HTML](docs/requirements-and-screens.md) que recorres en una vista previa aislada, que no ejecuta nada. Lo cambias todo conversando, y nada se construye hasta que pulsas **Iniciar la construcción** sobre lo que revisaste.
- **Los arquitectos planifican antes del código.** La API y el modelo de datos se cierran y la construcción se divide en [tareas pequeñas con responsable y dependencias](docs/planning.md), visibles antes de empezar y en un tablero de proyecto; un cambio posterior replanifica solo lo que toca.
- **Probado, no solo en verde.** Un sistema nuevo se ejecuta dentro del sandbox y se usa en un navegador que no alcanza nada más: cada
  criterio de aceptación necesita una prueba, cada pantalla que aprobaste se compara con la construida, una página rota impide la entrega y
  el código lo revisa un agente que no escribió nada de él ([calidad verificada](docs/verification.md)).
- **En tu idioma.** La app sigue el idioma de tu sistema y habla inglés, [Português (Brasil), Español y 简体中文](docs/translating.md), con fechas, números y dinero escritos como los escribe tu idioma. Las correcciones de un hablante nativo son bienvenidas.
- **Una sola base de código, tres sistemas.** Núcleo en Rust, shell en Tauri, probado en macOS, Windows y Linux.
- **Acotado.** Iteraciones, llamadas a herramientas, tokens, costo, tiempo, tamaño de la salida: cada límite es explícito y falla con un motivo claro.

## Capturas de pantalla

| | |
|---|---|
| ![Las pruebas de un trabajo terminado: cada pantalla aprobada junto a la construida, y la revisión de quien no escribió el código](docs/screenshots/work-proofs-light.png) | |
| ![El plan en revisión: quién hace qué, qué alcanza cada uno, las tareas en orden, la API y los datos](docs/screenshots/work-plan-light.png) | ![Un cambio pedido durante la construcción: solo la tarea nueva espera tu aprobación](docs/screenshots/work-replan-light.png) |
| ![Una ejecución esperando aprobación](docs/screenshots/run-approval-es-light.png) | ![Un tablero de proyecto](docs/screenshots/projects-board-es-light.png) |
| Una ejecución esperando tu aprobación antes de que una herramienta cambie algo. | Un tablero de proyecto, con tareas para ti y para tus agentes. |
| ![El organigrama de la organización de colaboradores](docs/screenshots/workforce-chart-es-light.png) | ![El grafo de memoria](docs/screenshots/memory-graph-es-light.png) |
| El organigrama: tú arriba, quién responde ante ti debajo y las cifras de cada colaborador. | El grafo de memoria: qué recuerda cada agente y qué espera todavía tu decisión. |

## Instalación

Los instaladores ya compilados se adjuntarán a cada [versión](https://github.com/LuisPeixoto/ranzip/releases). Las primeras versiones
no están firmadas (consulta la [distribución](docs/distribution.md)). Para compilar desde el código fuente necesitas Rust 1.97 o superior y, para la
app de escritorio, Node.js 22 o superior:

```bash
git clone https://github.com/LuisPeixoto/ranzip.git && cd ranzip
cargo build --release -p ranzip-cli        # target/release/ranzip
cd apps/desktop && npm install && npm run tauri build
```

## Inicio rápido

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

Hay más en [primeros pasos](docs/getting-started.md). Para usar el runtime desde Rust:

```bash
cargo run -p ranzip-runtime --example embed
```

## Documentación

Las guías están escritas en inglés. Estas son las diez más útiles para empezar:

- [Primeros pasos](docs/getting-started.md): compila Ranzip y ejecuta tu primera actividad.
- [El runtime](docs/runtime.md): ejecuciones, ciclo de vida, bucle, límites y fallos.
- [Permisos, políticas y aprobaciones](docs/permissions.md): qué puede hacer una IA y cómo decide una persona.
- [Agentes](docs/agents.md): agentes reutilizables que puedes versionar, con niveles de autonomía y herramientas.
- [Flujos](docs/workflows.md): disparadores, pasos, personas, versiones, el host y los webhooks.
- [Proyectos](docs/projects.md): tareas que los agentes toman, el tablero, la línea de tiempo y el gestor.
- [Organización de colaboradores](docs/workforce.md): colaboradores, departamentos, autonomía, presupuestos y la semana del gestor.
- [El asistente](docs/assistant.md): planes que apruebas, lo que aún te pregunta y [lo que puede hacer](docs/assistant-capabilities.md).
- [El trabajo](docs/work.md): rondas, el sobre, la copia y la branch, lo que siempre pregunta y sus límites.
- [Requisitos y pantallas](docs/requirements-and-screens.md): la entrevista, los requisitos y las pantallas de un sistema nuevo, la revisión y el botón Iniciar la construcción.
- [Arquitectos y el plan](docs/planning.md): quién diseña, el plan que apruebas, el tablero y cómo cambiarlo mientras se construye.
- [Línea de comandos](docs/cli.md): cada comando, opción y código de salida.
- [App de escritorio](docs/desktop.md): la app hecha con Tauri.
- [Solución de problemas](docs/troubleshooting.md): síntoma, causa y solución.

Para saber cómo se hacen las traducciones, lee [docs/translating.md](docs/translating.md). Las correcciones de hablantes nativos son bienvenidas, ya sea con un pull request o en las [Discussions](https://github.com/LuisPeixoto/ranzip/discussions).

## Cómo contribuir

Los informes de errores, la documentación, las pruebas y el código son bienvenidos. Lee [CONTRIBUTING.md](CONTRIBUTING.md), las
[pautas de ingeniería](docs/engineering-guidelines.md) y el
[código de conducta](CODE_OF_CONDUCT.md). Informa de las vulnerabilidades en privado, como se describe en [SECURITY.md](SECURITY.md).

## Licencia

[MIT](LICENSE)
