<!-- ranzip-readme-version: 0.27.0 -->
<p align="center">
<a href="https://ranzip.com/zh-cn/"><img src="docs/readme/hero-zh-cn.svg" width="100%" alt="Ranzip. 智能体做真正的工作，遵守你定的规则。" /></a>
</p>

<h1 align="center"><img src="docs/images/icon.png" width="32" height="32" align="top" alt="" /> Ranzip</h1>

<p align="center"><a href="README.md">English</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.es.md">Español</a> · 简体中文</p>

<p align="center">
  <a href="https://github.com/LuisPeixoto/ranzip/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/LuisPeixoto/ranzip?style=flat-square&color=960756&labelColor=210120&label=release" /></a>
  <a href="https://github.com/LuisPeixoto/ranzip/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/LuisPeixoto/ranzip/ci.yml?branch=main&style=flat-square&labelColor=210120&label=CI" /></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-960756?style=flat-square&labelColor=210120" /></a>
  <a href="https://github.com/LuisPeixoto/ranzip/releases/latest"><img alt="macOS, Windows and Linux" src="https://img.shields.io/badge/macOS%20%C2%B7%20Windows%20%C2%B7%20Linux-790355?style=flat-square" /></a>
  <a href="https://ranzip.com/zh-cn/"><img alt="ranzip.com" src="https://img.shields.io/badge/ranzip.com-cd274f?style=flat-square" /></a>
</p>

<p align="center">
  <a href="https://ranzip.com/zh-cn/"><strong>官网</strong></a> ·
  <a href="https://ranzip.com/docs/getting-started/"><strong>文档</strong></a> ·
  <a href="https://github.com/LuisPeixoto/ranzip/releases/latest"><strong>下载</strong></a> ·
  <a href="docs/roadmap.md"><strong>路线图</strong></a>
</p>

Ranzip 是模型底下的运行框架。它决定智能体能看什么、能做什么，在要紧的时候停下来等人，并记下发生的一切。不管是哪个模型在思考。

