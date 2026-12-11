<p align="center">
  <img src="frontend/public/icons/icon-192.png" width="72" height="72" alt="" />
</p>

<h1 align="center">GinHub</h1>

<p align="center">
  Um lugar local para ver, instalar, atualizar e monitorar as Skills e Plugins das suas ferramentas de IA para
  programação: Claude Code, OpenAI Codex, OpenCode e Antigravity.
</p>

<p align="center">
  <a href="README.md">English</a> ·
  <a href="#início-rápido">Início rápido</a> ·
  <a href="docs/ADAPTERS.md">Suporte por ferramenta</a> ·
  <a href="docs/API.md">API</a> ·
  <a href="SECURITY.md">Segurança</a>
</p>

<p align="center">
  <a href="https://github.com/lucasrbsouza/ginhub/actions/workflows/ci.yml"><img src="https://github.com/lucasrbsouza/ginhub/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT License" /></a>
</p>

<p align="center">
  <img src="docs/screenshots/dashboard-light.png" alt="Painel do GinHub com as quatro ferramentas de IA detectadas, atualizações pendentes e notificações não lidas" width="900" />
</p>

---

## O problema

Quem usa mais de uma ferramenta de IA acaba com Skills e Plugins espalhados em várias pastas: `~/.claude/skills`,
`~/.agents/skills`, `~/.config/opencode`, `~/.gemini/config`, caches de plugins e as mesmas pastas de novo dentro de
cada projeto. Depois de algumas semanas fica difícil responder perguntas simples:

- O que está instalado, em qual ferramenta, globalmente ou em qual projeto?
- De onde veio, qual versão é e existe uma mais nova?
- A mesma skill está instalada duas vezes com versões diferentes?
- Como ela é usada no Codex, em comparação com o Claude Code?

O GinHub responde a essas perguntas em uma interface web que roda na sua máquina e permite agir sobre as respostas:
instalar a partir de uma URL Git, atualizar uma instalação ou várias, ativar, desativar, remover e desfazer. Um serviço
em segundo plano continua verificando com a página fechada e avisa você, inclusive com notificações do sistema via
Web Push.

O GinHub é local: sem conta e sem serviço na nuvem. Ele só acessa a rede para ler registros públicos de pacotes e
repositórios Git, e para entregar notificações ao serviço de push do seu navegador.

## Funcionalidades

**Inventário**

- Descobre Skills e Plugins das quatro ferramentas, globais e por projeto, com um adaptador independente por
  ferramenta ([docs/ADAPTERS.md](docs/ADAPTERS.md) lista cada caminho e mecanismo com a fonte oficial).
- Para cada instalação: ferramenta, escopo, projeto, caminho, repositório de origem, branch, tag ou commit, versão
  instalada, status, situação de atualização, última verificação, documentação e compatibilidade.
- Datas nunca são inventadas. O GinHub diferencia a data comprovada de instalação (registrada pela ferramenta ou pelo
  GinHub), a estimativa pela data dos arquivos (identificada como tal), a data em que o GinHub encontrou o item e a
  última modificação.
- Aponta duplicidades entre ferramentas, cópias global e local da mesma skill, versões diferentes entre projetos,
  instalações sem origem conhecida, arquivos modificados localmente e itens não instalados pelo GinHub.
- Uma mesma pasta pode ser carregada por várias ferramentas (o OpenCode também lê `~/.claude/skills` e
  `~/.agents/skills`). O GinHub modela cada par ferramenta/pasta e lista todas as ferramentas afetadas por uma operação.

**Gerenciamento**

- Instalação por URL Git (GitHub ou qualquer host Git HTTPS), em uma branch, tag ou commit. O GinHub analisa o
  repositório, encontra Skills e Plugins, mostra a matriz de compatibilidade, permite escolher ferramentas, escopo e
  projeto, mostra exatamente quais arquivos serão gravados e pede confirmação.
