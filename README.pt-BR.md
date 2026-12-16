<!-- ranzip-readme-version: 0.26.0 -->
<p align="center"><img src="docs/images/icon.png" width="96" alt="Logotipo do Ranzip" /></p>

<h1 align="center">Ranzip</h1>

<p align="center">English · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.es.md">Español</a> · <a href="README.zh-CN.md">简体中文</a></p>

<p align="center"><a href="https://ranzip.com/pt-br/"><strong>ranzip.com</strong></a></p>

<p align="center"><strong>Um harness para IA.</strong> Execute atividades com permissões explícitas, aprovação humana, limites,<br/>
checkpoints e um registro completo, seja qual for o modelo que faz o raciocínio.</p>

<p align="center">
  <a href="https://github.com/LuisPeixoto/ranzip/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/LuisPeixoto/ranzip/actions/workflows/ci.yml/badge.svg" /></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue.svg" /></a>
  <img alt="Rust and Tauri" src="https://img.shields.io/badge/Rust%20%2B%20Tauri-macOS%20%C2%B7%20Windows%20%C2%B7%20Linux-5b4bdb" />
</p>

![Ranzip esperando a sua aprovação antes de uma ferramenta mudar qualquer coisa](docs/screenshots/run-approval-pt-BR-light.png)

> **Status: em desenvolvimento inicial.** As fases 1 a 26 estão concluídas: o **runtime**, os **provedores**, a **memória**, as **ferramentas e integrações**, os **agentes**,
> a **orquestração**, os **fluxos**, os **projetos** e a **organização de colaboradores**; as fases 10 a 14 auditaram tudo isso segundo as
> [diretrizes de engenharia](docs/engineering-guidelines.md) e concluíram o que havia ficado pendente; a fase 15 ampliou os
> [caminhos até um modelo](docs/connections.md); a fase 16 colocou os agentes, a memória deles e o que fica guardado sob o seu controle; a fase 17 revisou todas as telas e acrescentou
> **Português (Brasil), Español e 简体中文**; a fase 18 trouxe o [assistente](docs/assistant.md), uma conversa que prepara tudo por meio de planos que você aprova, e a fase 19 trouxe o [trabalho](docs/work.md): agentes que fazem um serviço em rodadas, dentro de limites que você aprova uma vez. A fase 20 deu ao produto o novo nome, a nova marca e as novas cores, e telas que usam a janela inteira. A fase 21 deu aos colaboradores um cargo, e aos modelos do trabalho delegado uma classe: cada tarefa recebe a classe mais barata que basta, e mostra-se quanto custa cada modelo e como ele se sai ([alocação de modelos](docs/allocation.md)). A fase 22 construiu software de verdade com modelos de verdade e corrigiu o que isso mostrou, e a fase 23 deixa um trabalho rodar com uma só aprovação, sem interrupções. A fase 24 põe [requisitos e telas](docs/requirements-and-screens.md) antes de qualquer código de um sistema novo, a fase 25 faz a entrega [provar](docs/verification.md) que o que foi construído funciona, e a fase 26 põe uma equipe de arquitetos e um [plano](docs/planning.md) entre as telas e o código. Em seguida vêm o Command Center e o Marketplace (veja o [roadmap](docs/roadmap.md)).
> **Um provedor na nuvem recebe a conversa de uma execução**; use `--local-only` para manter tudo no seu computador.

Um modelo pode ser poderoso, mas a verdadeira força está na **integração, na orquestração e no controle**. O Ranzip é a
infraestrutura por baixo disso: ele decide o que um modelo pode ver, o que pode fazer e quando uma pessoa precisa dizer sim, e registra
tudo. Ele não está preso a um modelo ou a um provedor, e o núcleo não sabe qual deles está por trás.

## Destaques

- **Nada é permitido por padrão.** Uma execução tem permissões explícitas. Uma ferramenta que o modelo nunca recebeu é recusada, mesmo
  que ele peça, e um prompt injetado pelo resultado de uma ferramenta não consegue liberar nada.
- **Uma pessoa no controle, sem como falsificar.** Uma chamada que muda alguma coisa suspende a execução até que uma pessoa responda.
  A resposta fica presa à ferramenta e aos argumentos exatos (por hash), vale uma única vez e sobrevive ao fechamento do programa.
- **Sobrevive a falhas.** O estado é salvo após cada passo no SQLite. Uma execução interrompida continua do último checkpoint; uma
  ferramenta que já terminou nunca roda duas vezes, e uma que não pode ser repetida com segurança pergunta antes a você.