> [!NOTE]
> **早期开发中。**获取[最新版本](https://github.com/LuisPeixoto/ranzip/releases/latest)，或在[路线图](docs/roadmap.md)中查看已完成和即将进行的内容。
> **云端提供商会收到一次运行的对话内容**；使用 `--local-only` 可以让一切都留在你的电脑上。

<p align="center">
<img src="docs/screenshots/work-plan-light.png" width="100%" alt="审阅中的计划：谁做什么、各自能访问什么、按顺序排列的任务、API 和数据" />
<br /><sub>开始构建之前，你先阅读的计划。</sub>
</p>

## 理念

模型可以很强大，真正的力量在于*集成、编排和控制。*

Ranzip 就是这一切之下的基础设施。它不绑定任何一个模型，它的核心也不知道背后是哪一个。

<table>
<tr>
<td width="33%" valign="top">
<img src="docs/readme/icon-see.svg" width="40" height="40" alt="" />
<p><strong>它能看什么</strong><br />每次运行都有明确的授权：文件夹、网站、工具。没有给过的，它就够不着，即使它开口要；藏在工具结果里的提示词也解锁不了任何东西。</p>
</td>
<td width="33%" valign="top">
<img src="docs/readme/icon-act.svg" width="40" height="40" alt="" />
<p><strong>它能做什么</strong><br />每一次工具调用在运行前都要对照规则检查。费用、时间、步数和大小都有上限，超过上限的运行会停下并说明原因。</p>
</td>
<td width="33%" valign="top">
<img src="docs/readme/icon-approve.svg" width="40" height="40" alt="" />
<p><strong>什么时候由人点头</strong><br />会改动东西的调用要等你。你的答复绑定在那一次调用上，只算一次，关掉程序后依然有效。</p>
</td>
</tr>
</table>

## 工作方式

<p align="center"><img src="docs/readme/journey-zh-cn.svg" width="100%" alt="你来描述，团队来规划，你只需批准一次。" /></p>

新系统不会一上来就写代码。团队先记下你的要求、画出界面、规划工作，你把这一切读完，才会开始构建。

1. **先写下你的要求.** 助手先采访你，然后由分析师写出需求：谁来用、能做什么、有哪些规则，以及编号的验收标准。不靠猜测去构建。
2. **画出界面.** 设计师用朴素的 HTML 和 CSS 画出每一个界面，并关联到需求。你可以在一个不运行脚本、不连接任何外部的预览里逐个点看。
3. **架构师规划构建.** 架构师先确定 API 和数据模型，再把工作拆成小任务，每个任务都有负责人、前置依赖和完成标准。
4. **一次批准，绑定你读过的内容.** 你会看到费用、限制，以及智能体能触及范围的完整清单。点击 Start 批准的恰好就是这些，不多一分。
5. **在副本里构建，什么都不会外流.** 工作在你仓库的一份副本里进行，位于系统沙箱之内。推送、拉取请求或消息都会先放进发件箱，等你发送。

[了解工作如何运行](docs/work.md)

## 控制

默认什么都不允许，一切都有记录。这是应用审批卡片的缩影：一次批准，只对应一次确切的调用。

<p align="center"><img src="docs/readme/approval-zh-cn.svg" width="88%" alt="需要批准: notes.put. 已拒绝 · 这个批准已经用过。会重新询问。" /></p>

- **绑定到那一次调用.** 一次批准通过指纹绑定到工具及其参数。改动一个字母，就会重新询问。
- **只算一次.** 一次答复不能挪给另一次调用，模型也伪造不了。
- **崩溃后依然有效.** 每一步之后都会保存状态。已经完成的工具不会再跑第二遍，无法重复执行的会先问你。
- **留下记录.** 有序的事件，可以重放，事件和日志中的机密已被去除。

[了解权限如何运作](docs/permissions.md)

## 亮点

### <img src="docs/readme/icon-approve.svg" width="24" height="24" align="top" alt="" /> 控制与安全

- **默认什么都不允许。**每次运行都有明确的授权。模型从未获得的工具，即使它提出请求也会被拒绝；通过工具结果注入的提示词无法解锁任何东西。
- **无法伪造的人工把关。**会改动内容的调用会让运行暂停，直到有人答复。答复与确切的工具和参数（通过哈希）绑定，只能使用一次，关闭程序后依然有效。
- **崩溃后也能继续。**每一步之后状态都会保存到 SQLite。中断的运行从检查点继续；已完成的工具绝不执行第二次，无法安全重复的工具会先问你。
- **每个智能体多常问你，由你决定。**四个[级别](docs/agents.md#what-it-may-do-without-asking)，从*只给建议*到*完全信任*，可按工具设置例外，审批时还能选择*批准且不再询问*。它的 MCP 服务器、工具、网站和文件夹都在[同一界面中选择](docs/agents.md#choosing-what-it-may-do-in-the-app)，并用一句话概括。
- **一切都有记录。**有序、可回放的事件；模型、工具、耗时和用量的摘要；遵循 OpenTelemetry GenAI 命名的追踪 span（可发送到你自己的收集器，默认关闭）；事件和日志中的密钥都会脱敏。
- **想删就删。**运行、对话、智能体、工作流、评估、记忆和提供商都能删除；[内容会从数据库文件中清除](docs/persistence.md#deleting-runs)，只保留日期和费用，预算不会被重置。
- **处处有界。**迭代次数、工具调用、token、费用、时间、输出大小：每项限制都明确，超出时给出清楚的原因。

### <img src="docs/readme/icon-agents.svg" width="24" height="24" align="top" alt="" /> 智能体与团队

- **可以放心让它不断演进的智能体。**可复用的[智能体](docs/agents.md)，包含指令、[技能](docs/skills.md)（需要时附带固定版本、沙箱隔离的[软件包](docs/skills.md#packages)）、工具、自己的记忆和可用模型列表。每次修改都是一个版本，每次运行都记录所用版本，[评估](docs/evals.md)会告诉你修改是否让它变差。可从零开始、从一段描述开始，或从二十五个现成智能体开始；在应用里和它们聊天，或通过 MCP 调用。
- **智能体协同工作。**智能体可以通过 `agents.delegate` 这一个工具，同时请求多个智能体并嵌套多层。[团队](docs/teams.md)规定谁带头、谁可以被请求。上级等待时不占用工作线程，花费和权限只会沿任务树**逐级收窄**，任何一层的审批都会送到最上层的你面前，应用还会画出整棵[任务树](docs/orchestration.md)。
- **你拴着缰绳的员工团队。**[员工](docs/workforce.md)就是有职位、部门和汇报对象的智能体。五个自主级别、每周预算和每个任务的时限决定员工无需询问能做什么；总是需要询问的工具仍会询问。虚拟经理制定周计划并撰写周五报告，日程默认关闭，由你开启。
- **看清原因，再试一次。**模型的[推理过程](docs/providers.md#reasoning)实时显示；已完成的运行可[在另一个模型上回放](docs/runtime.md#replaying-a-run)，不会重复执行任何操作；[测试集](docs/evals.md#suites-and-regressions)能发现变差的回答。

### <img src="docs/readme/icon-work.svg" width="24" height="24" align="top" alt="" /> 工作与交付

- **交出一个目标，检查带回的成果。**[工作](docs/work.md)由智能体分多轮完成，在你仓库的副本上进行，范围由你一次批准：费用、时间、智能体、谁可以使用什么、哪些内容可以等待发送。**中途不会打断你。**命令在副本和操作系统沙箱中运行，没有网络；上级智能体批准下级所需权限，每次拒绝都说明可以改做什么；将要离开电脑的操作（推送、拉取请求、消息）放入**发件箱**等待。最后一次确认即可交付分支并发送你选定的内容。系统无法限制命令的地方（目前是 Windows）仍会询问。
- **新系统从需求和界面开始。**助手用简单的话访谈你；团队写出[编号的需求和 HTML 界面](docs/requirements-and-screens.md)，你在隔离的预览中点击浏览。在你对审阅过的内容按下开始之前，什么都不会构建。
- **架构师先规划，再写代码。**先敲定 API 和数据模型，把构建拆成[带负责人和依赖的小任务](docs/planning.md)，开始前即可查看并显示在看板上；之后的修改只重新规划受影响的部分。
- **经过证明，而不只是测试通过。**新系统在沙箱中运行，并在访问不到其他任何地方的浏览器里实际使用：每条验收标准都需要证明，你批准的界面与实际构建逐一对比，页面损坏会阻止交付，代码由未参与编写的智能体评审（[经过验证的质量](docs/verification.md)）。
- **说出想要的，批准要做的。**[助手](docs/assistant.md)读取你的智能体、团队、工作流、项目和运行；需要改动时写出一份你先阅读的**计划**：创建什么、复用什么、做不到什么、哪些仍会再问你。它没有任何能写入的工具；只有你能批准计划，删除、扩大访问、连接、花费和无人值守的触发器还会再问一次。可在应用中（任何界面按 ⌘J）、用 `ranzip assistant` 或通过 MCP 使用。
- **自动运行、需要时停下来等你。**[工作流](docs/workflows.md)把触发器（定时、webhook、事件）、智能体、条件和审批连成你亲手绘制的图。它们有版本管理，测试运行在每个动作前询问，不经询问就发送内容的步骤在发布时确认，审批与你看到的内容严格绑定，每天、每周或每月的预算阻止超支。
- **由智能体认领的任务。**[项目](docs/projects.md)用看板、列表和时间线存放你和智能体的任务。把智能体的任务移到*进行中*即启动运行，完成后带着答案进入*待审核*；看板可添加自定义泳道，任务可重复，项目经理通过改动前先询问的工具做计划。

### <img src="docs/readme/icon-memory.svg" width="24" height="24" align="top" alt="" /> 模型、记忆与连接

- **与模型无关。**循环只与小巧的 `ModelGateway` 契约对话。[Anthropic、OpenAI、Gemini、兼容服务器和 Ollama](docs/providers.md) 接在它后面；密钥保存在系统钥匙串中；提供商出错时路由自动回退。
- **你掌控的记忆。**经人批准的事实和偏好（运行期间模型只能提议）、你允许其[学习](docs/memory.md#memory-that-learns)的智能体从你的话中提取的内容、之前的运行、运行时引用的文档文件夹（自动更新，扫描版 PDF 在本机读取），以及过往工作记录，可按关键词搜索，选定模型后还可按语义搜索。[图谱](docs/memory.md#the-memory-graph)展示它们如何关联。运行得到了什么都会记录并显示。详见[记忆](docs/memory.md)和[知识](docs/knowledge.md)。
- **按你的规则连接外部世界。**[MCP 客户端](docs/mcp.md)（stdio 和 HTTP，支持 OAuth），工具固定并由你审核；本地服务器在[沙箱](docs/mcp.md#the-sandbox-of-a-local-server)中运行；[原生集成](docs/integrations.md)（HTTP、GitHub、GitLab、Jira、Slack、Discord、SQLite、Postgres）按资源授权，支持登录和拉取请求；[git 工具](docs/tools.md#git)不让仓库执行任何东西；代码在 [WebAssembly 沙箱](docs/sandbox.md)中运行；`ranzip mcp serve` 可把记忆分享给其他工具，或从中发起运行并审批。

### <img src="docs/readme/icon-platform.svg" width="24" height="24" align="top" alt="" /> 平台

- **说你的语言。**应用跟随系统语言，支持英语、[Português (Brasil)、Español 和简体中文](docs/translating.md)，日期、数字和金额按你的语言习惯书写。欢迎母语者纠正翻译。
- **一套代码，三大系统。**Rust 核心，Tauri 外壳，在 macOS、Windows 和 Linux 上测试。

## 截图

下面的图片截取于 0.27.0 之前：顶部栏、首页、设置、AI 模型和助手的输入框现在的样子已经不同。

### 助手与工作

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/assistant-plan-dark.png" alt="助手给出的计划：按顺序排列的步骤、仍会再问的步骤、只有你能做的事，以及批准按钮" />
<br /><sub>助手提出方案，你阅读计划。</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/assistant-done-light.png" alt="平台已执行的计划：每一步都已完成，并附有批准内容的指纹" />
<br /><sub>已批准的计划，逐步执行。</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/assistant-panel-light.png" alt="在“运行”界面上用 ⌘J 打开的助手面板" />
<br /><sub>在任何界面按 ⌘J 打开同一段对话。</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/work-proofs-light.png" alt="已完成工作的证明：每个批准的界面与构建结果并排显示，以及由未参与编写的智能体给出的评审" />
<br /><sub>证明：批准的界面与构建结果并排对比。</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/work-replan-light.png" alt="构建过程中提出的改动：只有新任务等待你批准" />
<br /><sub>改动只重新规划受影响的部分。</sub>
</td>
<td width="50%"></td>
</tr>
</table>

### 运行与审批

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/images/ui-new-run.png" alt="新建运行" />
<br /><sub>选择运行可以使用什么。会改动内容的工具会标明先行询问。</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/run-approval-zh-CN-light.png" alt="审批卡片" />
<br /><sub>工具、确切的参数、询问原因，以及这次调用的指纹。</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/approval-git-push-light.png" alt="等待审批的 git push，附远程仓库、分支、提交和差异" />
<br /><sub>推送会带着确切的提交和差异询问你，且从不强制推送。</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/approval-db-light.png" alt="等待审批的数据库改动" />
<br /><sub>改动会做什么，SQL 高亮显示。</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/replay-compare-light.png" alt="回放结果与原始运行并排对比" />
<br /><sub>在另一个模型上回放已完成的运行，工具结果取自记录。</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/run-notes-reasoning-dark.png" alt="一次运行：智能体共享的笔记和每一步的推理" />
<br /><sub>共享笔记，以及模型在每一步的思考。</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/run-tree-light.png" alt="一次运行及其请求的智能体" />
<br /><sub>任务树：请求了谁、各自花费多少、结果如何。</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/runs-delete-dark.png" alt="删除三次运行，列出永久删除和保留的内容" />
<br /><sub>删除时会说明哪些永久清除、哪些保留。</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/inbox-dark.png" alt="收件箱" />
<br /><sub>所有等待决定的事项集中一处，最早的排在前面。</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/new-run-attachments-dark.png" alt="附带文件并显示预计费用的新运行" />
<br /><sub>用 <code>@</code> 或拖放附加文件，并显示预计费用。</sub>
</td>
</tr>
</table>

### 智能体与团队

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/agents-new-light.png" alt="从零开始、从描述或从模板新建智能体" />
<br /><sub>新建智能体：从零、从描述或从现成模板。</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/agent-access-light.png" alt="智能体的自主程度及其能力摘要" />
<br /><sub>智能体能做什么，是选出来的，而不是手写的。</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/agent-chat-light.png" alt="智能体的聊天界面" />
<br /><sub>和智能体对话：工具调用和审批都在对话中。</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/agent-versions-light.png" alt="智能体的版本" />
<br /><sub>每次修改都是一个版本，可对比和回滚。</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/agent-evals-light.png" alt="智能体的评估，批量评审" />
<br /><sub>评估用例，批量评审，价格减半。</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/agent-skill-packages-light.png" alt="技能所需的软件包，等待审批" />
<br /><sub>技能的软件包按哈希固定，运行前先经批准。</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/team-page-dark.png" alt="团队：负责人、可请求的成员和版本" />
<br /><sub>谁带头、谁可被请求，所有版本都保留。</sub>
</td>
<td width="50%"></td>
</tr>
</table>

### 工作流、项目与员工

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/workflow-editor-light.png" alt="工作流编辑器" />
<br /><sub>画布上的触发器、智能体、条件、审批和动作。</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/workflow-run-dark.png" alt="等待审批的工作流运行" />
<br /><sub>运行停下等人：卡片准确显示要批准的内容。</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/workflow-budget-dark.png" alt="任务完成时启动的工作流：运行另一个工作流并创建任务，受每周预算限制" />
<br /><sub>任务交付时启动，受每周预算限制。</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/workflow-new-ticket-dark.png" alt="新工单触发并创建拉取请求的工作流" />
<br /><sub>新 issue 触发，创建拉取请求。</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/projects-board-zh-CN-light.png" alt="项目看板" />
<br /><sub>你和智能体的任务，以及需要你处理的事项。</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/projects-lanes-light.png" alt="带自定义泳道的项目看板" />
<br /><sub>自定义泳道，各归入四种状态之一。</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/projects-timeline-dark.png" alt="项目时间线" />
<br /><sub>按进度显示的条形、今天线和任务间的箭头。</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/workforce-chart-zh-CN-light.png" alt="组织架构图" />
<br /><sub>你在顶端，下方是向你汇报者及其数据。</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/workforce-departments-light.png" alt="按部门分组的员工，其中一个是团队" />
<br /><sub>智能体和团队作为员工，在部门间调动。</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/worker-page-dark.png" alt="员工页面" />
<br /><sub>自主级别、限额、日程、任务和本周成果。</sub>
</td>
</tr>
</table>

### 记忆与文档

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/memory-graph-zh-CN-light.png" alt="记忆图谱：谁记得什么、主题、学到它的对话，以及等待人确认的内容" />
<br /><sub>每个智能体学到了什么、在哪里，以及哪些仍等你确认。</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/documents-light.png" alt="文档：受监视的文件夹，扫描版 PDF 在本机读取" />
<br /><sub>文件夹实时更新，扫描件已识别，另有一份无法读取。</sub>
</td>
</tr>
</table>

### 集成与设置

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/integrations-connected-light.png" alt="集成" />
<br /><sub>服务器和服务实时状态。工具等待你审核。</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/server-sandbox-light.png" alt="本地 MCP 服务器的沙箱" />
<br /><sub>本地服务器在沙箱中启动：文件夹、网络及实际限制。</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/settings-mcp-serve-dark.png" alt="让其他 MCP 客户端使用 Ranzip 的命令" />
<br /><sub>发起运行和回应审批默认关闭，由你决定开启。</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/settings-general-dark.png" alt="设置：长对话、运行保留时长和遥测" />
<br /><sub>摘要、带预览的保留期限，遥测默认关闭，需填地址。</sub>
</td>
</tr>
</table>

## 功能一览

| 领域 | 功能 | 指南 |
|---|---|---|
| 执行引擎与生命周期 | 创建、启动、暂停、恢复、取消、复原。十一种状态，转换经校验 | [运行时](docs/runtime.md) |
| 循环 | 上下文、模型调用、工具调用、校验、限额、重试、超时 | [运行时](docs/runtime.md) |
| 上下文构建器 | 按顺序、带预算的来源；记忆由此接入 | [ADR-0007](docs/adr/0007-context-builder.md) |
| 工具 | MCP 形态的契约、schema 校验、超时、输出上限、八个演示工具 | [工具](docs/tools.md) |
| 权限与策略 | 授权、规则、审批、提示注入防护、租户 | [权限](docs/permissions.md) |
| 事件与可观测性 | 版本化、持久化、可回放的事件；span、脱敏、执行摘要 | [事件](docs/events.md), [权限](docs/permissions.md#credentials) |
| 持久化 | SQLite、原子提交、检查点、租约、幂等、恢复 | [持久化](docs/persistence.md) |
| 命令行与桌面 | `ranzip run`、`approve`、`events`、`recover`…；运行、实时视图、审批卡片、提供商与密钥 | [命令行](docs/cli.md), [桌面应用](docs/desktop.md) |
| 提供商 | Anthropic、OpenAI、Gemini、Ollama、LM Studio、vLLM、Azure、Amazon Bedrock、Vertex AI、Claude Code 及约三百个按名称接入的服务；路由与回退 | [提供商](docs/providers.md), [连接方式](docs/connections.md) |
| 记忆与文档 | 对话、批准的事实、过往工作、冻结的召回；文本、代码、HTML 和 PDF 文件夹并带引用 | [记忆](docs/memory.md), [文档索引](docs/knowledge.md) |
| MCP 与集成 | 两代协议、stdio 与 HTTP、OAuth、固定工具、Ranzip 作为服务器；HTTP、webhook、GitHub、GitLab、Jira、Slack、Discord、SQLite、Postgres | [MCP](docs/mcp.md), [集成](docs/integrations.md) |
| 代码沙箱 | WebAssembly 中的 JavaScript（QuickJS）和 Python：无网络、硬性限额 | [代码沙箱](docs/sandbox.md) |
| 智能体与团队 | 版本化智能体、技能、评估；预算与权限只减不增的委派，审批逐级上报 | [智能体](docs/agents.md), [编排](docs/orchestration.md), [团队](docs/teams.md) |
| 工作流、项目与员工 | 带审批的触发器与流程图；看板、列表、时间线；部门员工、自主级别与预算 | [工作流](docs/workflows.md), [项目](docs/projects.md), [员工团队](docs/workforce.md) |
| 工作 | 智能体分多轮处理仓库副本，范围一次批准；需求、界面、计划与证明 | [工作](docs/work.md), [需求和界面](docs/requirements-and-screens.md), [架构师与计划](docs/planning.md), [经过验证的质量](docs/verification.md) |
| 助手 | 提出由类型化步骤组成的计划；你批准，确定性执行器落实，敏感步骤再次询问 | [助手](docs/assistant.md) |

## 安装

安装包、命令行压缩包和 `SHA256SUMS` 都附在[最新版本](https://github.com/LuisPeixoto/ranzip/releases/latest)中。

| 系统 | 应用 | 命令行 |
|---|---|---|
| **macOS** | `.dmg`（Apple 芯片与 Intel） | `tar.gz`，arm64 和 x86_64 |
| **Windows** | `.msi` 或 `.exe` | `.zip`，x86_64 |
| **Linux** | `.AppImage`、`.deb` 或 `.rpm` | `tar.gz`，x86_64（静态链接）和 arm64 |

安装包**尚未签名**，首次打开时系统会提示。[如何处理该提示](docs/distribution.md)。

也可以从源码构建：需要 Rust 1.97 或更新版本；构建桌面应用还需要 Node.js 22 或更新版本：

```bash
git clone https://github.com/LuisPeixoto/ranzip.git && cd ranzip
cargo build --release -p ranzip-cli        # target/release/ranzip
cd apps/desktop && npm install && npm run tauri build
```

## 快速开始

先用一个临时的数据文件夹试用：

```bash
export RANZIP_HOME=$(mktemp -d)/ranzip                 # a throwaway data folder

ranzip run "What is 17*23 and save it as result" \
  --allow math.evaluate --allow notes.put --approve never
# runs math.evaluate, then stops: notes.put changes something and asks first (exit code 3)

ranzip list
ranzip approve <execution-id>                          # from another process; continues from the checkpoint
ranzip events  <execution-id>                          # the complete, ordered record
```

使用真实模型时（对话会发送给该提供商；用 Ollama 则留在本机）：

```bash
ranzip provider set-key anthropic                      # hidden prompt; kept in the system keychain
ranzip run "What is 17*23?" --allow math.evaluate      # uses Anthropic when it has a key, else the demo model
ranzip run "What time is it?" --allow clock.now --model ollama/qwen3:1.7b --local-only
```

更多内容见[入门指南](docs/getting-started.md)。在 Rust 中使用运行时：

```bash
cargo run -p ranzip-runtime --example embed
```

## 文档

所有指南都用英文撰写。

| | |
|---|---|
| **起步** | [入门指南](docs/getting-started.md) · [桌面应用](docs/desktop.md) · [命令行](docs/cli.md) · [故障排查](docs/troubleshooting.md) |
| **运行时与安全** | [运行时](docs/runtime.md) · [权限](docs/permissions.md) · [工具](docs/tools.md) · [事件](docs/events.md) · [持久化](docs/persistence.md) · [代码沙箱](docs/sandbox.md) |
| **模型与记忆** | [提供商](docs/providers.md) · [连接方式](docs/connections.md) · [模型分配](docs/allocation.md) · [记忆](docs/memory.md) · [文档索引](docs/knowledge.md) |
| **智能体** | [智能体](docs/agents.md) · [技能](docs/skills.md) · [评估](docs/evals.md) · [编排](docs/orchestration.md) · [团队](docs/teams.md) · [员工团队](docs/workforce.md) · [助手](docs/assistant.md) · [助手能做什么](docs/assistant-capabilities.md) |
| **工作与交付** | [工作](docs/work.md) · [需求和界面](docs/requirements-and-screens.md) · [架构师与计划](docs/planning.md) · [经过验证的质量](docs/verification.md) |
| **自动化与连接** | [工作流](docs/workflows.md) · [项目](docs/projects.md) · [MCP](docs/mcp.md) · [集成](docs/integrations.md) |
| **项目本身** | [架构](docs/architecture.md) · [设计系统](docs/design-system.md) · [测试](docs/testing.md) · [工程准则](docs/engineering-guidelines.md) · [分发](docs/distribution.md) · [网站](docs/website.md) · [翻译](docs/translating.md) · [路线图](docs/roadmap.md) |

决策记录在 [ADR](docs/adr) 中，另有[技术对比](docs/research/runtime-landscape.md)。

## 项目结构

```
crates/
  # 核心与运行时
  ranzip-core           执行模型、生命周期与契约
  ranzip-runtime        引擎、循环、工具、策略、上下文、事件
  ranzip-store          执行、事件、检查点的 SQLite 持久化
  ranzip-sandbox        WebAssembly 中的 JavaScript 与 Python
  ranzip-net            网络防护与固定版本下载
  # 模型与记忆
  ranzip-providers      ModelGateway 契约背后的适配器
  ranzip-connect        账户、登录、服务目录
  ranzip-oauth          PKCE、回环应答、令牌调用
  ranzip-memory         对话、事实、知识、记录
  ranzip-sim            测试与演示用的模拟模型
  # 智能体与工作
  ranzip-agents         版本化智能体、技能、评估
  ranzip-assistant      计划的提出与执行
  ranzip-work           在副本上、限定范围内的多轮工作
  ranzip-browser        用于试用所构建系统的浏览器
  ranzip-workflows      触发器、步骤图、决策者
  ranzip-projects       启动运行的任务与做计划的经理
  ranzip-workforce      员工、自主级别与预算
  # 外部世界
  ranzip-mcp            Model Context Protocol 客户端
  ranzip-integrations   受授权约束的原生集成
  ranzip-hub            为命令行与应用装配连接
  ranzip-tools          内置演示工具
  # 界面与度量
  ranzip-cli            ranzip 命令行
  ranzip-bench          测量用户等待的耗时
apps/desktop            Tauri 2 外壳与 Svelte 5 界面
docs/                   指南、架构、决策记录
site/                   ranzip.com 网站
```

## 参与贡献

欢迎提交缺陷报告、文档、测试和代码。请阅读 [CONTRIBUTING.md](CONTRIBUTING.md)、[工程准则](docs/engineering-guidelines.md)和[行为准则](CODE_OF_CONDUCT.md)。

界面翻译的做法见 [docs/translating.md](docs/translating.md)。欢迎母语者纠正：可以提交 pull request，也可以到 [Discussions](https://github.com/LuisPeixoto/ranzip/discussions) 告诉我们。

## 安全

安全漏洞请按 [SECURITY.md](SECURITY.md) 中的说明私下报告。

## 许可证

[MIT](LICENSE)

<p align="center">
<a href="https://ranzip.com/zh-cn/"><img src="docs/readme/footer-zh-cn.svg" width="100%" alt="下载它，在一个一次性的文件夹里试用。 ranzip.com" /></a>
</p>
