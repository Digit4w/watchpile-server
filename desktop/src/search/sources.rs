//! Quem responde a busca de cada tipo: a fonte que a pessoa escolheu para ele, a que o
//! admin pôs como padrão, ou a primeira por slug. A ordem é a do servidor.
use crate::client::{Client, Result};
use std::collections::BTreeMap;
use watchpile_server::api::{MediaType, ProviderName};

#[derive(Default)]
pub struct Sources {
    /// Por slug.
    providers: Vec<ProviderName>,
    /// Tipo → a fonte que a pessoa prefere nele.
    preferred: BTreeMap<String, String>,
}

impl Sources {
    pub fn load(client: &Client) -> Result<Self> {
        let mut providers = client.providers()?;
        providers.sort_by(|a, b| a.slug.cmp(&b.slug));
        Ok(Self {
            providers,
            preferred: client.search_sources()?,
        })
    }

    pub fn prefer(&mut self, media_type: &str, provider: &str) {
        self.preferred
            .insert(media_type.to_owned(), provider.to_owned());
    }

    pub fn serving(&self, info: &MediaType) -> Vec<&ProviderName> {
        let providers = self.providers.iter();
        providers
            .filter(|provider| info.providers.contains(&provider.slug))
            .collect()
    }

    pub fn current(&self, info: &MediaType) -> Option<&ProviderName> {
        let serving = self.serving(info);
        [
            self.preferred.get(&info.slug),
            info.effective_provider.as_ref(),
        ]
        .into_iter()
        .flatten()
        .find_map(|slug| serving.iter().find(|provider| provider.slug == *slug))
        .or(serving.first())
        .copied()
    }

    /// Em que tipo a tela abre: o da última vez, se ainda há onde procurar nele, ou o
    /// primeiro em que há.
    pub fn opening(&self, types: &[MediaType], remembered: Option<&str>) -> Option<String> {
        let served = |info: &&MediaType| self.current(info).is_some();
        types
            .iter()
            .filter(served)
            .find(|info| Some(info.slug.as_str()) == remembered)
            .or_else(|| types.iter().find(served))
            .or(types.first())
            .map(|info| info.slug.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::Sources;
    use serde_json::json;
    use watchpile_server::api::{MediaType, ProviderName};

    fn media_type(slug: &str, providers: &[&str], effective: Option<&str>) -> MediaType {
        serde_json::from_value(json!({
            "slug": slug, "icon": "tv", "countsProgress": true, "tracksTime": false,
            "providers": providers, "effectiveProvider": effective, "entryCount": 0,
            "name": slug, "plural": slug, "progressUnit": null, "names": {},
        }))
        .unwrap()
    }

    fn sources(preferred: &[(&str, &str)]) -> Sources {
        let name = |slug: &str| ProviderName {
            slug: slug.to_owned(),
            name: slug.to_uppercase(),
        };
        let mut sources = Sources {
            providers: ["anilist", "kitsu", "mal"].map(name).into(),
            ..Sources::default()
        };
        for (media_type, provider) in preferred {
            sources.prefer(media_type, provider);
        }
        sources
    }

    #[test]
    fn follows_the_preference_then_the_default_then_the_slug() {
        let current = |preferred: &[(&str, &str)], effective| {
            let anime = media_type("anime", &["mal", "kitsu", "anilist"], effective);
            sources(preferred).current(&anime).unwrap().slug.clone()
        };
        assert_eq!(current(&[("anime", "kitsu")], Some("mal")), "kitsu");
        // De outro tipo, ou de quem não serve mais este.
        assert_eq!(current(&[("manga", "kitsu")], Some("mal")), "mal");
        assert_eq!(current(&[("anime", "gone")], Some("mal")), "mal");
        assert_eq!(current(&[], None), "anilist");
    }

    #[test]
    fn opens_where_there_is_somewhere_to_search() {
        let types = [
            media_type("game", &[], None),
            media_type("anime", &["mal"], None),
            media_type("manga", &["mal"], None),
        ];
        let opening = |remembered| sources(&[]).opening(&types, remembered).unwrap();
        assert_eq!(opening(None), "anime");
        assert_eq!(opening(Some("manga")), "manga");
        assert_eq!(opening(Some("game")), "anime");
        assert_eq!(opening(Some("gone")), "anime");
        // Sem fonte nenhuma, a tela ainda precisa de um tipo do qual falar.
        let alone = sources(&[]).opening(&types[..1], None);
        assert_eq!(alone.as_deref(), Some("game"));
    }
}
