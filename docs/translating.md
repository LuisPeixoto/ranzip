# Translating Ranzip

The interface is written in English and shown in Português (Brasil), Español and 简体中文 ([ADR-0089](adr/0089-languages.md)).
A native speaker's corrections are very welcome: open a pull request, or say it in
[Discussions](https://github.com/LuisPeixoto/ranzip/discussions).

## The files

| File | What it holds |
|---|---|
| `apps/desktop/src/lib/i18n/messages.en.ts` | The interface's messages. English is the source |
| `apps/desktop/src/lib/i18n/backend.en.ts` | What the backend says, generated from the Rust sources ([ADR-0088](adr/0088-translating-what-the-backend-says.md)) |
| `messages.<code>.ts`, `backend.<code>.ts` | The same, in a language |
| `tools/translations/<code>.glossary.json` | Words kept as they are, words that must be translated, and sentences that really are the English |
| `tools/translations/<code>.stamps.json` | The English each translation was made from, so a changed sentence is flagged as stale |

Check with `node --experimental-strip-types tools/check-translations.mjs` (CI runs it). After correcting or adding
translations for changed English, record it with `--stamp <code>`.

## Rules for a translation

- Translate what the sentence means on its screen, not word by word. The key says where it is (`approvalCard.*`, `workforce.*`,
  `said.*` for the backend).
- Keep every `{placeholder}`; move it wherever the language wants it. Copy `` `commands` `` and `{{templates}}` byte for byte.
- A message with plural forms needs the forms of the language: `one` and `other` in Portuguese and Spanish, `other` in Chinese.
- Keep spaces at the ends as in English (a few messages are put side by side).
- Button and tab labels are short in English; keep them short.
- A command line, a file name, an environment variable or a tool id is never translated.
- Agent, team and workflow names from templates have at most 80 characters, descriptions 280.

## Words

The same word for the same thing, everywhere:

| English | Português (Brasil) | Español | 简体中文 |
|---|---|---|---|
| run | execução | ejecución | 运行 |
| agent | agente | agente | 智能体 |
| team | equipe | equipo | 团队 |
| workflow | fluxo | flujo | 工作流 |
| workforce (screen) | Organização | Organización | 组织 |
| organisation (sidebar group) | Estrutura | Estructura | 架构 |
| worker | colaborador | colaborador | 员工 |
| rank (of a worker) | cargo | rango | 职级 |
| model class (economy, standard, advanced) | classe | clase | 等级 |
| allocation (of models) | alocação | asignación | 分配 |
| provider | provedor | proveedor | 提供商 |
| skill | habilidade | habilidad | 技能 |
| approval | aprovação | aprobación | 审批 |
| approve / refuse | aprovar / recusar | aprobar / rechazar | 批准 / 拒绝 |
| inbox | Caixa de entrada | Bandeja de entrada | 收件箱 |
| budget | orçamento | presupuesto | 预算 |
| task / project | tarefa / projeto | tarea / proyecto | 任务 / 项目 |
| memory | memória | memoria | 记忆 |
| settings | Configurações | Ajustes | 设置 |
| token, webhook, MCP, commit | as in English | as in English | token, webhook, MCP, commit |
| prompt, sandbox, branch | prompt, sandbox, branch | prompt, sandbox, branch | 提示词, 沙箱, 分支 |

**Voice:** Portuguese addresses the person as *você*; Spanish as *tú*, in a neutral Latin American Spanish; Chinese as 你.
Sentences stay plain and direct, as in English.
