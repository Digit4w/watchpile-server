# syntax=docker/dockerfile:1

# ---- build ----
# Roda na máquina que constrói e compila para a que vai usar. Emulada, a
# compilação da outra arquitetura levaria muitas vezes mais.
FROM --platform=$BUILDPLATFORM rust:1.100.1-slim-bookworm AS build
ARG BUILDARCH TARGETARCH
RUN if [ "$BUILDARCH" != "$TARGETARCH" ]; then \
    case "$TARGETARCH" in \
      amd64) cross="gcc-x86-64-linux-gnu libc6-dev-amd64-cross" ;; \
      arm64) cross="gcc-aarch64-linux-gnu libc6-dev-arm64-cross" ;; \
    esac; \
    apt-get update \
      && apt-get install --no-install-recommends --yes $cross \
      && rm -rf /var/lib/apt/lists/*; \
  fi

WORKDIR /app
# O binário leva embutidos a versão, o contrato e as migrations.
COPY package.json openapi.json ./
COPY src/db/migrations ./src/db/migrations
COPY rust ./rust
# As chaves que o produto embarca chegam como secret, e só no CI. Sem elas a
# instalação pede a própria chave em Settings.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
  --mount=type=cache,target=/app/rust/target,id=watchpile-$TARGETARCH \
  --mount=type=secret,id=tmdb_api_key,env=EMBED_TMDB_API_KEY \
  --mount=type=secret,id=mal_client_id,env=EMBED_MAL_CLIENT_ID \
  case "$TARGETARCH" in \
    amd64) arch=x86_64 ;; \
    arm64) arch=aarch64 ;; \
    *) echo "unsupported architecture: $TARGETARCH" >&2; exit 1 ;; \
  esac \
  && target="$arch-unknown-linux-gnu" gcc="$arch-linux-gnu-gcc" \
  && rustup target add "$target" \
  && export "CC_$(echo "$target" | tr - _)=$gcc" \
    "CARGO_TARGET_$(echo "$target" | tr a-z- A-Z_)_LINKER=$gcc" \
  && cargo build --release --locked --manifest-path rust/Cargo.toml --target "$target" \
  && cp "rust/target/$target/release/watchpile-server" /watchpile-server

# ---- runtime ----
FROM debian:bookworm-slim AS runtime

# gosu: droppar de root pro usuário PUID/PGID no entrypoint.
# sqlite3: comando de backup documentado no README (VACUUM INTO) — copiar o
# .db com o servidor rodando em WAL pode gerar backup corrompido.
RUN apt-get update \
  && apt-get install --no-install-recommends --yes gosu sqlite3 \
  && rm -rf /var/lib/apt/lists/*

RUN groupadd --system watchpile \
  && useradd --system --gid watchpile --create-home watchpile

WORKDIR /app
ENV WATCHPILE_DB_PATH=/data/watchpile.db
ENV PORT=3210

COPY --from=build /watchpile-server /usr/local/bin/watchpile-server
# client-dist/ existe sempre no contexto (mesmo vazio, via .gitkeep) — quem
# builda com o client de verdade dentro (README, "Docker") o preenche antes
# do `docker build`; sem isso, o container sobe só com a API.
COPY client-dist ./client-dist
COPY docker/entrypoint.sh /entrypoint.sh
RUN chmod +x /entrypoint.sh

VOLUME /data
EXPOSE 3210

HEALTHCHECK --interval=30s --timeout=5s --start-period=15s --retries=3 \
  CMD ["watchpile-server", "healthcheck"]

ENTRYPOINT ["/entrypoint.sh"]
CMD ["watchpile-server"]
