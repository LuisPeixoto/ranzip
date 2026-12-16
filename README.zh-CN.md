<!-- ranzip-readme-version: 0.26.0 -->
<p align="center"><img src="docs/images/icon.png" width="96" alt="Ranzip logo" /></p>

<h1 align="center">Ranzip</h1>

<p align="center">English · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.es.md">Español</a> · <a href="README.zh-CN.md">简体中文</a></p>

<p align="center"><a href="https://ranzip.com/zh-cn/"><strong>ranzip.com</strong></a></p>

<p align="center"><strong>AI 的控制框架。</strong> 无论由哪个模型来思考，都让任务在明确的权限、人工审批、限额、<br/>
检查点和完整记录之下运行。</p>

<p align="center">
  <a href="https://github.com/LuisPeixoto/ranzip/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/LuisPeixoto/ranzip/actions/workflows/ci.yml/badge.svg" /></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue.svg" /></a>
  <img alt="Rust and Tauri" src="https://img.shields.io/badge/Rust%20%2B%20Tauri-macOS%20%C2%B7%20Windows%20%C2%B7%20Linux-5b4bdb" />
</p>

![Ranzip 在工具改动任何内容之前等待你的批准](docs/screenshots/run-approval-zh-CN-light.png)

> **状态：早期开发阶段。** 第 1 到 26 阶段已完成：**运行时**、**提供商**、**记忆**、**工具与集成**、**智能体**、
> **编排**、**工作流**、**项目**和**员工团队**；第 10 到 14 阶段对照
> [工程准则](docs/engineering-guidelines.md)进行了审计，并补完了之前推迟的部分；第 15 阶段扩展了
> [接入模型的方式](docs/connections.md)；第 16 阶段让智能体、它们的记忆和保存的内容都由你掌控；第 17 阶段审查了每一个界面，并加入了
> **Português (Brasil)、Español 和 简体中文**；第 18 阶段加入了[助手](docs/assistant.md)，一个通过你批准的计划来完成配置的对话；第 19 阶段加入了[工作](docs/work.md)：智能体分多轮完成一项任务，限度由你一次批准。第 20 阶段为产品换上了新名称、新标志和新配色，界面也能用满整个窗口。第 21 阶段为员工设置了职级，并为委派工作按等级分配模型：每个任务使用够用的最低等级模型，并显示每个模型的成本和表现（[模型分配](docs/allocation.md)）。第 22 阶段用真实的模型构建了真实的软件，并修复了由此暴露的问题；第 23 阶段让一项工作只需一次批准即可不间断地运行。第 24 阶段在新系统的任何代码之前先写[需求和界面](docs/requirements-and-screens.md)，第 25 阶段让交付时[证明](docs/verification.md)所构建的系统确实可用，第 26 阶段在界面与代码之间加入一支架构师团队和一份[计划](docs/planning.md)。接下来是指挥中心（Command Center）和应用市场（Marketplace），详见[路线图](docs/roadmap.md)。
> **云端提供商会收到一次运行的对话内容**；使用 `--local-only` 可以让一切都留在你的电脑上。

模型可以很强大，但真正的力量在于**集成、编排和控制**。Ranzip 就是支撑这一切的基础设施：它决定模型能看到什么、能做什么、
什么时候必须有人点头，并且记录下所有过程。它不绑定任何一个模型或提供商，核心也不知道背后是哪一个。

## 亮点

- **默认什么都不允许。** 每次运行都有明确的授权。模型从未获得的工具，即使模型提出请求也会被拒绝；通过工具结果注入的提示词，也无法解锁任何东西。
- **无法伪造的人工把关。** 会改动内容的调用会让运行暂停，直到有人作出答复。
  答复与具体的工具和参数（通过哈希）绑定，只能使用一次，关闭程序后依然有效。