- **Você decide o quanto cada agente pergunta.** Quatro [níveis](docs/agents.md#what-it-may-do-without-asking), de *só sugere* a
  *confiável*, com exceções por ferramenta e a opção *aprovar e não perguntar de novo* em uma aprovação. Os servidores MCP, as ferramentas, os sites e as
  pastas dele são [escolhidos em uma única tela](docs/agents.md#choosing-what-it-may-do-in-the-app), com o que tudo isso soma resumido em uma frase.
- **Apague o que você quiser.** Execuções, conversas, agentes, fluxos, avaliações, memórias e provedores; o
  [conteúdo sai do arquivo do banco de dados](docs/persistence.md#deleting-runs) e ficam só as datas e o custo, para que um orçamento não seja zerado.
- **Tudo fica registrado.** Eventos ordenados e reproduzíveis; um resumo com modelo, ferramentas, tempos e consumo; spans de rastreamento que
  seguem os nomes GenAI do OpenTelemetry (e podem ir para o seu próprio coletor, desligado por padrão); segredos removidos dos eventos e dos logs.
- **Independente de modelo.** O loop conversa com um contrato pequeno, o `ModelGateway`. [Anthropic, OpenAI, Gemini, servidores compatíveis e
  Ollama](docs/providers.md) se conectam por trás dele; as chaves ficam no chaveiro do seu sistema; as rotas recorrem a outro provedor quando um falha.
- **Memória sob o seu controle.** Fatos e preferências que uma pessoa aprova (durante uma execução, o modelo só pode propor), o que um agente
  que você deixa [aprender](docs/memory.md#memory-that-learns) tira das suas próprias palavras, as execuções anteriores de uma
  conversa, pastas de documentos que as execuções citam (mantidas atualizadas conforme mudam, com PDFs digitalizados lidos no seu computador) e um registro do
  trabalho passado, encontrado por palavra-chave e, se você escolher um modelo, por significado. Um [grafo](docs/memory.md#the-memory-graph) mostra como
  tudo se liga e como cresceu. Dê um arquivo a uma execução com `@`, com o botão Anexar ou arrastando-o.
  O que uma execução recebeu fica registrado e visível. Veja [memória](docs/memory.md) e [conhecimento](docs/knowledge.md).
- **Conecta com o mundo de fora, sob as suas regras.** Um [cliente MCP](docs/mcp.md) (stdio e HTTP, OAuth) cujas ferramentas são fixadas e
  revisadas por você, servidores locais em [sandbox](docs/mcp.md#the-sandbox-of-a-local-server) e tudo o que eles pedirem passa por você,
  [integrações nativas](docs/integrations.md) (HTTP, GitHub, GitLab, Jira, Slack, Discord, SQLite, Postgres) com permissões
  por recurso, com login e pull requests, [ferramentas git](docs/tools.md#git) que não deixam um repositório executar nada, uma
  [sandbox WebAssembly](docs/sandbox.md) para código e `ranzip mcp serve` para compartilhar a sua memória com outras ferramentas, ou para executar e
  aprovar a partir delas.
- **Agentes em que você pode confiar para mudar.** [Agentes](docs/agents.md) reutilizáveis, com instruções, [habilidades](docs/skills.md) (com [pacotes](docs/skills.md#packages) fixados e em sandbox, quando precisam deles), ferramentas, memória própria e
  uma lista de modelos que podem usar. Cada mudança é uma versão, cada execução registra qual versão usou, e as [avaliações](docs/evals.md) dizem se uma mudança deixou
  o agente pior. Comece do zero, de uma descrição ou de um entre vinte e cinco agentes prontos, converse com eles no app ou chame-os por MCP.
- **Agentes que trabalham juntos.** Um agente pode consultar outros agentes, vários ao mesmo tempo e em vários níveis, por uma única ferramenta, `agents.delegate`.
  As [equipes](docs/teams.md) dizem quem lidera e quem pode ser consultado. Quem delegou espera sem ocupar um worker, o que ele gasta e pode fazer só
  **diminui** ao descer pela árvore, uma aprovação pedida em qualquer ponto abaixo chega até você, no topo, e o app desenha toda a [árvore](docs/orchestration.md).
- **Veja o porquê e tente de novo.** O [raciocínio](docs/providers.md#reasoning) de um modelo aparece conforme chega; uma execução concluída pode ser [reproduzida em outro modelo](docs/runtime.md#replaying-a-run) sem rodar nada duas vezes; as [suítes](docs/evals.md#suites-and-regressions) pegam respostas que pioraram.
- **Trabalho que roda sozinho e para quando precisa de você.** Os [fluxos](docs/workflows.md) juntam gatilhos (um horário, um webhook, um evento), agentes, condições e aprovações em um grafo que você desenha. Eles são
  versionados, uma execução de teste pergunta antes de cada ação, um passo que envia algo sem perguntar é confirmado quando você publica, uma aprovação fica presa exatamente ao que você viu, e um orçamento por dia, semana ou mês impede que gastem mais.
- **Tarefas que os seus agentes assumem.** Os [projetos](docs/projects.md) guardam tarefas para você e para os seus agentes em um quadro, uma lista e uma linha do tempo. Mover a tarefa de um agente para *Em andamento* inicia a execução dele, uma execução
  concluída chega em *Revisão* com a sua resposta, os quadros aceitam colunas suas, as tarefas podem se repetir, e o gerente de um projeto planeja por ferramentas que perguntam antes de mudar qualquer coisa.
- **Uma equipe de colaboradores com a rédea na sua mão.** Os [colaboradores](docs/workforce.md) são os seus agentes com um papel, um departamento e alguém a quem responder. Cinco níveis de autonomia, um orçamento semanal e um tempo para cada tarefa decidem
  o que um colaborador faz sem perguntar; as ferramentas que sempre perguntam continuam perguntando. Um gerente virtual planeja a semana e escreve o relatório de sexta, num horário que fica desligado até você ligar.
- **Diga o que quer; aprove o que será feito.** O [assistente](docs/assistant.md) lê os seus agentes, equipes, fluxos, projetos e execuções e, quando algo precisa mudar,
  escreve um **plano** que você lê antes: o que cria, o que reaproveita, o que não consegue fazer e o que ainda vai perguntar. Ele não tem nenhuma ferramenta que escreve; só você aprova um plano, e apagar,
  ampliar acessos, conectar, gastar e gatilhos sem ninguém olhando perguntam cada um de novo. Pelo app (⌘J em qualquer tela), por `ranzip assistant` ou por MCP.
- **Entregue um objetivo; confira o que volta.** O [trabalho](docs/work.md) é feito por agentes em rodadas, numa cópia do seu repositório, dentro de um envelope que você aprova uma vez: dinheiro, tempo,
  agentes, quem pode usar o quê e o que pode esperar para ser enviado. **Nada o interrompe.** Qualquer comando roda na cópia e no sandbox do sistema operacional, sem rede; os agentes de cima aprovam o que os de baixo precisam, e cada recusa diz o que fazer em vez disso; o que sairia do seu computador (um push, um pull request, uma mensagem) espera numa **caixa de saída**. No fim você vê o que mudou e o que espera, e uma confirmação entrega a branch e envia o que você escolheu, pelo app. Onde o sistema não consegue confinar comandos (o Windows, por ora), eles ainda perguntam.
  Push, pull requests, mensagens, apagar e baixar dependências sempre perguntam. Feche o app e continue depois; no app, com `ranzip work` ou por MCP.
- **Um sistema novo começa pelos requisitos e telas.** O assistente entrevista você em palavras simples; a equipe escreve [requisitos numerados e telas HTML](docs/requirements-and-screens.md) que você navega numa prévia isolada, que não roda nada. Você muda tudo conversando, e nada é construído até apertar **Iniciar a construção** sobre o que revisou.
- **Arquitetos planejam antes do código.** A API e o modelo de dados são fechados e a construção vira [tarefas pequenas com responsável e dependências](docs/planning.md), mostradas antes de começar e num quadro de projeto; uma mudança depois replaneja só o que ela toca.
- **Provado, não apenas verde.** Um sistema novo roda dentro do sandbox e é usado em um navegador que não alcança mais nada: cada critério
  de aceite precisa de uma prova, cada tela que você aprovou é comparada com a construída, uma página quebrada impede a entrega e o código
  é revisado por um agente que não escreveu nada dele ([qualidade verificada](docs/verification.md)).
- **No seu idioma.** O app segue o idioma do seu sistema e fala inglês, [Português (Brasil), Español e 简体中文](docs/translating.md), com datas, números e valores escritos como o seu idioma os escreve. As correções de quem fala o idioma como língua nativa são bem-vindas.
- **Uma base de código, três sistemas.** Núcleo em Rust, shell em Tauri, testado em macOS, Windows e Linux.
- **Com limites.** Iterações, chamadas de ferramentas, tokens, custo, tempo, tamanho da saída: todo limite é explícito e falha com um motivo claro.

## Capturas de tela

| | |
|---|---|
| ![As provas de um trabalho concluído: cada tela aprovada ao lado da construída, e a revisão de quem não escreveu o código](docs/screenshots/work-proofs-light.png) | |
| ![O plano em revisão: quem faz o quê, o que cada um alcança, as tarefas em ordem, a API e os dados](docs/screenshots/work-plan-light.png) | ![Uma mudança pedida durante a construção: só a tarefa nova espera a sua aprovação](docs/screenshots/work-replan-light.png) |
| ![Um plano do assistente: os passos, os que ainda perguntam e o que só você pode fazer](docs/screenshots/assistant-plan-pt-BR-light.png) | ![O painel do assistente sobre a tela de Execuções, aberto com ⌘J](docs/screenshots/assistant-panel-pt-BR-dark.png) |
| O assistente propõe; você lê o plano, e o que amplia acessos ou gasta ainda pergunta por conta própria. | ⌘J abre a mesma conversa sobre qualquer tela. |

| | |
|---|---|
| ![Uma execução esperando a sua aprovação](docs/screenshots/run-approval-pt-BR-light.png) | ![Um quadro de projeto](docs/screenshots/projects-board-pt-BR-light.png) |
| Uma execução esperando a sua aprovação. | Um quadro de projeto, com as tarefas suas e dos seus agentes. |
| ![O organograma dos colaboradores](docs/screenshots/workforce-chart-pt-BR-light.png) | ![O grafo da memória](docs/screenshots/memory-graph-pt-BR-light.png) |
| O organograma dos colaboradores. | O grafo da memória: o que cada agente aprendeu e onde. |

## Instalação

Os instaladores prontos serão anexados a cada [versão](https://github.com/LuisPeixoto/ranzip/releases). As primeiras versões
não são assinadas (veja [distribuição](docs/distribution.md)). Para compilar a partir do código-fonte, você precisa do Rust 1.97 ou mais recente e, para o
app desktop, do Node.js 22 ou mais recente:

```bash
git clone https://github.com/LuisPeixoto/ranzip.git && cd ranzip
cargo build --release -p ranzip-cli        # target/release/ranzip
cd apps/desktop && npm install && npm run tauri build
```

## Início rápido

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

Os guias são escritos em inglês. Estes são os dez mais úteis para começar:

- [Primeiros passos](docs/getting-started.md): compile o Ranzip e rode a primeira atividade.
- [O runtime](docs/runtime.md): execuções, ciclo de vida, loop, limites e falhas.
- [Permissões, política e aprovações](docs/permissions.md): o que uma IA pode fazer e como uma pessoa decide.
- [Agentes](docs/agents.md): agentes reutilizáveis que você pode versionar e testar.
- [Fluxos](docs/workflows.md): gatilhos, passos, pessoas, versões, o host e webhooks.
- [Projetos](docs/projects.md): tarefas que os agentes assumem, o quadro, a linha do tempo e o gerente.
- [Organização de colaboradores](docs/workforce.md): colaboradores, departamentos, autonomia, orçamentos e a semana do gerente.
- [O assistente](docs/assistant.md): planos que você aprova, o que ainda pergunta e [o que ele sabe fazer](docs/assistant-capabilities.md).
- [O trabalho](docs/work.md): rodadas, o envelope, a cópia e a branch, o que sempre pergunta e os limites.
- [Requisitos e telas](docs/requirements-and-screens.md): a entrevista, os requisitos e as telas de um sistema novo, a revisão e o botão Iniciar a construção.
- [Arquitetos e o plano](docs/planning.md): quem projeta, o plano que você aprova, o quadro e como mudá-lo durante a construção.
- [Linha de comando](docs/cli.md): cada comando, opção e código de saída.
- [App desktop](docs/desktop.md): o app em Tauri.
- [Solução de problemas](docs/troubleshooting.md): sintoma, causa e correção.

Para saber como as traduções são feitas, veja [docs/translating.md](docs/translating.md). Correções de quem fala português como língua nativa são bem-vindas, por pull request ou nas [Discussions](https://github.com/LuisPeixoto/ranzip/discussions).

## Como contribuir

Relatos de bugs, documentação, testes e código são bem-vindos. Leia o [CONTRIBUTING.md](CONTRIBUTING.md), as
[diretrizes de engenharia](docs/engineering-guidelines.md) e o
[código de conduta](CODE_OF_CONDUCT.md). Relate vulnerabilidades em particular, como descrito no [SECURITY.md](SECURITY.md).

## Licença

[MIT](LICENSE)
