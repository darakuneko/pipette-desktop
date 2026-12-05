// SPDX-License-Identifier: GPL-2.0-or-later
//! The operation guide (docs/OPERATION-GUIDE.md and .ja.md), built into the
//! binary and split at its `##` and `###` headings into sections, each the
//! resource `pipette://guide/{en|ja}/{slug}`; `pipette://guide/{lang}/index`
//! lists them. The text before the first `##` heading is the section
//! `introduction`. A deeper heading stays inside its section.
//!
//! An English slug comes from its heading's ASCII letters and digits. The
//! two guides have the same headings in the same order, so a Japanese
//! section takes the slug of the English one at its position, and the same
//! slug names the same section in both languages.

use std::sync::OnceLock;

const EN: &str = include_str!("../../../../docs/OPERATION-GUIDE.md");
const JA: &str = include_str!("../../../../docs/OPERATION-GUIDE.ja.md");

pub const LANGS: [&str; 2] = ["en", "ja"];
const PREFIX: &str = "pipette://guide/";

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub slug: String,
    pub title: String,
    pub text: String,
}

/// The sections of `lang`'s guide.
pub fn sections(lang: &str) -> &'static [Section] {
    static GUIDES: OnceLock<[Vec<Section>; 2]> = OnceLock::new();
    let [en, ja] = GUIDES.get_or_init(|| {
        let en = split(EN);
        let mut ja = split(JA);
        name_like(&mut ja, &en);
        [en, ja]
    });
    if lang == "ja" { ja } else { en }
}

pub fn uri(lang: &str, slug: &str) -> String {
    format!("{PREFIX}{lang}/{slug}")
}

/// The text of a guide resource: a section, or a language's index.
pub fn read(uri: &str) -> Option<String> {
    let (lang, slug) = uri.strip_prefix(PREFIX)?.split_once('/')?;
    if !LANGS.contains(&lang) {
        return None;
    }
    if slug == "index" {
        return Some(index(lang));
    }
    sections(lang).iter().find(|section| section.slug == slug).map(|section| section.text.clone())
}

fn index(lang: &str) -> String {
    let mut text = String::from("# Pipette operation guide: sections\n\n");
    for section in sections(lang) {
        text.push_str(&format!("- [{}]({})\n", section.title, uri(lang, &section.slug)));
    }
    text
}

/// Splits `markdown` at its `##` and `###` headings outside code blocks.
pub fn split(markdown: &str) -> Vec<Section> {
    let mut sections =
        vec![Section { slug: "introduction".into(), title: "Introduction".into(), text: String::new() }];
    let mut in_code = false;
    for line in markdown.lines() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
        }
        let heading =
            (!in_code).then(|| line.strip_prefix("### ").or_else(|| line.strip_prefix("## "))).flatten();
        if let Some(title) = heading {
            let title = title.trim().to_owned();
            sections.push(Section { slug: slug(&title), title, text: String::new() });
        }
        let text = &mut sections.last_mut().expect("the introduction").text;
        text.push_str(line);
        text.push('\n');
    }
    if sections[0].text.trim().is_empty() {
        sections.remove(0);
    }
    dedupe(&mut sections);
    sections
}

/// Lowercase ASCII letters and digits of `title`, the runs between them
/// joined by `-`; `section` when there are none.
fn slug(title: &str) -> String {
    let words: Vec<String> = title
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    if words.is_empty() { "section".into() } else { words.join("-") }
}

/// Appends `-2`, `-3`, … to a slug used before or to `index`, which names
/// a language's list of sections.
fn dedupe(sections: &mut [Section]) {
    let mut seen = std::collections::HashSet::from(["index".to_owned()]);
    for section in sections {
        let base = section.slug.clone();
        let mut n = 1;
        while !seen.insert(section.slug.clone()) {
            n += 1;
            section.slug = format!("{base}-{n}");
        }
    }
}

/// Gives `ja` the slugs of `en` by position when they have as many
/// sections; otherwise `ja` keeps its own (which the tests reject).
fn name_like(ja: &mut [Section], en: &[Section]) {
    if ja.len() == en.len() {
        for (ja, en) in ja.iter_mut().zip(en) {
            ja.slug.clone_from(&en.slug);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guide_splits_at_its_second_and_third_level_headings_outside_code() {
        let sections = split(
            "# Title\nintro\n## 1. One\na\n#### Deep\nb\n```\n## not a heading\n```\n### 1.1 Sub Part\nc\n## 1. One\n",
        );
        let slugs: Vec<&str> = sections.iter().map(|s| s.slug.as_str()).collect();
        assert_eq!(slugs, ["introduction", "1-one", "1-1-sub-part", "1-one-2"]);
        let index = split("## Index\na\n");
        assert_eq!(index[0].slug, "index-2");
        assert_eq!(sections[1].text, "## 1. One\na\n#### Deep\nb\n```\n## not a heading\n```\n");
        assert_eq!(sections[2].title, "1.1 Sub Part");
    }

    #[test]
    fn the_guides_have_matching_sections() {
        let (en, ja) = (sections("en"), sections("ja"));
        assert_eq!(en.len(), ja.len(), "the English and Japanese guides have different headings");
        for (en, ja) in en.iter().zip(ja) {
            // The section number, when there is one, is the same.
            let number = |title: &str| {
                title
                    .split(' ')
                    .next()
                    .filter(|w| w.starts_with(|c: char| c.is_ascii_digit()))
                    .map(str::to_owned)
            };
            assert_eq!(number(&en.title), number(&ja.title), "{} / {}", en.title, ja.title);
            assert_eq!(en.slug, ja.slug);
        }
    }

    #[test]
    fn the_slugs_are_stable() {
        let en = sections("en");
        let slugs: Vec<&str> = en.iter().map(|s| s.slug.as_str()).collect();
        for expected in [
            "introduction",
            "table-of-contents",
            "1-device-connection",
            "1-1-device-selection-screen",
            "2-2-changing-keys",
        ] {
            assert!(slugs.contains(&expected), "{expected} missing from {slugs:?}");
        }
        assert_eq!(slugs.len(), slugs.iter().collect::<std::collections::HashSet<_>>().len());
    }

    #[test]
    fn a_resource_reads_back_by_its_uri() {
        let section = &sections("ja")[3];
        assert_eq!(read(&uri("ja", &section.slug)), Some(section.text.clone()));
        assert!(
            read("pipette://guide/en/index")
                .is_some_and(|text| text.contains("pipette://guide/en/1-device-connection"))
        );
        assert_eq!(read("pipette://guide/fr/index"), None);
        assert_eq!(read("pipette://guide/en/no-such-section"), None);
    }
}
