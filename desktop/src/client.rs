//! O cliente HTTP. As rotas são as mesmas do client web.
use anyhow::anyhow;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use ureq::http::{Response, StatusCode, header};
use ureq::{RequestBuilder, typestate::WithBody};
use watchpile_server::api::{
    Audience, Cleared, Credentials, Details, Entry, History, ImportMode, ImportStatus, Link,
    LogFilter, LogPage, MediaType, Meta, Network, Notifications, Pile, PileSort, PileWithDetails,
    Probed, Provider, ProviderName, Reason, Refusal, Relation, Results, SearchSources, Sort,
    Status, Storage, Template, Unit, Units, Unread, Updates, User, Visibility, Widget, encode,
    setup,
};

#[derive(Debug)]
pub enum Failure {
    /// O servidor respondeu que não, com este status.
    Refused(u16),
    /// Ele respondeu, e quem não respondeu foi o provedor.
    Unavailable(Reason),
    /// A busca não teve onde procurar.
    Unsearchable(Refusal),
    /// Ainda há tantas obras que dependem disto.
    InUse(i64),
    /// Não houve resposta, ou ela não era o que se esperava.
    Broken(anyhow::Error),
}

impl<E: Into<anyhow::Error>> From<E> for Failure {
    fn from(error: E) -> Self {
        Self::Broken(error.into())
    }
}

/// De quem se pergunta: uma obra da biblioteca, ou uma do catálogo do provedor.
#[derive(Clone)]
pub enum Source {
    Entry(i64),
    Provider(Relation),
}

impl Source {
    fn path(&self) -> String {
        match self {
            Self::Entry(id) => format!("/api/entries/{id}"),
            Self::Provider(title) => format!(
                "/api/search/{}/{}",
                encode(&title.provider),
                encode(&title.external_id)
            ),
        }
    }

    /// O id de um provedor só vale dentro do tipo.
    fn media_type(&self) -> &str {
        match self {
            Self::Entry(_) => "",
            Self::Provider(title) => &title.media_type,
        }
    }

    fn details(&self) -> String {
        match self {
            Self::Entry(_) => self.path() + "/details",
            Self::Provider(_) => self.path(),
        }
    }
}

/// O nome que o servidor deu ao arquivo, e o conteúdo.
pub type Download = (String, Vec<u8>);

/// Que parte do log se pede. O instante é o de uma linha que já se tem.
pub enum Slice {
    Newest,
    Before(f64),
    After(f64),
}

/// O que o servidor guarda porque pode buscar de novo.
#[derive(Clone, Copy, PartialEq)]
pub enum Cache {
    /// O que os provedores responderam.
    Answers,
    Art,
}

pub type Result<T> = std::result::Result<T, Failure>;

#[derive(Clone)]
pub struct Client {
    origin: Arc<str>,
    agent: ureq::Agent,
    /// Para as imagens que vêm direto do provedor, sem a sessão junto.
    outside: ureq::Agent,
    session: Arc<Session>,
    /// Onde moram o banco, a sessão e as escolhas deste aparelho.
    pub data_dir: Arc<Path>,
}

/// O recorte da biblioteca que está na tela.
#[derive(Clone, Default, PartialEq)]
pub struct Filters {
    pub search: String,
    pub media_type: Option<String>,
    pub status: Option<Status>,
}

impl Filters {
    pub fn any(&self) -> bool {
        *self != Self::default()
    }
}

