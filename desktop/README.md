# Watchpile para desktop, em Rust

A janela e o servidor num programa só: as telas em [GPUI](https://gpui.rs) com o
[GPUI Kit](https://gpui-kit.com), e o servidor de `../rust` rodando dentro do mesmo
processo. Por que ele existe está no brief, 3.0 e 3.4.

**É o app publicado nas releases desde a `v0.4.0`.** O antigo app em Electron
(`../electron`) continua no repositório por enquanto, mas não sai mais nas releases.

```bash
cargo run                       # os dados ficam na pasta "Watchpile Dev"
WATCHPILE_DB_PATH=<arquivo> cargo run
cargo test
```

Em release a pasta de dados é a mesma do Electron, para quem trocar de um para o
outro achar a própria biblioteca. As variáveis de ambiente são as do servidor
(`README.md` da raiz).

## O que já existe

| Tela | Aqui | Falta |
| --- | --- | --- |
| `/login` | entrar, criar a primeira conta, sair | |
| `/setup` | idioma e tipos da instalação | |
| `/library` | quatro modos, busca, filtros, ordenação, `+`/`−`, progresso exato, status, adicionar, editar, pôr em pilha, reler do provedor, remover e capas | |
| `/library/:id` | progresso, tempo, status, nota, notas, pilhas, o que o provedor diz da obra, links, temporadas e episódios, obras relacionadas e parecidas, vincular a um provedor, ver a obra por outro antes de trocar, desvincular, e as mesmas ações do menu da carta | |
| `/search/:provider/:id` | a mesma página, só com o que o provedor diz, e adicionar à biblioteca | |
| `/` (Home) | os widgets de lista, grade e fita, com as ações das obras, reordenar as obras de cada um, e adicionar, configurar, arrastar, redimensionar e remover widgets | o widget de números, que também falta na web |
| `/piles` | três modos, busca, ordenação, criar, editar com a capa, e apagar | |
| `/piles/:id` | quatro modos, busca, tipo, ordenação, editar, apagar, fixar na sidebar, adicionar, tirar e reordenar obras, e as ações delas | |
| `/search` | tipo e fonte dentro do campo, fonte guardada na conta, resultados com o que já é da pessoa, os motivos de não haver resposta, adicionar à mão, e o atalho do admin para onde se resolve | |
| O sino e `/notifications` | o número do que não foi visto, o painel com os recentes, dispensar, o histórico por público e por idade, e o atalho de cada aviso para a seção onde ele se resolve | |
| `/settings/*` | a coluna das seções, conta com apagar a biblioteca, preferências, importar, exportar, tipos de mídia, provedores, rede, armazenamento, logs, versão nova com baixar e instalar, e sobre | |
| Janela | servidor embutido, sessão guardada, menu do macOS, o client web para outros aparelhos na porta 3210 se ela estiver livre, e o pacote publicado nas releases para Windows, macOS e Linux | |

A sidebar só mostra o destino que já existe aqui, e embaixo as pilhas fixadas. Ela recolhe
pela alça da borda, e a escolha fica guardada neste computador.

## O pacote

```bash
cargo install cargo-packager --version 0.11.8 --locked   # uma vez
node desktop/package.mjs                                 # sai em desktop/target/package
```

Ele builda o client web do repositório ao lado, compila em release e faz o pacote do
sistema em que roda: `.dmg` (Apple Silicon), instalador do Windows ou AppImage. **Os
nomes dos arquivos são os do app em Electron**, porque é por eles que a tela de
atualização de quem já o tem instalado acha o arquivo novo.

No Windows o instalador tira o app em Electron antes de entrar (`installer.nsi`), sem
tocar na biblioteca. O workflow `build.yml` faz isso de verdade a cada PR, e nos
três sistemas abre o app empacotado e pede uma página a ele (`smoke.mjs`).

## Como ele é organizado

- **Nenhum tipo do contrato é escrito aqui.** Eles vêm de `watchpile_server::api`,
  que são as structs que o servidor escreve. O app fala com ele por HTTP, pelas
  mesmas rotas do client web.
- **As cores vêm de `tokens.css`**, lido na compilação. Ele é cópia do
  `watchpile-client`: mudou lá, copia aqui.
- **Os textos moram em `src/copy.rs`**, e nenhuma tela escreve o seu.
- **Imagem se entrega por bytes, já reduzida.** Pelo caminho padrão o GPUI guarda
  toda imagem que já carregou.
- **As escolhas do aparelho ficam em `desktop.json`**, ao lado do banco: é o
  `localStorage` do client web.
- **O GPUI não desfoca o que está atrás** dentro da janela, então as peças de vidro
  ficam só translúcidas.

## Conferir na tela

Os testes abrem as telas de verdade contra um servidor de verdade, sem janela. Para
ver os pixels, a feature `driver` dirige o app por roteiro e tira captura
([documentação](https://gpui-kit.com/docs/driver.md)):

```bash
echo 'screenshot /tmp/tela.png' | GPUI_KIT_DRIVER=stdin cargo run --features driver
```
