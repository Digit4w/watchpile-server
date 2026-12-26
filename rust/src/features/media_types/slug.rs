use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// O endereço do tipo, tirado do nome dele. Não muda nunca depois de criado.
fn slugify(name: &str) -> String {
    let plain: String = name
        .nfd()
        .filter(|letter| !is_combining_mark(*letter))
        .collect();
    let slug = plain
        .to_lowercase()
        .split(|letter: char| !letter.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    // Um nome todo em japonês não deixa letra nenhuma.
    if slug.is_empty() { "type".into() } else { slug }
}

pub fn unique_slug(name: &str, taken: &[String]) -> String {
    let base = slugify(name);
    let is_free = |slug: &String| !taken.contains(slug);
    std::iter::once(base.clone())
        .chain((2..).map(|n| format!("{base}-{n}")))
        .find(is_free)
        .expect("there is always another number")
}

#[cfg(test)]
mod tests {
    use super::unique_slug;

    #[test]
    fn turns_a_name_into_an_address() {
        for (name, slug) in [
            ("Light Novel", "light-novel"),
            ("  Ação & Aventura! ", "acao-aventura"),
            ("漫画", "type"),
            ("4K", "4k"),
        ] {
            assert_eq!(unique_slug(name, &[]), slug);
        }
    }

    #[test]
    fn numbers_the_ones_already_taken() {
        let taken = ["podcast".to_owned(), "podcast-2".to_owned()];
        assert_eq!(unique_slug("Podcast", &taken), "podcast-3");
    }
}