impl Client {
    pub fn new(origin: &str, data_dir: &Path) -> Self {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            // Um proxy do sistema não tem o que fazer entre o app e ele mesmo.
            .proxy(None)
            .build();
        Self {
            origin: origin.into(),
            agent: config.into(),
            outside: ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(30)))
                .build()
                .into(),
            session: Arc::new(Session::open(data_dir.join("session"))),
            data_dir: data_dir.into(),
        }
    }

    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        read(self.fetch(path, [])?)
    }

    fn fetch<const N: usize>(
        &self,
        path: &str,
        query: [(&str, &str); N],
    ) -> Result<Response<ureq::Body>> {
        accepted(self.ask(path, query)?)
    }

    /// A resposta como ela veio, para quem lê a recusa também.
    fn ask<const N: usize>(
        &self,
        path: &str,
        query: [(&str, &str); N],
    ) -> Result<Response<ureq::Body>> {
        let request = self.agent.get(format!("{}{path}", self.origin));
        Ok(request
            .query_pairs(query.into_iter().filter(|(_, value)| !value.is_empty()))
            .header(header::COOKIE, self.session.cookie())
            .call()?)
    }

    fn post(&self, path: &str, body: impl Serialize) -> Result<Response<ureq::Body>> {
        self.send(self.agent.post(format!("{}{path}", self.origin)), body)
    }

    fn patch(&self, path: &str, body: impl Serialize) -> Result<Response<ureq::Body>> {
        self.send(self.agent.patch(format!("{}{path}", self.origin)), body)
    }

    fn delete(&self, path: &str) -> Result<Response<ureq::Body>> {
        let request = self.agent.delete(format!("{}{path}", self.origin));
        accepted(
            request
                .header(header::COOKIE, self.session.cookie())
                .call()?,
        )
    }

    fn send(
        &self,
        request: RequestBuilder<WithBody>,
        body: impl Serialize,
    ) -> Result<Response<ureq::Body>> {
        accepted(
            request
                .header(header::COOKIE, self.session.cookie())
                .send_json(body)?,
        )
    }

    pub fn setup_status(&self) -> Result<setup::Status> {
        self.get("/api/setup/status")
    }

    /// `None` é "sem sessão": resposta, e não falha.
    pub fn me(&self) -> Result<Option<User>> {
        match self.get("/api/auth/me") {
            Ok(user) => Ok(Some(user)),
            Err(Failure::Refused(401)) => Ok(None),
            Err(failure) => Err(failure),
        }
    }

    pub fn log_in(&self, credentials: &Credentials) -> Result<User> {
        self.enter("/api/auth/login", credentials)
    }

    pub fn create_admin(&self, credentials: &Credentials) -> Result<User> {
        self.enter("/api/setup/account", credentials)
    }

    /// Termina o primeiro uso: a língua da instalação e os tipos que ficam.
    pub fn configure(&self, language: &str, keep: &[String]) -> Result<()> {
        let choice = json!({ "language": language, "keep": keep });
        self.post("/api/setup/instance", choice)?;
        Ok(())
    }

    fn enter(&self, path: &str, credentials: &Credentials) -> Result<User> {
        let response = self.post(path, credentials)?;
        let cookie = response
            .headers()
            .get(header::SET_COOKIE)
            .and_then(|value| value.to_str().ok()?.split(';').next())
            .ok_or_else(|| anyhow!("the server did not send a session"))?;
        self.session.keep(cookie)?;
        read(response)
    }

    pub fn log_out(&self) -> Result<()> {
        match self.post("/api/auth/logout", ()) {
            // Sessão que o servidor já esqueceu também é estar fora.
            Ok(_) | Err(Failure::Refused(401)) => Ok(self.session.forget()?),
            Err(failure) => Err(failure),
        }
    }

    pub fn media_types(&self) -> Result<Vec<MediaType>> {
        self.get("/api/media-types")
    }

    /// Os que o produto embarca.
    pub fn templates(&self) -> Result<Vec<Template>> {
        self.get("/api/media-types/templates")
    }

    pub fn add_type(&self, info: Value) -> Result<MediaType> {
        read(self.post("/api/media-types", info)?)
    }

    pub fn edit_type(&self, slug: &str, changes: Value) -> Result<MediaType> {
        read(self.patch(&format!("/api/media-types/{}", encode(slug)), changes)?)
    }

    pub fn remove_type(&self, slug: &str) -> Result<()> {
        self.delete(&format!("/api/media-types/{}", encode(slug)))
            .map(drop)
    }

    fn serving(&self, slug: &str, provider: &str) -> String {
        let (slug, provider) = (encode(slug), encode(provider));
        format!("/api/media-types/{slug}/providers/{provider}")
    }

    /// O provedor passa a servir o tipo do mesmo jeito que já serve o outro.
    pub fn serve(&self, slug: &str, provider: &str, like: &str) -> Result<MediaType> {
        let request = self
            .agent
            .put(format!("{}{}", self.origin, self.serving(slug, provider)));
        read(self.send(request, json!({ "copyFrom": like }))?)
    }

    pub fn stop_serving(&self, slug: &str, provider: &str) -> Result<MediaType> {
        read(self.delete(&self.serving(slug, provider))?)
    }

    pub fn visibility(&self) -> Result<Visibility> {
        self.get("/api/preferences/media-types")
    }

    /// A fonte que a pessoa prefere em cada tipo.
    pub fn search_sources(&self) -> Result<BTreeMap<String, String>> {
        let SearchSources { sources } = self.get("/api/preferences/search-sources")?;
        Ok(sources)
    }

    pub fn set_search_source(&self, media_type: &str, provider: &str) -> Result<()> {
        let path = format!("/api/preferences/search-sources/{}", encode(media_type));
        let request = self.agent.put(format!("{}{path}", self.origin));
        self.send(request, json!({ "provider": provider }))?;
        Ok(())
    }

    /// Guarda quais tipos esta pessoa não quer ver.
    pub fn hide_types(&self, hidden: Vec<String>) -> Result<Visibility> {
        let request = self
            .agent
            .put(format!("{}/api/preferences/media-types", self.origin));
        read(self.send(request, Visibility { hidden })?)
    }

    /// A versão do servidor.
    pub fn version(&self) -> Result<String> {
        let Meta { version } = self.get("/api/meta")?;
        Ok(version)
    }

    /// A porta em que o servidor deste app atende.
    pub fn port(&self) -> &str {
        self.origin.rsplit(':').next().unwrap_or_default()
    }

    pub fn network(&self) -> Result<Network> {
        self.get("/api/network")
    }

    /// Deixa outros aparelhos chegarem ao servidor, a partir da próxima vez que ele subir.
    pub fn allow_remote(&self, allow: bool) -> Result<Network> {
        let request = self.agent.put(format!("{}/api/network", self.origin));
        read(self.send(request, json!({ "allowRemote": allow }))?)
    }

    pub fn updates(&self) -> Result<Updates> {
        self.get("/api/updates")
    }

    /// Pergunta agora se saiu versão nova.
    pub fn check_updates(&self) -> Result<Updates> {
        read(self.post("/api/updates/check", ())?)
    }

    /// Liga ou desliga a pergunta de todo dia.
    pub fn set_update_check(&self, enabled: bool) -> Result<Updates> {
        let request = self.agent.put(format!("{}/api/updates/check", self.origin));
        read(self.send(request, json!({ "enabled": enabled }))?)
    }

    /// Começa a baixar o instalador da versão nova.
    pub fn download_update(&self) -> Result<Updates> {
        read(self.post("/api/updates/download", ())?)
    }

    /// Aplica o instalador que acabou de baixar. O app fecha logo depois.
    pub fn install_update(&self) -> Result<()> {
        self.post("/api/updates/install", ())?;
        Ok(())
    }

    pub fn storage(&self) -> Result<Storage> {
        self.get("/api/storage")
    }

    /// Esvazia um dos caches, e diz quantos bytes saíram.
    pub fn clear_cache(&self, cache: Cache) -> Result<i64> {
        #[derive(serde::Deserialize)]
        struct Freed {
            bytes: i64,
        }
        let path = match cache {
            Cache::Answers => "/api/storage/provider-cache",
            Cache::Art => "/api/storage/art-cache",
        };
        let Cleared::<Freed> { cleared } = read(self.delete(path)?)?;
        Ok(cleared.bytes)
    }

    /// A biblioteca num arquivo.
    pub fn export(&self) -> Result<Download> {
        self.download("/api/export/entries.csv")
    }

    /// Todos os arquivos do log, num só.
    pub fn log_files(&self) -> Result<Download> {
        self.download("/api/logs/download")
    }

    fn download(&self, path: &str) -> Result<Download> {
        let mut response = self.fetch(path, [])?;
        let name = response
            .headers()
            .get(header::CONTENT_DISPOSITION)
            .and_then(|value| value.to_str().ok()?.split('"').nth(1))
            .ok_or_else(|| anyhow!("the server did not name the file"))?
            .to_owned();
        // O teto do `ureq` é de 10 MB, e o log passa disso.
        let body = response.body_mut().with_config().limit(u64::MAX);
        Ok((name, body.read_to_vec()?))
    }

    /// As linhas mais novas do log, só as de antes ou só as de depois de um instante.
    pub fn logs(&self, filter: LogFilter, slice: Slice) -> Result<LogPage> {
        let level = ("level", filter.as_str());
        let path = "/api/logs";
        read(match slice {
            Slice::Newest => self.fetch(path, [level]),
            Slice::Before(at) => self.fetch(path, [level, ("before", &at.to_string())]),
            Slice::After(at) => self.fetch(path, [level, ("after", &at.to_string())]),
        }?)
    }

    pub fn import_status(&self) -> Result<ImportStatus> {
        self.get("/api/import/status")
    }

    pub fn import_csv(&self, content: Vec<u8>, mode: ImportMode) -> Result<()> {
        let request = self.agent.post(format!("{}/api/import/csv", self.origin));
        accepted(
            request
                .query("mode", mode.as_str())
                .header(header::COOKIE, self.session.cookie())
                .content_type("text/csv")
                .send(content)?,
        )?;
        Ok(())
    }

    /// Traz a lista pública de alguém num serviço.
    pub fn import_profile(&self, source: &str, username: &str, mode: ImportMode) -> Result<()> {
        let path = format!("/api/import/{source}?mode={}", mode.as_str());
        self.post(&path, json!({ "username": username }))?;
        Ok(())
    }

    /// Pede para parar. O que já entrou fica.
    pub fn stop_job(&self, id: i64) -> Result<()> {
        self.post(&format!("/api/import/{id}/cancel"), ())?;
        Ok(())
    }

    /// O trabalho caiu, e a pessoa já viu.
    pub fn dismiss_job(&self, id: i64) -> Result<()> {
        self.post(&format!("/api/import/{id}/dismiss"), ())?;
        Ok(())
    }

    pub fn clear_import_history(&self) -> Result<()> {
        self.delete("/api/import/history")?;
        Ok(())
    }

    /// Busca a arte e o detalhe que faltam.
    pub fn fill_missing(&self) -> Result<()> {
        self.post("/api/entries/fill", ())?;
        Ok(())
    }

    /// Relê a biblioteca inteira nos provedores.
    pub fn refresh_library(&self) -> Result<()> {
        self.post("/api/entries/refresh", ())?;
        Ok(())
    }

    pub fn unread(&self) -> Result<Unread> {
        self.get("/api/notifications/unread-count")
    }

    /// As que ainda estão no painel.
    pub fn recent_notifications(&self) -> Result<Notifications> {
        read(self.fetch("/api/notifications", [("limit", "20")])?)
    }

    /// Todas, com as dispensadas, de uma página em diante.
    pub fn notifications(
        &self,
        audience: Option<Audience>,
        after: Option<i64>,
    ) -> Result<Notifications> {
        let after = after.map(|id| id.to_string()).unwrap_or_default();
        let audience = audience.map(word).unwrap_or_default();
        let query = [
            ("include", "all"),
            ("audience", &audience),
            ("cursor", &after),
        ];
        read(self.fetch("/api/notifications", query)?)
    }

    pub fn mark_read(&self, ids: &[i64]) -> Result<Unread> {
        read(self.post("/api/notifications/read", json!({ "ids": ids }))?)
    }

    pub fn dismiss(&self, id: i64) -> Result<()> {
        self.post(&format!("/api/notifications/{id}/dismiss"), ())
            .map(drop)
    }

    pub fn entries(&self, filters: &Filters, sort: Sort) -> Result<Vec<Entry>> {
        read(self.fetch(
            "/api/entries",
            [
                ("q", filters.search.trim()),
                ("mediaType", filters.media_type.as_deref().unwrap_or("")),
                ("status", &filters.status.map(word).unwrap_or_default()),
                ("sort", &word(sort)),
            ],
        )?)
    }

    pub fn entry(&self, id: i64) -> Result<Entry> {
        self.get(&format!("/api/entries/{id}"))
    }

    pub fn history(&self, id: i64) -> Result<History> {
        self.get(&format!("/api/entries/{id}/history"))
    }

    /// O que o provedor diz da obra. Pode levar segundos.
    pub fn details(&self, source: &Source) -> Result<Details> {
        read(self.fetch(&source.details(), [("type", source.media_type())])?)
    }

    pub fn add_entry(&self, entry: Value) -> Result<Entry> {
        read(self.post("/api/entries", entry)?)
    }

    pub fn add_progress(&self, id: i64, delta: i64) -> Result<Entry> {
        let path = format!("/api/entries/{id}/progress");
        read(self.post(&path, json!({ "delta": delta }))?)
    }

    pub fn set_status(&self, id: i64, status: Status) -> Result<Entry> {
        self.edit(id, json!({ "status": status }))
    }

    pub fn edit(&self, id: i64, changes: Value) -> Result<Entry> {
        read(self.patch(&format!("/api/entries/{id}"), changes)?)
    }

    pub fn links(&self, id: i64) -> Result<Vec<Link>> {
        self.get(&format!("/api/entries/{id}/links"))
    }

    pub fn link(&self, id: i64, provider: &str, external_id: &str) -> Result<()> {
        let link = json!({ "provider": provider, "externalId": external_id });
        self.post(&format!("/api/entries/{id}/links"), link)?;
        Ok(())
    }

    /// Só o vínculo sai: o que a pessoa registrou fica.
    pub fn unlink(&self, id: i64, provider: &str) -> Result<()> {
        self.delete(&format!("/api/entries/{id}/links/{}", encode(provider)))
            .map(drop)
    }

    /// De qual dos vínculos a obra fala.
    pub fn set_source(&self, id: i64, provider: &str) -> Result<Vec<Link>> {
        let path = format!("/api/entries/{id}/links/{}/primary", encode(provider));
        let request = self.agent.put(format!("{}{path}", self.origin));
        read(self.send(request, ())?)
    }

    pub fn providers(&self) -> Result<Vec<ProviderName>> {
        self.get("/api/providers")
    }

    /// Os mesmos, com o que cada um precisa e o que já tem.
    pub fn provider_settings(&self) -> Result<Vec<Provider>> {
        self.get("/api/providers")
    }

    /// O que não vai fica como estava. Credencial vazia é apagada.
    pub fn configure_provider(&self, slug: &str, changes: Value) -> Result<Provider> {
        read(self.patch(&format!("/api/providers/{}", encode(slug)), changes)?)
    }

    /// Pergunta ao provedor se estas credenciais servem, sem guardá-las.
    pub fn test_provider(&self, slug: &str, credentials: Value) -> Result<Probed> {
        let path = format!("/api/providers/{}/test", encode(slug));
        read(self.post(&path, json!({ "credentials": credentials }))?)
    }

    pub fn search(&self, media_type: &str, term: &str, provider: &str) -> Result<Results> {
        let query = [("type", media_type), ("q", term), ("provider", provider)];
        let mut response = self.ask("/api/search", query)?;
        if response.status() == StatusCode::SERVICE_UNAVAILABLE {
            return Err(Failure::Unsearchable(response.body_mut().read_json()?));
        }
        read(response)
    }

    pub fn widgets(&self) -> Result<Vec<Widget>> {
        self.get("/api/home-widgets")
    }

    pub fn add_widget(&self, widget: Value) -> Result<Widget> {
        read(self.post("/api/home-widgets", widget)?)
    }

    pub fn change_widget(&self, id: i64, change: Value) -> Result<Widget> {
        read(self.patch(&format!("/api/home-widgets/{id}"), change)?)
    }

    pub fn arrange_widgets(&self, widgets: Vec<Value>) -> Result<()> {
        self.patch("/api/home-widgets/layout", json!({ "widgets": widgets }))?;
        Ok(())
    }

    pub fn remove_widget(&self, id: i64) -> Result<()> {
        self.delete(&format!("/api/home-widgets/{id}")).map(drop)
    }

    pub fn widget_entries(&self, id: i64) -> Result<Vec<Entry>> {
        self.get(&format!("/api/home-widgets/{id}/entries"))
    }

    /// Põe uma obra logo depois de outra num widget, ou no começo dele.
    pub fn place_in_widget(&self, widget: i64, id: i64, after: Option<i64>) -> Result<()> {
        let path = format!("/api/home-widgets/{widget}/entries/{id}");
        self.patch(&path, json!({ "after": after }))?;
        Ok(())
    }

    pub fn piles(&self) -> Result<Vec<Pile>> {
        self.get("/api/piles")
    }

    /// As pilhas com o que a tela delas desenha.
    pub fn pile_tiles(&self, search: &str, sort: PileSort) -> Result<Vec<PileWithDetails>> {
        let query = [("q", search), ("sort", &word(sort))];
        read(self.fetch("/api/piles", query)?)
    }

    pub fn pile(&self, id: i64) -> Result<PileWithDetails> {
        self.get(&format!("/api/piles/{id}"))
    }

    /// Na ordem em que a pessoa as pôs.
    pub fn pile_entries(&self, id: i64) -> Result<Vec<Entry>> {
        self.get(&format!("/api/piles/{id}/entries"))
    }

    pub fn edit_pile(&self, id: i64, changes: Value) -> Result<PileWithDetails> {
        read(self.patch(&format!("/api/piles/{id}"), changes)?)
    }

    pub fn set_pile_cover(&self, id: i64, image: &[u8], kind: &str) -> Result<PileWithDetails> {
        let request = self
            .agent
            .put(format!("{}/api/piles/{id}/cover", self.origin));
        read(
            request
                .header(header::COOKIE, self.session.cookie())
                .header(header::CONTENT_TYPE, kind)
                .send(image)?,
        )
    }

    pub fn remove_pile_cover(&self, id: i64) -> Result<PileWithDetails> {
        read(self.delete(&format!("/api/piles/{id}/cover"))?)
    }

    pub fn remove_pile(&self, id: i64) -> Result<()> {
        self.delete(&format!("/api/piles/{id}")).map(drop)
    }

    pub fn piles_of(&self, entry: i64) -> Result<Vec<Pile>> {
        self.get(&format!("/api/entries/{entry}/piles"))
    }

    pub fn create_pile(&self, name: &str) -> Result<Pile> {
        read(self.post("/api/piles", json!({ "name": name }))?)
    }

    pub fn set_in_pile(&self, entry: i64, pile: i64, member: bool) -> Result<()> {
        let path = format!("/api/piles/{pile}/entries");
        if member {
            self.post(&path, json!({ "entryId": entry }))?;
            Ok(())
        } else {
            self.delete(&format!("{path}/{entry}")).map(drop)
        }
    }

    /// Põe uma obra logo depois de outra numa pilha, ou no começo dela.
    pub fn place_in_pile(&self, pile: i64, id: i64, after: Option<i64>) -> Result<()> {
        let path = format!("/api/piles/{pile}/entries/{id}");
        self.patch(&path, json!({ "after": after }))?;
        Ok(())
    }

    /// Relê a obra no provedor: o total, a capa e o que a tela dela mostra.
    pub fn refresh(&self, id: i64) -> Result<Entry> {
        self.post(&format!("/api/entries/{id}/refresh"), ())?;
        self.entry(id)
    }

    /// Apaga a biblioteca inteira, e diz quantas obras saíram.
    pub fn remove_all(&self) -> Result<i64> {
        #[derive(serde::Deserialize)]
        struct Removed {
            deleted: i64,
        }
        let Removed { deleted } = read(self.delete("/api/entries")?)?;
        Ok(deleted)
    }

    pub fn remove(&self, id: i64) -> Result<()> {
        self.delete(&format!("/api/entries/{id}")).map(drop)
    }

    /// As partes da obra. Sem grupo, a lista inteira.
    pub fn units(&self, source: &Source, group: Option<i64>) -> Result<Vec<Unit>> {
        let group = group.map(|group| group.to_string()).unwrap_or_default();
        let query = [("group", group.as_str()), ("type", source.media_type())];
        let units: Units = read(self.fetch(&(source.path() + "/units"), query)?)?;
        Ok(units.units)
    }

    /// Uma imagem do servidor, ou o endereço inteiro de uma do provedor.
    pub fn art(&self, path: &str) -> Result<Vec<u8>> {
        if is_web(path) {
            return Ok(self.outside.get(path).call()?.body_mut().read_to_vec()?);
        }
        Ok(self.fetch(path, [])?.body_mut().read_to_vec()?)
    }
}

