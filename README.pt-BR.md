<!-- ranzip-readme-version: 0.27.0 -->
<p align="center">
<a href="https://ranzip.com/pt-br/"><img src="docs/readme/hero-pt-br.svg" width="100%" alt="Ranzip. Agentes que fazem trabalho de verdade, sob as regras que você define." /></a>
</p>

<h1 align="center"><img src="docs/images/icon.png" width="32" height="32" align="top" alt="" /> Ranzip</h1>

<p align="center"><a href="README.md">English</a> · Português (Brasil) · <a href="README.es.md">Español</a> · <a href="README.zh-CN.md">简体中文</a></p>

<p align="center">
  <a href="https://github.com/LuisPeixoto/ranzip/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/LuisPeixoto/ranzip?style=flat-square&color=960756&labelColor=210120&label=release" /></a>
  <a href="https://github.com/LuisPeixoto/ranzip/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/LuisPeixoto/ranzip/ci.yml?branch=main&style=flat-square&labelColor=210120&label=CI" /></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-960756?style=flat-square&labelColor=210120" /></a>
  <a href="https://github.com/LuisPeixoto/ranzip/releases/latest"><img alt="macOS, Windows and Linux" src="https://img.shields.io/badge/macOS%20%C2%B7%20Windows%20%C2%B7%20Linux-790355?style=flat-square" /></a>
  <a href="https://ranzip.com/pt-br/"><img alt="ranzip.com" src="https://img.shields.io/badge/ranzip.com-cd274f?style=flat-square" /></a>
</p>

<p align="center">
  <a href="https://ranzip.com/pt-br/"><strong>Site</strong></a> ·
  <a href="https://ranzip.com/docs/getting-started/"><strong>Documentação</strong></a> ·
  <a href="https://github.com/LuisPeixoto/ranzip/releases/latest"><strong>Download</strong></a> ·
  <a href="docs/roadmap.md"><strong>Roadmap</strong></a>
</p>

O Ranzip é o harness que fica debaixo do modelo. Ele decide o que um agente pode ver e fazer, para e chama uma pessoa quando importa, e guarda o registro de tudo. Seja qual for o modelo que pensa.

