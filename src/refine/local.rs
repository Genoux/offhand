use super::{Cleanup, Style};
use std::collections::HashMap;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

fn fold(word: &str) -> String {
    word.nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

fn spellings(terms: &[String]) -> HashMap<String, Option<&str>> {
    let mut names = HashMap::new();
    for term in terms {
        let term = term.trim();
        if term.chars().count() < 4 || !term.chars().all(|c| c.is_alphabetic() || c == ' ') {
            continue;
        }
        let mut add = |key| {
            let entry = names.entry(key).or_insert(Some(term));
            if *entry != Some(term) {
                *entry = None;
            }
        };
        add(fold(term));
        // A capital inside a name supplies a word boundary. Joining arbitrary
        // pairs would also turn “a part” into “apart”.
        let mut split = String::new();
        let mut lower = false;
        for c in term.chars() {
            if lower && c.is_uppercase() {
                split.push(' ');
            }
            split.push(c);
            lower = c.is_lowercase();
        }
        if split != term {
            add(fold(&split));
        }
    }
    names
}

pub(super) fn vocabulary(text: &str, terms: &[String]) -> String {
    if terms.is_empty() {
        return text.to_owned();
    }
    let names = spellings(terms);
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        if end == 0 {
            let n = rest.chars().next().unwrap().len_utf8();
            out.push_str(&rest[..n]);
            rest = &rest[n..];
            continue;
        }
        let token = &rest[..end];
        let word = token.trim_start_matches(['(', '«', '“', '"']);
        let word = match word.split_once(['’', '\'']) {
            Some(("d" | "D" | "l" | "L", rest)) => rest,
            _ => word,
        };
        let start = token.len() - word.len();
        let mut best = None;
        let mut offset = end;
        for _ in 0..4 {
            let candidate = rest[start..offset]
                .trim_end_matches(['.', ',', '!', '?', ':', ';', ')', '»', '”', '"']);
            let key = fold(candidate);
            if let Some(Some(name)) = names.get(&key) {
                // Preserve a different existing accent and avoid capitalizing
                // ordinary words like “will” just because Will is a contact.
                let distinct = name.chars().skip(1).any(char::is_uppercase) || !name.is_ascii();
                if (candidate.is_ascii()
                    || candidate.to_lowercase().nfc().eq(name.to_lowercase().nfc()))
                    && (distinct || candidate.starts_with(char::is_uppercase))
                    && name.chars().any(char::is_uppercase)
                {
                    best = Some((start + candidate.len(), *name));
                }
            }
            let Some(next) = rest[offset..].strip_prefix(' ') else {
                break;
            };
            offset += 1 + next.find(char::is_whitespace).unwrap_or(next.len());
        }
        if let Some((count, name)) = best {
            out.push_str(&token[..start]);
            out.push_str(name);
            rest = &rest[count..];
        } else {
            out.push_str(token);
            rest = &rest[end..];
        }
    }
    out
}

pub(crate) fn offline(raw: &str, style: &Style) -> String {
    if style.level != Cleanup::Light || raw.contains(['\n', '\r', '/', '@', '_', '`', '=', '\\']) {
        return raw.to_owned();
    }
    if raw
        .split_whitespace()
        .any(|s| s.trim_end_matches('.').contains('.'))
        || raw
            .chars()
            .any(|c| c.is_alphabetic() && (c as u32) > 0x024f)
        || super::language(raw)
            .is_some_and(|lang| !matches!(lang, whatlang::Lang::Eng | whatlang::Lang::Fra))
    {
        return raw.to_owned();
    }
    let mut text = raw.trim();
    if text
        .split_whitespace()
        .next()
        .is_some_and(|s| s.eq_ignore_ascii_case("um"))
        && text
            .split_whitespace()
            .nth(1)
            .is_some_and(|s| s.starts_with(char::is_numeric))
    {
        return raw.to_owned();
    }
    while let Some((first, more)) = text.split_once(char::is_whitespace) {
        if !matches!(
            first.trim_end_matches(',').to_ascii_lowercase().as_str(),
            "um" | "uh" | "uhm" | "euh"
        ) || first.chars().all(char::is_uppercase)
        {
            break;
        }
        text = more.trim_start();
    }
    if text.is_empty() || super::is_only_filler(text) {
        return raw.to_owned();
    }
    let mut edited = vocabulary(text, &style.vocabulary);
    let mut chars = edited.chars();
    let first = chars.next().unwrap();
    if first.is_lowercase()
        && !chars
            .clone()
            .take_while(|c| c.is_alphabetic())
            .any(char::is_uppercase)
    {
        edited = first.to_uppercase().chain(chars).collect();
    }
    if edited.ends_with(char::is_alphabetic) && edited.split_whitespace().count() >= 3 {
        let lower = edited.to_lowercase();
        if super::opens_question(&edited)
            || lower.starts_with("est-ce que ")
            || lower.starts_with("où est ")
        {
            edited.push('?');
        } else {
            edited.push('.');
        }
    }
    edited
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style() -> Style {
        Style::new(Cleanup::Light).with_vocabulary(
            ["PipeWire", "GitHub", "Montréal", "Élodie", "Will", "iPhone"]
                .map(String::from)
                .to_vec(),
        )
    }

    #[test]
    fn restores_listed_spellings_across_languages_without_guessing() {
        let terms = &style().vocabulary;
        assert_eq!(
            vocabulary("Elodie, test pipe wire à Montreal avec github!", terms),
            "Élodie, test PipeWire à Montréal avec GitHub!"
        );
        assert_eq!(
            vocabulary("L’iphone d'Elodie.", terms),
            "L’iPhone d'Élodie."
        );
        let untouched = "I will check github.com, mygithub, pipe, wire, github_user and Montrèal.";
        assert_eq!(vocabulary(untouched, terms), untouched);
        assert_eq!(
            vocabulary("Jose.", &["José".into(), "Jose".into()]),
            "Jose."
        );
        assert_eq!(
            vocabulary(
                "Meet at new york city.",
                &["New York".into(), "New York City".into()]
            ),
            "Meet at New York City."
        );
    }

    #[test]
    fn offline_is_conservative_and_only_for_polish() {
        let mut style = style();
        for (raw, expected) in [
            ("Um, uh send this to elodie", "Send this to Élodie."),
            ("euh où est mon iphone", "Où est mon iPhone?"),
            ("um why is it broken", "Why is it broken?"),
            ("I really really like it!", "I really really like it!"),
            ("uh, you know what I mean?", "You know what I mean?"),
            ("iPhone works for me", "iPhone works for me."),
            ("hello@example.com", "hello@example.com"),
            ("echo foo_bar", "echo foo_bar"),
            ("um uh", "um uh"),
            ("Um 9 Uhr", "Um 9 Uhr"),
            ("open example.com", "open example.com"),
            ("你好 朋友 今天", "你好 朋友 今天"),
        ] {
            assert_eq!(offline(raw, &style), expected);
        }
        for level in [Cleanup::None, Cleanup::Prompt] {
            style.level = level;
            assert_eq!(offline("um i use github", &style), "um i use github");
        }
    }
}