/// Um valor do contrato como ele vai na URL.
fn word(value: impl Serialize) -> String {
    match json!(value) {
        Value::String(word) => word,
        other => other.to_string(),
    }
}

fn accepted(mut response: Response<ureq::Body>) -> Result<Response<ureq::Body>> {
    #[derive(serde::Deserialize)]
    struct Unavailable {
        reason: Reason,
    }
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct InUse {
        entry_count: i64,
    }
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    if status == StatusCode::SERVICE_UNAVAILABLE
        && let Ok(Unavailable { reason }) = response.body_mut().read_json()
    {
        return Err(Failure::Unavailable(reason));
    }
    if status == StatusCode::CONFLICT
        && let Ok(InUse { entry_count }) = response.body_mut().read_json()
    {
        return Err(Failure::InUse(entry_count));
    }
    Err(Failure::Refused(status.as_u16()))
}

fn read<T: DeserializeOwned>(response: Response<ureq::Body>) -> Result<T> {
    Ok(accepted(response)?.body_mut().read_json()?)
}

/// A sessão, guardada ao lado do banco para o app abrir já logado.
struct Session {
    path: PathBuf,
    cookie: Mutex<Option<String>>,
}

impl Session {
    fn open(path: PathBuf) -> Self {
        let cookie = std::fs::read_to_string(&path).ok();
        Self {
            path,
            cookie: Mutex::new(cookie),
        }
    }

    fn cookie(&self) -> String {
        let cookie = self.cookie.lock().unwrap_or_else(PoisonError::into_inner);
        cookie.clone().unwrap_or_default()
    }

    fn set(&self, cookie: Option<String>) {
        *self.cookie.lock().unwrap_or_else(PoisonError::into_inner) = cookie;
    }

    fn keep(&self, cookie: &str) -> std::io::Result<()> {
        self.set(Some(cookie.to_owned()));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        // Quem lê este arquivo entra na conta.
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(&self.path)?.write_all(cookie.as_bytes())
    }

    fn forget(&self) -> std::io::Result<()> {
        self.set(None);
        match std::fs::remove_file(&self.path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

/// Endereço que se pode entregar ao navegador.
pub fn is_web(url: &str) -> bool {
    ["https://", "http://"]
        .iter()
        .any(|scheme| url.starts_with(scheme))
}