> [!NOTE]
> **Em desenvolvimento inicial.** Baixe a [versão mais recente](https://github.com/LuisPeixoto/ranzip/releases/latest), ou acompanhe o que foi feito e o que vem no [roadmap](docs/roadmap.md).
> **Um provedor na nuvem recebe a conversa de uma execução**; use `--local-only` para manter tudo no seu computador.

<p align="center">
<img src="docs/screenshots/work-plan-light.png" width="100%" alt="O plano em revisão: quem faz o quê, o que cada um alcança, as tarefas em ordem, a API e os dados" />
<br /><sub>O plano que você lê antes de qualquer coisa ser construída.</sub>
</p>

## A ideia

Um modelo pode ser poderoso. A força está na *integração, na orquestração e no controle.*

O Ranzip é a infraestrutura por baixo disso. Ele não depende de um modelo, e o seu núcleo não sabe qual está atrás dele.

<table>
<tr>
<td width="33%" valign="top">
<img src="docs/readme/icon-see.svg" width="40" height="40" alt="" />
<p><strong>O que ele pode ver</strong><br />Toda execução tem permissões explícitas: pastas, sites, ferramentas. O que nunca foi dado, ele não alcança, mesmo que peça, e um comando escondido no resultado de uma ferramenta não libera nada.</p>
</td>
<td width="33%" valign="top">
<img src="docs/readme/icon-act.svg" width="40" height="40" alt="" />
<p><strong>O que ele pode fazer</strong><br />Cada chamada de ferramenta é conferida com as regras antes de rodar. Dinheiro, tempo, passos e tamanho têm limite, e uma execução que passa de um limite para com um motivo.</p>
</td>
<td width="33%" valign="top">
<img src="docs/readme/icon-approve.svg" width="40" height="40" alt="" />
<p><strong>Quando uma pessoa diz sim</strong><br />Uma chamada que muda alguma coisa espera por você. A sua resposta fica presa àquela chamada exata, vale uma vez e sobrevive a fechar o programa.</p>
</td>
</tr>
</table>

## Como funciona

<p align="center"><img src="docs/readme/journey-pt-br.svg" width="100%" alt="Você descreve. Um time planeja. Você aprova uma vez." /></p>

Num sistema novo, nenhum código é escrito antes. O time anota o que você pediu, desenha as telas, planeja o trabalho, e você lê tudo antes de qualquer coisa ser construída.

1. **Ele anota o que você pediu.** O assistente entrevista você, depois um analista escreve os requisitos: quem usa, o que pode fazer, as regras e critérios de aceite numerados. Nada é construído por palpite.
2. **Ele desenha as telas.** Um designer desenha cada tela em HTML e CSS simples, ligada aos requisitos. Você navega por elas numa prévia que não executa script e não alcança nada.
3. **Arquitetos planejam a construção.** Os arquitetos fecham a API e o modelo de dados e cortam o trabalho em tarefas pequenas, cada uma com um responsável, o que ela espera e como saber que terminou.
4. **Uma aprovação, presa ao que você leu.** Você vê o custo, os limites e o envelope do que os agentes podem alcançar. Apertar Start aprova exatamente isso, e nada além.
5. **Ele constrói numa cópia, e nada sai.** O trabalho acontece numa cópia do seu repositório, dentro do sandbox do sistema. Um push, um pull request ou uma mensagem esperam numa caixa de saída até você enviar.

[Leia como o trabalho roda](docs/work.md)

## Controle

Nada é permitido por padrão, e tudo é registrado. Este é o cartão de aprovação do app, em miniatura: uma aprovação, para uma chamada exata.

<p align="center"><img src="docs/readme/approval-pt-br.svg" width="88%" alt="Aprovação necessária: notes.put. recusada · esta aprovação já foi usada. Ele pergunta de novo." /></p>

- **Presa à chamada exata.** Uma aprovação fica presa à ferramenta e aos seus argumentos por uma impressão digital. Mude uma letra e ela pergunta de novo.
- **Vale uma vez.** Uma resposta não pode ser reaproveitada em outra chamada, e um modelo não consegue forjar uma.
- **Sobrevive a uma queda.** O estado é salvo a cada passo. Uma ferramenta que terminou nunca roda duas vezes, e uma que não pode ser repetida pergunta antes.
- **Deixa um registro.** Eventos em ordem, que podem ser reproduzidos, com os segredos removidos dos eventos e dos logs.

[Leia como as permissões funcionam](docs/permissions.md)

## Destaques

### <img src="docs/readme/icon-approve.svg" width="24" height="24" align="top" alt="" /> Controle e segurança

- **Nada é permitido por padrão.** Uma execução tem permissões explícitas. Uma ferramenta que o modelo nunca recebeu é recusada, mesmo que ele peça, e um prompt injetado pelo resultado de uma ferramenta não libera nada.
- **Uma pessoa no controle, sem como falsificar.** Uma chamada que muda algo suspende a execução até que uma pessoa responda. A resposta fica presa à ferramenta e aos argumentos exatos (por hash), vale uma única vez e sobrevive ao fechamento do programa.
- **Sobrevive a falhas.** O estado é salvo após cada passo no SQLite. Uma execução interrompida continua do checkpoint; uma ferramenta que já terminou nunca roda duas vezes, e uma que não pode ser repetida com segurança pergunta antes a você.
- **Você decide quanto cada agente pergunta.** Quatro [níveis](docs/agents.md#what-it-may-do-without-asking), de *só sugere* a *confiável*, com exceções por ferramenta e a opção *aprovar e não perguntar de novo*. Os servidores MCP, ferramentas, sites e pastas dele são [escolhidos em uma única tela](docs/agents.md#choosing-what-it-may-do-in-the-app), resumidos em uma frase.
- **Tudo fica registrado.** Eventos ordenados e reproduzíveis; um resumo de modelo, ferramentas, tempos e consumo; spans que seguem os nomes GenAI do OpenTelemetry (e podem ir para o seu coletor, desligado por padrão); segredos removidos de eventos e logs.
- **Apague o que quiser.** Execuções, conversas, agentes, fluxos, avaliações, memórias e provedores; o [conteúdo sai do arquivo do banco de dados](docs/persistence.md#deleting-runs) e ficam só as datas e o custo, para que um orçamento não seja zerado.
- **Com limites.** Iterações, chamadas de ferramentas, tokens, custo, tempo, tamanho da saída: todo limite é explícito e falha com um motivo claro.

### <img src="docs/readme/icon-agents.svg" width="24" height="24" align="top" alt="" /> Agentes e equipes

- **Agentes em que você pode confiar para mudar.** [Agentes](docs/agents.md) reutilizáveis, com instruções, [habilidades](docs/skills.md) (com [pacotes](docs/skills.md#packages) fixados e em sandbox quando precisam), ferramentas, memória própria e uma lista de modelos. Cada mudança é uma versão, cada execução registra a que usou, e as [avaliações](docs/evals.md) dizem se uma mudança piorou o agente. Comece do zero, de uma descrição ou de um dos vinte e cinco agentes prontos, converse com eles no app ou chame-os por MCP.
- **Agentes que trabalham juntos.** Um agente consulta outros, vários ao mesmo tempo e em vários níveis, por uma única ferramenta, `agents.delegate`. As [equipes](docs/teams.md) dizem quem lidera e quem pode ser consultado. Quem delegou espera sem ocupar um worker, o que gasta e pode fazer só **diminui** árvore abaixo, uma aprovação pedida em qualquer nível chega até você, e o app desenha a [árvore](docs/orchestration.md) inteira.
- **Uma equipe de colaboradores com a rédea na sua mão.** Os [colaboradores](docs/workforce.md) são seus agentes com um papel, um departamento e alguém a quem responder. Cinco níveis de autonomia, um orçamento semanal e um tempo por tarefa decidem o que um colaborador faz sem perguntar; as ferramentas que sempre perguntam continuam perguntando. Um gerente virtual planeja a semana e escreve o relatório de sexta, num horário desligado até você ligar.
- **Veja o porquê e tente de novo.** O [raciocínio](docs/providers.md#reasoning) de um modelo aparece conforme chega; uma execução concluída pode ser [reproduzida em outro modelo](docs/runtime.md#replaying-a-run) sem rodar nada duas vezes; as [suítes](docs/evals.md#suites-and-regressions) pegam respostas que pioraram.

### <img src="docs/readme/icon-work.svg" width="24" height="24" align="top" alt="" /> Trabalho e entrega

- **Entregue um objetivo; confira o que volta.** O [trabalho](docs/work.md) é feito por agentes em rodadas, numa cópia do seu repositório, dentro de um envelope que você aprova uma vez: dinheiro, tempo, agentes, quem pode usar o quê e o que pode esperar para ser enviado. **Nada o interrompe.** Os comandos rodam na cópia e no sandbox do sistema operacional, sem rede; os agentes de cima aprovam o que os de baixo precisam, e cada recusa diz o que fazer; o que sairia do seu computador (push, pull request, mensagem) espera numa **caixa de saída**. No fim, uma confirmação entrega a branch e envia o que você escolheu. Onde o sistema não consegue confinar comandos (o Windows, por ora), eles ainda perguntam.
- **Um sistema novo começa pelos requisitos e telas.** O assistente entrevista você em palavras simples; a equipe escreve [requisitos numerados e telas HTML](docs/requirements-and-screens.md) que você navega numa prévia isolada. Nada é construído até você apertar Iniciar sobre o que revisou.
- **Arquitetos planejam antes do código.** A API e o modelo de dados são fechados e a construção vira [tarefas pequenas com responsável e dependências](docs/planning.md), mostradas antes de começar e num quadro; uma mudança depois replaneja só o que toca.
- **Provado, não apenas verde.** Um sistema novo roda no sandbox e é usado num navegador que não alcança mais nada: cada critério de aceite precisa de prova, cada tela aprovada é comparada com a construída, uma página quebrada impede a entrega e o código é revisado por um agente que não o escreveu ([qualidade verificada](docs/verification.md)).
- **Diga o que quer; aprove o que será feito.** O [assistente](docs/assistant.md) lê seus agentes, equipes, fluxos, projetos e execuções e, quando algo precisa mudar, escreve um **plano** que você lê antes: o que cria, o que reaproveita, o que não consegue e o que ainda vai perguntar. Ele não tem ferramenta que escreve; só você aprova um plano, e apagar, ampliar acessos, conectar, gastar e gatilhos sem supervisão perguntam de novo. No app (⌘J em qualquer tela), por `ranzip assistant` ou por MCP.
- **Trabalho que roda sozinho e para quando precisa de você.** Os [fluxos](docs/workflows.md) juntam gatilhos (horário, webhook, evento), agentes, condições e aprovações num grafo que você desenha. São versionados, o teste pergunta antes de cada ação, um passo que envia sem perguntar é confirmado ao publicar, a aprovação fica presa ao que você viu e um orçamento por dia, semana ou mês impede que gastem mais.
- **Tarefas que os seus agentes assumem.** Os [projetos](docs/projects.md) guardam tarefas suas e dos agentes em quadro, lista e linha do tempo. Mover a tarefa de um agente para *Em andamento* inicia a execução, a concluída chega em *Revisão* com a resposta, os quadros aceitam colunas suas, tarefas podem se repetir e o gerente do projeto planeja por ferramentas que perguntam antes de mudar algo.

### <img src="docs/readme/icon-memory.svg" width="24" height="24" align="top" alt="" /> Modelos, memória e conexões

- **Independente de modelo.** O loop conversa com um contrato pequeno, o `ModelGateway`. [Anthropic, OpenAI, Gemini, servidores compatíveis e Ollama](docs/providers.md) se conectam por trás dele; as chaves ficam no chaveiro do sistema; as rotas recorrem a outro provedor quando um falha.
- **Memória sob o seu controle.** Fatos e preferências que uma pessoa aprova (durante uma execução o modelo só propõe), o que um agente que você deixa [aprender](docs/memory.md#memory-that-learns) tira das suas palavras, execuções anteriores, pastas de documentos citados (atualizadas, com PDFs digitalizados lidos no seu computador) e um registro do trabalho passado, buscado por palavra-chave ou, se você escolher um modelo, por significado. Um [grafo](docs/memory.md#the-memory-graph) mostra como tudo se liga. O que uma execução recebeu fica registrado e visível. Veja [memória](docs/memory.md) e [conhecimento](docs/knowledge.md).
- **Conecta com o mundo de fora, sob as suas regras.** Um [cliente MCP](docs/mcp.md) (stdio e HTTP, OAuth) com ferramentas fixadas e revisadas por você, servidores locais em [sandbox](docs/mcp.md#the-sandbox-of-a-local-server), [integrações nativas](docs/integrations.md) (HTTP, GitHub, GitLab, Jira, Slack, Discord, SQLite, Postgres) com permissões por recurso, login e pull requests, [ferramentas git](docs/tools.md#git) que não deixam um repositório executar nada, um [sandbox WebAssembly](docs/sandbox.md) para código e `ranzip mcp serve` para compartilhar a memória ou executar e aprovar a partir de outras ferramentas.

### <img src="docs/readme/icon-platform.svg" width="24" height="24" align="top" alt="" /> Plataforma

- **No seu idioma.** O app segue o idioma do sistema e fala inglês, [Português (Brasil), Español e 简体中文](docs/translating.md), com datas, números e valores escritos como o seu idioma escreve. Correções de falantes nativos são bem-vindas.
- **Uma base de código, três sistemas.** Núcleo em Rust, shell em Tauri, testado em macOS, Windows e Linux.

## Capturas de tela

As imagens abaixo são anteriores à versão 0.27.0: a barra superior, o Início, as Configurações, os Modelos de IA e a caixa de mensagem do assistente estão diferentes.

### Assistente e trabalho

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/assistant-plan-pt-BR-light.png" alt="Um plano do assistente: os passos em ordem, os que ainda perguntam, o que só você pode fazer e o botão de aprovar" />
<br /><sub>O assistente propõe; você lê o plano.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/assistant-done-light.png" alt="Um plano que a plataforma aplicou: todos os passos feitos, com a impressão digital do que foi aprovado" />
<br /><sub>Um plano aprovado, aplicado passo a passo.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/assistant-panel-pt-BR-dark.png" alt="O painel do assistente sobre a tela de Execuções, aberto com ⌘J" />
<br /><sub>⌘J abre a mesma conversa sobre qualquer tela.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/work-proofs-light.png" alt="As provas de um trabalho concluído: cada tela aprovada ao lado da construída, e a revisão de um agente que não escreveu nada dele" />
<br /><sub>Prova: telas aprovadas ao lado das construídas.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/work-replan-light.png" alt="Uma mudança pedida durante a construção: só a tarefa nova espera a sua aprovação" />
<br /><sub>Uma mudança replaneja só o que ela toca.</sub>
</td>
<td width="50%"></td>
</tr>
</table>

### Execuções e aprovações

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/images/ui-new-run.png" alt="Nova execução" />
<br /><sub>Escolha o que a execução pode usar. O que muda algo avisa que pergunta antes.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/run-approval-pt-BR-light.png" alt="Cartão de aprovação" />
<br /><sub>A ferramenta, os argumentos exatos, por que você é consultado e a impressão digital da chamada.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/approval-git-push-light.png" alt="Um git push esperando aprovação, com o remoto, a branch, o commit e o diff" />
<br /><sub>O push pergunta com o commit exato e o diff, e nunca força.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/approval-db-light.png" alt="Uma mudança no banco de dados esperando aprovação" />
<br /><sub>O que a mudança faria, com o SQL destacado.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/replay-compare-light.png" alt="Uma repetição comparada lado a lado com a execução original" />
<br /><sub>Uma execução repetida em outro modelo, com as ferramentas respondidas pelo registro.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/run-notes-reasoning-dark.png" alt="Uma execução com as notas que os agentes compartilham e o raciocínio de cada passo" />
<br /><sub>Notas compartilhadas e o que o modelo pensou em cada passo.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/run-tree-light.png" alt="Uma execução e os agentes que ela consultou" />
<br /><sub>A árvore do trabalho: quem foi consultado, quanto custou e como terminou.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/runs-delete-dark.png" alt="Apagando três execuções, com o que sai de vez e o que fica" />
<br /><sub>Apagar diz o que sai de vez e o que fica.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/inbox-dark.png" alt="A Caixa de entrada" />
<br /><sub>Tudo o que espera uma decisão, do mais antigo ao mais novo, num só lugar.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/new-run-attachments-dark.png" alt="Nova execução com arquivos anexados e o custo esperado" />
<br /><sub>Arquivos anexados com <code>@</code> ou arrastando, e o custo esperado.</sub>
</td>
</tr>
</table>

### Agentes e equipes

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/agents-new-light.png" alt="Criando um agente do zero, de uma descrição ou de um modelo pronto" />
<br /><sub>Um agente novo do zero, de uma descrição ou de um pronto.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/agent-access-light.png" alt="Com que liberdade o agente trabalha e um resumo do que ele pode fazer" />
<br /><sub>O que um agente pode fazer é escolhido, não digitado.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/agent-chat-light.png" alt="O chat de um agente" />
<br /><sub>Converse com um agente: chamadas e aprovações ficam na conversa.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/agent-versions-light.png" alt="Versões de um agente" />
<br /><sub>Cada mudança é uma versão que dá para comparar e reverter.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/agent-evals-light.png" alt="As avaliações de um agente, com o julgamento em lote" />
<br /><sub>Casos de avaliação, julgados em lote pela metade do preço.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/agent-skill-packages-light.png" alt="Os pacotes que uma habilidade precisa, esperando aprovação" />
<br /><sub>Pacotes de uma habilidade, fixados por hash e aprovados antes de rodar.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/team-page-dark.png" alt="Uma equipe: o líder, os membros que ele consulta e as versões" />
<br /><sub>Quem lidera, quem pode ser consultado e todas as versões.</sub>
</td>
<td width="50%"></td>
</tr>
</table>

### Fluxos, projetos e colaboradores

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/workflow-editor-light.png" alt="O editor de fluxos" />
<br /><sub>Gatilhos, um agente, uma condição, uma aprovação e ações num quadro.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/workflow-run-dark.png" alt="Uma execução de fluxo esperando aprovação" />
<br /><sub>A execução para por uma pessoa: o cartão mostra exatamente o que é aprovado.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/workflow-budget-dark.png" alt="Um fluxo que começa quando uma tarefa termina, roda outro e cria uma tarefa, dentro de um orçamento semanal" />
<br /><sub>Começa quando uma tarefa é entregue, dentro do orçamento semanal.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/workflow-new-ticket-dark.png" alt="Um fluxo que começa num ticket novo e abre um pull request" />
<br /><sub>Começa numa issue nova e abre um pull request.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/projects-board-pt-BR-light.png" alt="Um quadro de projeto" />
<br /><sub>Tarefas suas e dos seus agentes, com o que precisa de você.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/projects-lanes-light.png" alt="Um quadro de projeto com colunas próprias" />
<br /><sub>Colunas suas, cada uma contando como um de quatro estados.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/projects-timeline-dark.png" alt="A linha do tempo de um projeto" />
<br /><sub>Barras por progresso, o dia de hoje e setas entre tarefas.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/workforce-chart-pt-BR-light.png" alt="O organograma" />
<br /><sub>Você no topo, quem responde a você abaixo e os números de cada um.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/workforce-departments-light.png" alt="Colaboradores agrupados por departamento, um deles uma equipe" />
<br /><sub>Agentes e equipes como colaboradores, movidos entre departamentos.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/worker-page-dark.png" alt="Um colaborador" />
<br /><sub>Autonomia, limites, agenda, tarefas e o que fez na semana.</sub>
</td>
</tr>
</table>

### Memória e documentos

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/memory-graph-pt-BR-light.png" alt="O grafo da memória: quem lembra do quê, os assuntos, as conversas em que se aprendeu e o que espera uma pessoa" />
<br /><sub>O que cada agente aprendeu, onde e o que ainda espera você.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/documents-light.png" alt="Documentos: pastas monitoradas, com PDFs digitalizados lidos neste computador" />
<br /><sub>Pastas mantidas atualizadas, arquivos lidos de scans e um ilegível.</sub>
</td>
</tr>
</table>

### Integrações e configurações

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/integrations-connected-light.png" alt="Integrações" />
<br /><sub>Servidores e serviços ao vivo. As ferramentas esperam sua revisão.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/server-sandbox-light.png" alt="O sandbox de um servidor MCP local" />
<br /><sub>Um servidor local inicia em sandbox: pastas, rede e o que é aplicado.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/settings-mcp-serve-dark.png" alt="O comando que deixa outros clientes MCP usarem o Ranzip" />
<br /><sub>Iniciar execuções e responder aprovações ficam desligados até você escolher.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/settings-general-dark.png" alt="Configurações: conversas longas, por quanto tempo as execuções ficam e telemetria" />
<br /><sub>Resumos, retenção com prévia e telemetria desligada até haver um endereço.</sub>
</td>
</tr>
</table>

## O que ele faz

| Área | O que faz | Guia |
|---|---|---|
| Motor de execução e ciclo de vida | Criar, iniciar, pausar, retomar, cancelar, recuperar. Onze estados, transições validadas | [Runtime](docs/runtime.md) |
| O loop | Contexto, chamada ao modelo, ferramentas, validação, limites, novas tentativas, tempos-limite | [Runtime](docs/runtime.md) |
| Montador de contexto | Fontes ordenadas e com orçamento; a memória entra por aqui | [ADR-0007](docs/adr/0007-context-builder.md) |
| Ferramentas | Contrato no formato MCP, validação por schema, tempos-limite, teto de saída, oito ferramentas de demonstração | [Ferramentas](docs/tools.md) |
| Permissões e política | Permissões, regras, aprovações, contenção de prompt injection, tenants | [Permissões](docs/permissions.md) |
| Eventos e observabilidade | Eventos versionados, persistidos e reproduzíveis; spans, ocultação de segredos, resumo da execução | [Eventos](docs/events.md), [Permissões](docs/permissions.md#credentials) |
| Persistência | SQLite, commits atômicos, checkpoints, leases, idempotência, recuperação | [Persistência](docs/persistence.md) |
| Linha de comando e desktop | `ranzip run`, `approve`, `events`, `recover`…; execuções, visão ao vivo, cartão de aprovação, provedores e chaves | [Linha de comando](docs/cli.md), [App desktop](docs/desktop.md) |
| Provedores | Anthropic, OpenAI, Gemini, Ollama, LM Studio, vLLM, Azure, Amazon Bedrock, Vertex AI, Claude Code e cerca de trezentos outros pelo nome; rotas e fallback | [Provedores](docs/providers.md), [Conexões](docs/connections.md) |
| Memória e documentos | Conversa, fatos aprovados, trabalho passado, recall congelado; pastas de texto, código, HTML e PDF com citações | [Memória](docs/memory.md), [Documentos](docs/knowledge.md) |
| MCP e integrações | As duas eras do protocolo, stdio e HTTP, OAuth, ferramentas fixadas, o Ranzip como servidor; HTTP, webhooks, GitHub, GitLab, Jira, Slack, Discord, SQLite, Postgres | [MCP](docs/mcp.md), [Integrações](docs/integrations.md) |
| Sandbox de código | JavaScript (QuickJS) e Python em WebAssembly: sem rede, limites rígidos | [Sandbox de código](docs/sandbox.md) |
| Agentes e equipes | Agentes versionados, habilidades, avaliações, delegação com orçamentos e permissões que só diminuem, aprovações que sobem a árvore | [Agentes](docs/agents.md), [Orquestração](docs/orchestration.md), [Equipes](docs/teams.md) |
| Fluxos, projetos e colaboradores | Gatilhos e grafos com aprovações; quadros, listas e linhas do tempo; colaboradores em departamentos com autonomia e orçamentos | [Fluxos](docs/workflows.md), [Projetos](docs/projects.md), [Organização de colaboradores](docs/workforce.md) |
| Trabalho | Agentes em rodadas numa cópia do seu repositório, num envelope aprovado uma vez; requisitos, telas, plano e prova | [Trabalho](docs/work.md), [Requisitos e telas](docs/requirements-and-screens.md), [Arquitetos e o plano](docs/planning.md), [Qualidade verificada](docs/verification.md) |
| Assistente | Propõe planos de passos tipados; você aprova, um executor determinístico aplica, passos sensíveis perguntam de novo | [O assistente](docs/assistant.md) |

## Instalação

Instaladores, pacotes de linha de comando e `SHA256SUMS` estão na [versão mais recente](https://github.com/LuisPeixoto/ranzip/releases/latest).

| Sistema | App | Linha de comando |
|---|---|---|
| **macOS** | `.dmg` para Apple silicon e Intel | `tar.gz`, arm64 e x86_64 |
| **Windows** | `.msi` ou `.exe` | `.zip`, x86_64 |
| **Linux** | `.AppImage`, `.deb` ou `.rpm` | `tar.gz`, x86_64 (estático) e arm64 |

Os pacotes **ainda não são assinados**, por isso o sistema avisa na primeira vez. [O que fazer com o aviso](docs/distribution.md).

Ou compile a partir do código-fonte, com Rust 1.97 ou mais recente e, para o app desktop, Node.js 22 ou mais recente:

```bash
git clone https://github.com/LuisPeixoto/ranzip.git && cd ranzip
cargo build --release -p ranzip-cli        # target/release/ranzip
cd apps/desktop && npm install && npm run tauri build
```

## Início rápido

Experimente numa pasta de dados descartável:

```bash
export RANZIP_HOME=$(mktemp -d)/ranzip                 # a throwaway data folder

ranzip run "What is 17*23 and save it as result" \
  --allow math.evaluate --allow notes.put --approve never
# runs math.evaluate, then stops: notes.put changes something and asks first (exit code 3)

ranzip list
ranzip approve <execution-id>                          # from another process; continues from the checkpoint
ranzip events  <execution-id>                          # the complete, ordered record
```

Com um modelo de verdade (a conversa vai para esse provedor, ou fica aqui com o Ollama):

```bash
ranzip provider set-key anthropic                      # hidden prompt; kept in the system keychain
ranzip run "What is 17*23?" --allow math.evaluate      # uses Anthropic when it has a key, else the demo model
ranzip run "What time is it?" --allow clock.now --model ollama/qwen3:1.7b --local-only
```

Mais em [primeiros passos](docs/getting-started.md). Para usar o runtime a partir do Rust:

```bash
cargo run -p ranzip-runtime --example embed
```

## Documentação

Os guias são escritos em inglês.

| | |
|---|---|
| **Começar** | [Primeiros passos](docs/getting-started.md) · [App desktop](docs/desktop.md) · [Linha de comando](docs/cli.md) · [Solução de problemas](docs/troubleshooting.md) |
| **Runtime e segurança** | [Runtime](docs/runtime.md) · [Permissões](docs/permissions.md) · [Ferramentas](docs/tools.md) · [Eventos](docs/events.md) · [Persistência](docs/persistence.md) · [Sandbox de código](docs/sandbox.md) |
| **Modelos e memória** | [Provedores](docs/providers.md) · [Conexões](docs/connections.md) · [Alocação de modelos](docs/allocation.md) · [Memória](docs/memory.md) · [Documentos](docs/knowledge.md) |
| **Agentes** | [Agentes](docs/agents.md) · [Habilidades](docs/skills.md) · [Avaliações](docs/evals.md) · [Orquestração](docs/orchestration.md) · [Equipes](docs/teams.md) · [Organização de colaboradores](docs/workforce.md) · [O assistente](docs/assistant.md) · [O que o assistente sabe fazer](docs/assistant-capabilities.md) |
| **Trabalho e entrega** | [Trabalho](docs/work.md) · [Requisitos e telas](docs/requirements-and-screens.md) · [Arquitetos e o plano](docs/planning.md) · [Qualidade verificada](docs/verification.md) |
| **Automação e conexões** | [Fluxos](docs/workflows.md) · [Projetos](docs/projects.md) · [MCP](docs/mcp.md) · [Integrações](docs/integrations.md) |
| **Projeto** | [Arquitetura](docs/architecture.md) · [Design system](docs/design-system.md) · [Testes](docs/testing.md) · [Diretrizes de engenharia](docs/engineering-guidelines.md) · [Distribuição](docs/distribution.md) · [Site](docs/website.md) · [Tradução](docs/translating.md) · [Roadmap](docs/roadmap.md) |

As decisões ficam nos [ADRs](docs/adr), e há uma [comparação de tecnologias](docs/research/runtime-landscape.md).

## Estrutura do projeto

```
crates/
  # núcleo e runtime
  ranzip-core           modelo de execução, ciclo de vida e contratos
  ranzip-runtime        motor, loop, ferramentas, política, contexto, eventos
  ranzip-store          persistência SQLite de execuções, eventos, checkpoints
  ranzip-sandbox        JavaScript e Python em WebAssembly
  ranzip-net            guarda de rede e downloads fixados
  # modelos e memória
  ranzip-providers      adaptadores atrás do contrato ModelGateway
  ranzip-connect        contas, login, catálogo de serviços
  ranzip-oauth          PKCE, resposta no loopback, chamadas de token
  ranzip-memory         conversa, fatos, conhecimento, registros
  ranzip-sim            modelos simulados para testes e demos
  # agentes e trabalho
  ranzip-agents         agentes versionados, habilidades, avaliações
  ranzip-assistant      planos propostos e aplicados
  ranzip-work           rodadas numa cópia, dentro de um envelope
  ranzip-browser        o navegador em que o sistema construído é usado
  ranzip-workflows      gatilhos, grafos de passos, pessoas que decidem
  ranzip-projects       tarefas que iniciam execuções, um gerente que planeja
  ranzip-workforce      colaboradores, autonomia e orçamentos
  # o mundo de fora
  ranzip-mcp            cliente do Model Context Protocol
  ranzip-integrations   integrações nativas atrás de permissões
  ranzip-hub            monta as conexões para CLI e app
  ranzip-tools          ferramentas de demonstração embutidas
  # interfaces e medições
  ranzip-cli            a linha de comando ranzip
  ranzip-bench          cronometra o que as pessoas esperam
apps/desktop            shell Tauri 2 e interface Svelte 5
docs/                   guias, arquitetura, registros de decisão
site/                   o site ranzip.com
```

## Como contribuir

Relatos de bugs, documentação, testes e código são bem-vindos. Leia o [CONTRIBUTING.md](CONTRIBUTING.md), as [diretrizes de engenharia](docs/engineering-guidelines.md) e o [código de conduta](CODE_OF_CONDUCT.md).

Para saber como as traduções são feitas, veja [docs/translating.md](docs/translating.md). Correções de quem fala português são bem-vindas, por pull request ou nas [Discussions](https://github.com/LuisPeixoto/ranzip/discussions).

## Segurança

Relate vulnerabilidades em particular, como descrito no [SECURITY.md](SECURITY.md).

## Licença

[MIT](LICENSE)

<p align="center">
<a href="https://ranzip.com/pt-br/"><img src="docs/readme/footer-pt-br.svg" width="100%" alt="Baixe e teste numa pasta descartável. ranzip.com" /></a>
</p>