- Instalações são cópias controladas de arquivos. Scripts, hooks e comandos dos repositórios **nunca** são
  executados. Quando a ferramenta exige o próprio CLI, o GinHub mostra o comando oficial e explica o motivo. A
  atualização de plugins de marketplace do Claude Code (`claude plugin update`) é executada pelo próprio GinHub depois
  da sua confirmação, quando ele pode executar comandos no seu computador
  ([comandos oficiais](#comandos-oficiais-das-ferramentas-agente-do-host)).
- Ativação e desativação pelo mecanismo documentado de cada ferramenta (`skillOverrides` no Claude Code,
  `[[skills.config]]` e `[plugins.*]` no Codex). Quando a ferramenta não tem esse mecanismo, o GinHub informa.
- Remoção de uma ferramenta, de um projeto ou de todas as ferramentas de uma vez, em lote.
- Toda alteração é planejada antes (instalação afetada, ferramenta, escopo, projeto, arquivos e chaves de
  configuração), confirmada, com backup, aplicada de forma atômica, verificada e registrada. Qualquer operação pode ser
  desfeita enquanto o backup existir.

**Atualizações**

- Detecta novos commits na branch acompanhada e tags de versão mais novas, com a lista de commits e as release notes
  do GitHub quando existem.
- Instalações fixadas em uma tag ou commit nunca são movidas sem você pedir.
- Atualize uma instalação, uma seleção, ou filtre por tipo, ferramenta, escopo ou projeto. Cada instalação é
  independente: atualizar a cópia do Claude Code não mexe na cópia do Codex.
- Antes de atualizar, o GinHub compara seus arquivos com a versão que instalou e mostra arquivos adicionados,
  removidos ou alterados na origem e localmente. Você escolhe se a origem prevalece (suas edições ficam no backup) ou
  se as edições locais são mantidas. Arquivos que você criou são sempre preservados.
- Detecta novas versões das próprias ferramentas de IA (registro npm, repositório RPM do Antigravity) e atualiza o
  Claude Code, o Codex e o OpenCode com o comando oficial de cada um (`claude update`, `codex update`,
  `opencode upgrade <versão>`) depois da sua confirmação. O comando, a saída e a versão lida em seguida ficam no
  histórico; uma atualização que deixa a versão igual aparece como falha. O
  Antigravity é instalado como pacote do sistema, que exige permissão de administrador, então o GinHub só mostra as
  instruções. Nada é atualizado automaticamente.

**Monitoramento e notificações**

- Um worker em segundo plano dentro do servidor, independente do navegador: varredura do inventário a cada 15
  minutos, atualizações de Skills e Plugins a cada 6 horas, atualizações das ferramentas a cada 12 horas, limpeza
  diária. Os intervalos são configuráveis.
- Também acompanha repositórios de origem arquivados ou removidos, mudanças de licença, avisos de segurança publicados
  (GitHub), configurações inválidas das ferramentas, pastas que sumiram, cópias global e local conflitantes e
  verificações que falharam.
- Central de notificações com lidas, não lidas, arquivar, dispensar, filtros por categoria, prioridade e ferramenta,
  pesquisa e uma ação recomendada para cada evento. Eventos novos chegam em tempo real (Server-Sent Events).
- Notificações do sistema via Web Push, inclusive com a página do GinHub fechada (veja as
  [limitações](#web-push-o-que-funciona-e-o-que-não-funciona)). Vários navegadores e dispositivos podem se inscrever.
- Preferências por categoria, ferramenta e integração; push só acima de uma prioridade; silenciar por um tempo;
  horário de silêncio; limite de push por hora; deduplicação.

**Interface**

- Temas claro, escuro e do sistema, português do Brasil (padrão) e inglês, responsiva de celulares pequenos a
  monitores ultrawide, utilizável pelo teclado, testada com axe contra as regras da WCAG 2.2 AA.

## Capturas de tela

São capturas reais do GinHub rodando sobre uma pasta pessoal de exemplo criada por
[`frontend/scripts/screenshots.mjs`](frontend/scripts/screenshots.mjs).

| | |
|---|---|
| ![Tabela do inventário com integrações, ferramentas, escopo e observações](docs/screenshots/inventory.png) | ![Matriz de compatibilidade no tema escuro](docs/screenshots/compatibility.png) |
| ![Página de atualizações com quatro atualizações disponíveis](docs/screenshots/updates.png) | ![Central de notificações no tema escuro](docs/screenshots/notifications.png) |
| ![Página da integração, aba de compatibilidade com evidências](docs/screenshots/integration.png) | ![Painel em um celular](docs/screenshots/mobile.png) |

## Como funciona

```
 navegador ─HTTP/SSE─▶ ┌──────────────── container GinHub ────────────────┐
   ▲                   │ API Axum ─ adaptadores (Claude Code, Codex,      │
   │ Web Push          │            OpenCode, Antigravity)                │
   │                   │ worker ─ agendador ─ entrega de push             │
 serviço de push ◀─────│ SQLite (data/ginhub.db) · backups · chave VAPID  │
                       └──────┬───────────────────────────────────────────┘
                              │ bind mounts nos mesmos caminhos absolutos
                ~/.claude  ~/.codex  ~/.agents  ~/.config/opencode  ~/.gemini
                          + as pastas de projetos que você autorizar

 agente do host (opcional, no seu computador) ◀── data/host-agent/ ──▶ GinHub
   executa só: claude update · codex update · opencode upgrade · claude plugin update
```

- **Backend**: Rust, Axum e Tokio, SQLite com migrações versionadas (sqlx), logs estruturados (tracing).
- **Frontend**: Svelte 5 e TypeScript, um pequeno design system (`src/lib/ds`), dicionários de i18n e um service
  worker para push.
- **Montagens no mesmo caminho**: dentro do Docker cada pasta do host é montada no mesmo caminho absoluto que tem no
  host, então os caminhos registrados pelas ferramentas continuam válidos sem tradução.

Mais: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) · [docs/API.md](docs/API.md) · [docs/ADAPTERS.md](docs/ADAPTERS.md)

## Requisitos

- Docker Engine 24+ com Compose v2, ou Docker Desktop.
- Linux ou macOS. No Windows, rode o GinHub dentro do WSL 2, junto das ferramentas instaladas lá; caminhos nativos do
  Windows (`C:\Users\…`) ainda não são suportados.
- Um navegador. Para notificações do sistema: navegador desktop com Web Push (Firefox, Chrome, Edge, Safari 16.1+ no
  macOS).

## Início rápido

```bash
git clone https://github.com/lucasrbsouza/ginhub.git
cd ginhub
scripts/setup.sh --project-root ~/code     # pasta que contém seus projetos; pode repetir; opcional
docker compose up -d --build
```

Abra <http://localhost:8484>. A primeira varredura do inventário começa na hora.

O `scripts/setup.sh` grava dois arquivos ignorados pelo git:

- `.env`: seu UID e GID (para os arquivos gravados pelo GinHub continuarem seus), sua pasta pessoal, as raízes de
  projetos autorizadas e o endereço publicado.
- `docker-compose.override.yml`: um bind mount para cada pasta de ferramenta que existe na sua máquina
  (`~/.claude`, `~/.codex`, `~/.agents`, `~/.config/opencode`, `~/.gemini`), montagens somente leitura usadas apenas
  para detectar versões, e suas raízes de projetos.

Rode de novo depois de instalar outra ferramenta ou para adicionar uma raiz de projetos. Para configurar à mão, copie
`.env.example` para `.env` e `docker-compose.override.example.yml` para `docker-compose.override.yml`.

Comandos úteis:

```bash
docker compose logs -f ginhub        # logs estruturados
docker compose ps                    # estado de saúde
docker compose down                  # parar (os dados ficam em ./data)
docker compose up -d --build         # atualizar depois de um git pull
```

### Comandos oficiais das ferramentas (agente do host)

Um container não consegue iniciar programas instalados no seu computador, então, no Docker, o GinHub não roda
`claude update` nem `codex --version` sozinho. O **agente do host** é a peça opcional que faz isso. Ele é o mesmo
binário do GinHub, iniciado como serviço do seu usuário:

```bash
scripts/install-host-agent.sh              # Linux (systemd --user) e macOS (launchd)
scripts/install-host-agent.sh --uninstall
```

Rode depois de `docker compose up -d --build`: no Linux, o script pega o binário da imagem `ginhub:local`, para o
agente ficar na mesma versão do container; senão, usa `backend/target/release/ginhub` (no macOS, compile antes com
`cd backend && cargo build --release`). Binários de versões do GinHub sem o agente são ignorados. Ele se recusa a
rodar como root.

O que o agente faz, e nada além disso:

- Executa, com o seu usuário, só estes comandos, com argumentos validados e sem shell: `claude update`,
  `codex update`, `opencode upgrade <versão>` e `claude plugin update <plugin@marketplace> --scope <escopo> --json`. Cada
  execução é algo que você confirmou no GinHub; a saída fica no histórico.
- Grava o `--version` de cada CLI em `data/host-probe.json` ao iniciar, a cada 5 minutos e depois de uma atualização,
  para manter atualizadas as versões que o GinHub mostra.
- Conversa com o GinHub só por arquivos em `data/host-agent/` (pasta com modo 0700, arquivos do seu usuário). Não abre
  nenhuma porta de rede.

*Configurações → Comandos oficiais* mostra se o agente está conectado. Sem ele, o GinHub continua mostrando os comandos
para você executar. Quando o GinHub roda direto no seu computador (fora do Docker), ele mesmo executa esses comandos e
não precisa do agente. Use `GINHUB_HOST_COMMANDS=false` para apenas mostrar os comandos.

Se o marketplace de um plugin do Claude Code declarar um comando próprio para a atualização, o Claude Code só continua
depois que uma pessoa aprovar exatamente aquele comando. O GinHub mostra o comando e só refaz a atualização com
`--accept-command <sha256>` se você aprovar; ele nunca usa `--yes`.

Sem o agente, as versões das ferramentas ainda podem ser gravadas pelo probe do host (ele grava
`data/host-probe.json` e nada mais):

```bash
scripts/host-probe.sh          # Linux/macOS
scripts/host-probe.ps1         # Windows PowerShell
```

## Usando o GinHub

**Projetos.** Instalações locais só são encontradas nos projetos cadastrados na página *Projetos*, e só dentro das
raízes passadas ao `setup.sh` (`GINHUB_PROJECT_ROOTS`). O GinHub nunca varre o disco por conta própria. Um projeto que
desaparece é informado, não apagado.

**Instalar.** *Instalar* → cole a URL do repositório (e, se quiser, uma branch, tag ou commit) → o GinHub lista o que
encontrou, com documentação e matriz de compatibilidade → escolha ferramentas, escopo e projeto → revise os arquivos e
configurações que vão mudar → confirme. Plugins que executam código dentro da ferramenta (plugins do OpenCode, por
exemplo) exigem uma confirmação explícita do risco.

**Atualizar.** *Atualizações* lista cada instalação com versão mais nova, os commits ou release notes entre as
versões e o que muda. Use o botão da linha, selecione várias linhas ou *Atualizar todas*. Uma instalação fixada
aparece em aba própria e só é movida quando você a inclui explicitamente. Resultados, falhas e itens não executados
aparecem por instalação, e toda atualização pode ser desfeita em *Histórico*. Atualizações feitas pelo CLI da própria
ferramenta (plugins de marketplace do Claude Code) não têm backup do GinHub; a ferramenta guarda a versão anterior no
próprio cache.

**Atualizar ferramentas de IA.** *Ferramentas* → *Atualizar Claude Code* (ou Codex, OpenCode) mostra o comando exato,
executa depois da sua confirmação e lê de novo a versão instalada. No Docker, isso precisa do
[agente do host](#comandos-oficiais-das-ferramentas-agente-do-host).

**Ativar, desativar, remover.** Pela página da integração ou pela barra de ações em lote do inventário. A confirmação
lista ferramenta, escopo, projeto, arquivos e chaves de configuração envolvidas. Quando a ferramenta não tem mecanismo
suportado, o diálogo explica e mostra a alternativa documentada.

**Notificações.** *Configurações → Notificações* define o que chega à central e o que vira notificação do sistema,
por categoria e ferramenta, além de horário de silêncio, silenciar por um tempo e limite por hora.
*Configurações → Notificações do sistema* ativa o Web Push no navegador atual e lista os navegadores e dispositivos
inscritos.

### Prioridades das notificações

| Prioridade | Usada para | Vai para o sistema por padrão |
|---|---|---|
| Crítica | Avisos de segurança com severidade alta ou crítica; operação que falhou e cuja restauração automática também falhou | Sim, mesmo no horário de silêncio |
| Alta | Demais avisos de segurança; operações que falharam; repositório de origem removido ou inacessível; configuração inválida de ferramenta; instalações com problema; pasta monitorada ou projeto que desapareceu; operação interrompida por reinício | Sim |
| Média | Nova versão de Skill ou Plugin; nova versão de ferramenta de IA; repositório arquivado; mudança de licença; modificações locais detectadas; cópias global e local diferentes; incompatibilidade encontrada; falhas repetidas de verificação | Sim |
| Baixa | Novas instalações encontradas; instalação fixada com versão mais nova disponível; uma falha isolada de verificação | Não (só na central) |

O limite para push é configurável. Eventos repetidos são agrupados (janela de deduplicação de 24 horas por padrão) e
um evento que descreve um estado (como "a versão X está disponível") é informado uma vez.

## Monitoramento em segundo plano

O worker inicia com o servidor e não depende do frontend. As tarefas ficam no SQLite com agenda, último resultado e
próxima execução. Um lease no banco garante que só uma instância as execute, mesmo com dois containers usando a mesma
pasta de dados.

| Situação | Monitoramento | Notificações |
|---|---|---|
| Container ligado e página aberta | Ativo | Central, tempo real e push |
| Container ligado e página fechada | Ativo | Push, quando suportado |
| Container ligado e navegador fechado | Ativo | Push em segundo plano, quando navegador e sistema suportam |
| Container desligado | Parado | Nenhuma |
| Container reiniciado | Retoma sozinho; agendas são mantidas | Notificações e entregas pendentes são mantidas |

Depois de uma parada abrupta (queda de energia, `docker kill`), o trabalho que estava em andamento é marcado como
*interrompido* e informado, e o worker retoma assim que o lease anterior expira (90 segundos).

O que foi validado (dezembro de 2026, Docker 29, Linux): o worker detectou um novo commit na origem de uma skill
instalada sem nenhuma página aberta (0 clientes SSE), gravou a notificação e a entregou pelo serviço de push da Mozilla
ao Firefox 159 sem nenhuma aba do GinHub aberta; o service worker a exibiu como notificação do sistema, e ela estava na
central ao reabrir a página. Reinícios normais e a recuperação após `SIGKILL` também foram verificados. Para repetir a
parte do push na sua máquina: [`frontend/scripts/validate-background-push.mjs`](frontend/scripts/validate-background-push.mjs).

### Web Push: o que funciona e o que não funciona

Web Push é um recurso do navegador, não algo que o Docker faça sozinho: o container entrega a mensagem criptografada
ao serviço de push do fabricante do navegador, e o navegador a exibe.

- Exige permissão de notificação, navegador compatível, service worker registrado, acesso de saída do container ao
  serviço de push e contexto seguro (`https://` ou `http://localhost`).
- Com a página fechada, as notificações chegam enquanto o processo do navegador estiver rodando. Com o navegador
  totalmente fechado, depende do navegador e do sistema: Chrome e Edge continuam recebendo depois que a última janela
  fecha quando a opção "continuar executando apps em segundo plano" está ligada; caso contrário o serviço de push guarda
  a mensagem e o navegador a mostra quando abrir de novo (o GinHub pede que cada mensagem seja guardada por 24 horas).
- Builds do Chromium sem chaves de API do Google (como o Chromium do Playwright) criam assinaturas que o serviço de
  push rejeita. Use Chrome, Edge, Firefox ou Safari oficiais.
- A aparência (som, agrupamento, banners) é controlada pelo sistema. Modos "não perturbe" ou de foco podem escondê-las.
- Se o push falhar, a notificação continua na central. Assinaturas que o serviço de push informa como expiradas são
  desativadas automaticamente.
- A chave VAPID é criada na primeira execução em `data/vapid_private_key.pem` (permissão 0600). Apagá-la invalida todas
  as assinaturas.

## Acesso por outros dispositivos

Por padrão o GinHub escuta apenas em `127.0.0.1`. Para abrir no celular ou em outro computador:

1. Coloque-o atrás de HTTPS. Navegadores só permitem service workers e push em origens seguras, então
   `http://192.168.x.x:8484` mostra a interface mas não recebe notificações do sistema. Um proxy reverso com
   certificado confiável para seus dispositivos funciona bem, por exemplo o Caddy com CA interna:
   ```
   ginhub.lan {
     tls internal
     reverse_proxy 127.0.0.1:8484
   }
   ```
2. Adicione o nome do host em `GINHUB_ALLOWED_HOSTS` no `.env` (requisições com outro cabeçalho `Host` são recusadas
   para bloquear DNS rebinding).
3. Defina `GINHUB_ACCESS_TOKEN` (`scripts/setup.sh --lan` gera um). O navegador pede o token uma vez e o guarda em um
   cookie HTTP-only.
4. Só se o proxy rodar em outra máquina, publique a porta na rede com `GINHUB_PUBLISH=0.0.0.0:8484`.

Quem alcançar o GinHub com o token pode alterar arquivos nas pastas das suas ferramentas. Não o exponha na internet.

## Configuração

Todas as opções são variáveis de ambiente, documentadas em [.env.example](.env.example). As principais estão na
[tabela do README em inglês](README.md#configuration).

## Segurança

O GinHub altera arquivos de outras ferramentas, por isso é conservador de propósito:

- Grava apenas nas pastas das ferramentas e nas raízes autorizadas, depois de resolver links simbólicos e recusar path
  traversal; nunca apaga arquivo que não pertença à instalação identificada.
- O conteúdo dos repositórios é copiado, nunca executado. Links simbólicos e pastas `.git` dos pacotes não são
  copiados.
- Toda alteração é planejada, confirmada, com backup e registrada; arquivos de configuração são editados preservando o
  formato e gravados de forma atômica.
- A API aceita só nomes de host permitidos, exige um cabeçalho próprio e mesma origem em alterações (CSRF) e um token
  de acesso opcional. O container roda com o seu usuário, sem capabilities, com imagem somente leitura.
- Comandos oficiais das ferramentas só rodam depois de confirmados, de uma lista fixa, com argumentos validados e sem
  shell. O agente do host opcional não aceita nada além disso, nunca roda como root e não abre porta de rede.

Detalhes e como relatar uma vulnerabilidade: [SECURITY.md](SECURITY.md).

## Desenvolvimento

```bash
# backend (http://127.0.0.1:8484)
cd backend && cargo run

# frontend com recarga automática (http://localhost:5173, encaminha /api ao backend)
cd frontend && npm ci && npm run dev
```

Verificações executadas na CI:

```bash
cd backend && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
cd frontend && npm run format:check && npm run check && npm test && npm run build && npx playwright test
```

Veja [CONTRIBUTING.md](CONTRIBUTING.md).

## Status e roadmap

Versão 0.1.0. Tudo o que está em *Funcionalidades* está implementado e coberto por testes automatizados ou pela
validação descrita acima. Limitações conhecidas:

- Dentro do Docker, atualizar ferramentas e ler versões das que não guardam arquivo de versão exigem o agente do host
  (ou o probe do host, só para versões).
- Caminhos nativos do Windows não são suportados (use o WSL 2).
- Skills do OpenCode e do Antigravity não podem ser ativadas ou desativadas automaticamente: nenhuma das duas
  ferramentas documenta um mecanismo estável (veja [docs/ADAPTERS.md](docs/ADAPTERS.md)).
- Plugins de marketplace do Claude Code e do Codex são instalados e removidos pelo CLI da própria ferramenta; o GinHub
  mostra os comandos. Plugins de marketplace do Codex não têm comando de atualização documentado, então a atualização
  deles também aparece como comandos.
- O Antigravity é atualizado pelo gerenciador de pacotes do sistema ou pelo próprio atualizador (permissão de
  administrador); o GinHub só mostra como.

Roadmap:

- Imagens pré-compiladas multi-arquitetura e releases assinadas.
- Suporte nativo ao Windows.
- Mais ferramentas (Gemini CLI, Cursor, Windsurf) por novos adaptadores.
- Importação e exportação do inventário.

## Como contribuir

Issues e pull requests são bem-vindos. Comece por [CONTRIBUTING.md](CONTRIBUTING.md); para adicionar uma ferramenta,
veja [docs/ADAPTERS.md](docs/ADAPTERS.md). Siga o [Código de Conduta](CODE_OF_CONDUCT.md).

## Licença

[MIT](LICENSE)