- **崩溃后也能继续。** 每一步之后，状态都会保存到 SQLite。中断的运行会从检查点继续；已完成的工具绝不会执行第二次，无法安全重复的工具会先问你。
- **每个智能体多常问你，由你决定。** 四个[级别](docs/agents.md#what-it-may-do-without-asking)，从*只给建议*到
  *完全信任*，可以按工具设置例外，审批时还可以选择*批准且不再询问*。它的 MCP 服务器、工具、网站和
  文件夹都在[同一个界面中选择](docs/agents.md#choosing-what-it-may-do-in-the-app)，并用一句话说明这些加起来意味着什么。
- **想删就删。** 运行、对话、智能体、工作流、评估、记忆和提供商都可以删除；
  [内容会从数据库文件中清除](docs/persistence.md#deleting-runs)，只保留日期和费用，因此预算不会被重置。
- **一切都有记录。** 有序、可回放的事件；模型、工具、耗时和用量的摘要；遵循
  OpenTelemetry GenAI 命名的追踪 span（可以发送到你自己的收集器，默认关闭）；事件和日志中的密钥都会被脱敏。
- **与模型无关。** 循环只与一个小巧的 `ModelGateway` 契约对话。[Anthropic、OpenAI、Gemini、兼容服务器和
  Ollama](docs/providers.md) 都接在它后面；密钥保存在系统钥匙串中；提供商出错时，路由会自动回退。
- **你掌控的记忆。** 经人批准的事实和偏好（运行期间模型只能提出建议）、你允许其[学习](docs/memory.md#memory-that-learns)的智能体从你自己的话中提取的内容、
  一段对话中之前的运行、运行时会引用的文档文件夹（文件变化时自动更新，扫描版 PDF 在你的电脑上读取），以及
  过往工作的记录，可以按关键词搜索，如果你选择了模型，也可以按语义搜索。[图谱](docs/memory.md#the-memory-graph)展示这一切如何关联、又是如何一步步增长的。
  可以用 `@`、“附加”按钮或拖放，把文件交给一次运行。
  运行得到了什么，都会被记录并显示出来。详见[记忆](docs/memory.md)和[知识](docs/knowledge.md)。
- **按你的规则连接外部世界。** [MCP 客户端](docs/mcp.md)（stdio 和 HTTP，支持 OAuth），其工具会被固定并由你审核；本地服务器运行在[沙箱](docs/mcp.md#the-sandbox-of-a-local-server)中，它们提出的任何请求都会交给你；
  [原生集成](docs/integrations.md)（HTTP、GitHub、GitLab、Jira、Slack、Discord、SQLite、Postgres）按资源逐项授权，
  支持登录和 pull request；[git 工具](docs/tools.md#git)不会让仓库执行任何东西；用于运行代码的
  [WebAssembly 沙箱](docs/sandbox.md)；还有 `ranzip mcp serve`，可以把你的记忆分享给其他工具，或者从那些工具中发起运行并
  审批。
- **可以放心让它不断演进的智能体。** 可复用的[智能体](docs/agents.md)，包含指令、[技能](docs/skills.md)（需要时可附带固定版本、沙箱隔离的[软件包](docs/skills.md#packages)）、工具、自己的记忆，以及
  允许使用的模型列表。每次修改都是一个版本，每次运行都会记录用的是哪个版本，[评估](docs/evals.md)会告诉你某次修改是否让
  智能体变差了。可以从零开始、从一段描述开始，或者从二十五个现成的智能体开始；在应用里和它们聊天，也可以通过 MCP 调用它们。
- **智能体协同工作。** 一个智能体可以通过 `agents.delegate` 这一个工具，同时请求多个智能体，并且嵌套多层。
  [团队](docs/teams.md)规定谁来带头、谁可以被请求。上级等待时不占用工作线程，它能花费的额度和能做的事只会沿着任务树
  **逐级收窄**，任何一层发出的审批都会送到最上层的你面前，应用还会把整棵[任务树](docs/orchestration.md)画出来。
- **看清原因，再试一次。** 模型的[推理过程](docs/providers.md#reasoning)会随着生成实时显示；已完成的运行可以[在另一个模型上回放](docs/runtime.md#replaying-a-run)，且不会重复执行任何操作；[测试集](docs/evals.md#suites-and-regressions)能发现变差的回答。
- **自动运行、需要时停下来等你。** [工作流](docs/workflows.md)把触发器（定时、webhook、事件）、智能体、条件和审批连成一张你亲手绘制的图。它们
  有版本管理，测试运行会在每个动作之前询问；不经询问就发送内容的步骤会在发布时让你确认；审批与你当时看到的内容严格绑定；每天、每周或每月的预算会阻止它们继续花钱。
- **由智能体认领的任务。** [项目](docs/projects.md)用看板、列表和时间线来存放你和智能体的任务。把智能体的任务移到*进行中*就会启动它的运行，完成的
  运行会带着答案进入*待审核*；看板可以添加你自己的泳道，任务可以重复，项目经理通过那些在改动前会先询问的工具来做计划。
- **你拴着缰绳的员工团队。** [员工](docs/workforce.md)就是你的智能体，有职位、部门，以及要向谁汇报。五个自主级别、每周预算和每个任务的时限，决定
  员工无需询问就能做什么；总是需要询问的工具仍然会询问。虚拟经理会制定本周计划并撰写周五报告，按计划运行，在你开启之前默认关闭。
- **说出想要的，批准要做的。** [助手](docs/assistant.md)会读取你的智能体、团队、工作流、项目和运行；需要改动时，它会写出一份你先阅读的**计划**：要创建什么、复用什么、做不到什么，以及哪些步骤仍会再问你。它没有任何能写入的工具；只有你能批准计划，删除、扩大访问、连接、花费和无人值守的触发器各自还会再问一次。可在应用中（任何界面按 ⌘J）、用 `ranzip assistant` 或通过 MCP 使用。
- **交出一个目标，检查带回的成果。**[工作](docs/work.md)由智能体分多轮完成，在你仓库的副本上进行，范围由你一次批准：费用、时间、智能体、谁可以使用什么，以及哪些内容可以等待发送。**中途不会打断你。**任何命令都在副本和操作系统沙箱中运行，没有网络；上级智能体批准下级所需的权限，每次拒绝都会说明可以改做什么；将要离开你电脑的操作（推送、拉取请求、消息）会先放入**发件箱**等待。结束时你会看到改动和待发送的内容，一次确认即可在应用中交付分支并发送你选定的内容。系统无法限制命令的地方（目前是 Windows）仍会询问。可以关闭应用稍后继续；在应用中、用 `ranzip work` 或通过 MCP 使用。
- **新系统从需求和界面开始。**助手用简单的话来访谈你；团队写出[编号的需求和 HTML 界面](docs/requirements-and-screens.md)，你可以在一个隔离、不运行任何内容的预览中点击浏览。你通过对话修改一切，在你对审阅过的内容按下**开始构建**之前，什么都不会构建。
- **架构师先规划，再写代码。**先敲定 API 和数据模型，把构建拆分为[带负责人和依赖的小任务](docs/planning.md)，开始前即可查看，并显示在项目看板上；之后的修改只重新规划受影响的部分。
- **经过证明，而不只是测试通过。** 新系统在沙箱中运行，并在一个访问不到其他任何地方的浏览器里实际使用：每条验收标准都需要证明，你批准的
  每个界面都会与实际构建的界面对比，页面损坏会阻止交付，代码由一个没有参与编写的智能体评审（[经过验证的质量](docs/verification.md)）。
- **说你的语言。** 应用会跟随系统语言，支持英语、[Português (Brasil)、Español 和 简体中文](docs/translating.md)，日期、数字和金额都按你的语言习惯书写。欢迎母语者来纠正翻译。
- **一套代码，三大系统。** Rust 核心，Tauri 外壳，在 macOS、Windows 和 Linux 上测试。
- **处处有界。** 迭代次数、工具调用、token、费用、时间、输出大小：每一项限制都是明确的，超出时会给出清楚的原因。

## 截图

| | |
|---|---|
| ![已完成工作的证明：每个批准的界面与构建结果并排显示，以及由未参与编写者给出的评审](docs/screenshots/work-proofs-light.png) | |
| ![审阅中的计划：谁做什么、各自能访问什么、按顺序排列的任务、API 和数据](docs/screenshots/work-plan-light.png) | ![构建过程中提出的改动：只有新任务等待你批准](docs/screenshots/work-replan-light.png) |
| ![一次运行正在等待审批](docs/screenshots/run-approval-zh-CN-light.png) | ![一个项目看板](docs/screenshots/projects-board-zh-CN-light.png) |
| 一次运行正在等待你的审批，才会让工具改动任何内容。 | 项目看板：你和智能体的任务，一目了然。 |
| ![员工团队的组织架构图](docs/screenshots/workforce-chart-zh-CN-light.png) | ![记忆图谱](docs/screenshots/memory-graph-zh-CN-light.png) |
| 员工团队的组织架构图：你在最上面，向你汇报的员工在下面。 | 记忆图谱：谁记住了什么，又是在哪里学到的。 |

## 安装

预构建的安装包会附在每个[发布版本](https://github.com/LuisPeixoto/ranzip/releases)中。最初的几个版本
尚未签名（见[分发](docs/distribution.md)）。如果要从源码构建，你需要 Rust 1.97 或更新版本；构建
桌面应用还需要 Node.js 22 或更新版本：

```bash
git clone https://github.com/LuisPeixoto/ranzip.git && cd ranzip
cargo build --release -p ranzip-cli        # target/release/ranzip
cd apps/desktop && npm install && npm run tauri build
```

## 快速开始

先用一个临时的数据文件夹试用，不会动你自己的数据：

```bash
export RANZIP_HOME=$(mktemp -d)/ranzip                 # a throwaway data folder

ranzip run "What is 17*23 and save it as result" \
  --allow math.evaluate --allow notes.put --approve never
# runs math.evaluate, then stops: notes.put changes something and asks first (exit code 3)

ranzip list
ranzip approve <execution-id>                          # from another process; continues from the checkpoint
ranzip events  <execution-id>                          # the complete, ordered record
```

使用真实的模型时（对话会发送给该提供商；如果用 Ollama，则留在本机）：

```bash
ranzip provider set-key anthropic                      # hidden prompt; kept in the system keychain
ranzip run "What is 17*23?" --allow math.evaluate      # uses Anthropic when it has a key, else the demo model
ranzip run "What time is it?" --allow clock.now --model ollama/qwen3:1.7b --local-only
```

更多内容见[入门指南](docs/getting-started.md)。如果要在 Rust 中使用这个运行时：

```bash
cargo run -p ranzip-runtime --example embed
```

## 文档

所有指南都用英文撰写。下面是最常用的十篇：

- [入门指南](docs/getting-started.md)：构建它，运行你的第一个任务
- [运行时](docs/runtime.md)：运行、生命周期、循环、限额和失败处理
- [权限、策略与审批](docs/permissions.md)：AI 可以做什么，人如何决定
- [智能体](docs/agents.md)：可复用、有版本、可测试的智能体
- [工作流](docs/workflows.md)：触发器、步骤、人工环节、版本、宿主和 webhook
- [项目](docs/projects.md)：由智能体认领的任务、看板、时间线和经理
- [员工团队](docs/workforce.md)：员工、部门、自主级别、预算和经理的一周
- [助手](docs/assistant.md)：你批准的计划、哪些仍会再问你，以及[它能做什么](docs/assistant-capabilities.md)
- [工作](docs/work.md)：多轮、范围、副本与分支、始终会询问的事项及其限制
- [需求和界面](docs/requirements-and-screens.md)：新系统的访谈、需求和界面、审阅与开始构建
- [架构师与计划](docs/planning.md)：谁来设计、你批准的计划、看板，以及构建期间如何修改
- [命令行](docs/cli.md)：每个命令、选项和退出码
- [桌面应用](docs/desktop.md)：Tauri 应用
- [故障排查](docs/troubleshooting.md)：症状、原因、解决办法

界面的翻译是怎么做的，见 [docs/translating.md](docs/translating.md)。欢迎母语者来纠正：可以提交 pull request，也可以到 [Discussions](https://github.com/LuisPeixoto/ranzip/discussions) 里告诉我们。

## 参与贡献

欢迎提交缺陷报告、文档、测试和代码。请阅读 [CONTRIBUTING.md](CONTRIBUTING.md)、
[工程准则](docs/engineering-guidelines.md)和
[行为准则](CODE_OF_CONDUCT.md)。安全漏洞请按 [SECURITY.md](SECURITY.md) 中的说明私下报告。

## 许可证

[MIT](LICENSE)
