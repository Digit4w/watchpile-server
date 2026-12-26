# O servidor em Rust

A reescrita do servidor do Watchpile. **É ele que roda na imagem do Docker.** O app
de desktop continua com o de Node, em `../src/`, até existir o desktop em Rust.

A promessa é a mesma API e o mesmo banco. O cliente web não muda, e os dois
servidores abrem o mesmo `.db`, em qualquer ordem, um de cada vez.

## Rodar

```bash
cargo run --manifest-path rust/Cargo.toml   # as mesmas variáveis do de Node
bun run test:rust                           # os testes do Node contra ele
cargo test --manifest-path rust/Cargo.toml  # os dele
```

## Como se sabe que é a mesma API

`bun run test:rust` roda os testes de HTTP que o servidor Node já tinha, sem
mudar uma linha, contra o binário daqui (`../vitest.rust.config.ts`). O
`test/rust/handover.test.ts` cobre o que só aparece com os dois: trocar um pelo
outro sem deslogar ninguém, e responder igual ao mesmo pedido.

Os testes trocam o `fetch` do processo deles por um dublê. O servidor daqui, só na
compilação de teste, manda para lá cada pedido que faria a um provedor
(`../test/rust/app.ts`). O que os testes do Node provam por dentro, o
`test/rust/providers.test.ts` e o `test/rust/import.test.ts` provam pela API.

**Portar uma feature é pôr os testes dela no `include` daquela configuração e
fazer passar.** Rota que ainda não foi portada responde 404.

## O que já foi portado

- [x] Base: banco, migrations, log, sessão, cliente web, `health`, `meta`, `auth`, `setup`
- [x] `piles`, `entries`, `home-widgets`, `preferences`, `media-types`
- [x] `notifications`, `network`, `logs`, `storage`, `export`
- [x] `providers`, `search`, `titles`, `art`, os vínculos da obra e o aquecimento da
      arte de obra nova
- [x] `import`, com `/api/entries/refresh` e `/api/entries/fill`, que rodam no mesmo
      trabalho em segundo plano
- [x] `updates`, e com ele o aviso de versão nova no sino. Baixar e aplicar vem com o
      desktop: como no Docker de hoje, a rota existe e recusa
- [x] A troca no Docker (`../Dockerfile`)
- [ ] O `openapi.json` nascer daqui. Enquanto o de Node existir é ele quem o gera, e
      gerar dos dois lados daria duas versões do contrato

## O que é compartilhado com o servidor Node

As migrations (`../src/db/migrations`), a versão (`../package.json`) e o
`../openapi.json` são embutidos no binário pela compilação. Migration nova
continua nascendo do `drizzle-kit`, e vale para os dois.

## O que muda de propósito

| Caso | Node | Rust |
| --- | --- | --- |
| Corpo que não passa na validação | 400 com o erro cru do Zod | 400 com `{ "message": … }`, que é o que o contrato declara |
| JSON quebrado | 500 | 400 |
| Corpo que não é JSON | segue com o corpo vazio | 415 |
| Pedido sem sessão e com corpo inválido | 400 | 401 |
| Id na URL como `1.0`, `1e0` ou `0x1` | lê como 1 | 400 |
| Inteiro escrito como `5.0`, ou acima de 2⁵³ | aceita o primeiro, recusa o segundo | o contrário |
| `occurredAt: null` | grava 1970 | conta como ausente: agora |
| `occurredAt` sem fuso, ou o `updated_at` do CSV | hora local do servidor | UTC |
| `occurredAt` que não é ISO 8601 (`2020`, `Sat, 02 May 2020`) | adivinha | 400 |
| Jogo do IGDB sem data de lançamento | é de 1970 | fica sem ano |
| Testar outras credenciais de quem troca chave por token | usa o token das antigas | troca pelas que foram digitadas |
| A carta e o aquecimento pedem a mesma arte juntos | duas idas ao provedor | uma |
| Número do provedor com mais de 19 dígitos | repassa | conta como desconhecido |
| `updated_at` do CSV que não é ISO 8601 | adivinha | vale a hora do import |
| Import que o servidor deixou no meio ao cair | fecha quando alguém abre a tela | fecha ao subir |
| Import que falha no meio de um lote | fica o que já tinha entrado | o lote inteiro volta atrás |
| Item nulo na lista do MyAnimeList ou do AniList | derruba o import | pula o item |
| Progresso acima de 2⁶³ no CSV | aceita | vira problema da linha |
| Desligar a consulta de versão nova enquanto ela responde | a resposta volta a aparecer | fica esquecida |
| Tag de release que não é uma versão | pode esconder as outras | não disputa |
| O sino aberto em duas abas, com a consulta vencida | duas consultas ao GitHub | uma |
| Falha interna | 500 com a mensagem do erro | 500 sem ela, que fica só no log |
| `index.html` e os arquivos do cliente | sem regra de cache | `no-cache`: o navegador confere antes de reusar |
| Variável de ambiente vazia | erro, ou zero | conta como ausente |
| Resposta com menos de 1 KB | comprimida | crua |
