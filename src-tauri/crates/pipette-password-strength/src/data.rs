// SPDX-License-Identifier: GPL-2.0-or-later
//! The word lists, the keyboard graphs and the character substitutions, read
//! once. scripts/port-goldens/pipette-password-strength.ts writes data/ from
//! the packages the app's checker uses.

use std::collections::HashMap;
use std::sync::LazyLock;

use pipette_js_json::Value;

const DICTIONARIES: &[u8] = include_bytes!("../data/dictionaries.zz");
const GRAPHS: &str = include_str!("../data/adjacency-graphs.json");

/// The lists of words that follow each other, by the start of their names.
const WORD_SEQUENCES: [&str; 14] = [
    "cardinalNumbers",
    "ordinalNumbers",
    "daysOfWeek",
    "months",
    "seasons",
    "timePeriods",
    "rainbowColors",
    "directions",
    "intermediateDirections",
    "sizeProgression",
    "militaryAlphabet",
    "planets",
    "zodiacSigns",
    "chineseZodiac",
];

/// The characters each letter is often replaced with (zxcvbn-ts's l33t table).
const SUBSTITUTIONS: [(u8, &[&str]); 22] = [
    (b'a', &["4", "@"]),
    (b'b', &["8"]),
    (b'c', &["(", "{", "[", "<"]),
    (b'd', &["6", "|)"]),
    (b'e', &["3"]),
    (b'f', &["#"]),
    (b'g', &["6", "9", "&"]),
    (b'h', &["#", "|-|"]),
    (b'i', &["1", "!", "|"]),
    (b'k', &["<", "|<"]),
    (b'l', &["!", "1", "|", "7"]),
    (b'm', &["^^", "nn", "2n", r"/\\/\\"]),
    (b'n', &["//"]),
    (b'o', &["0", "()"]),
    (b'q', &["9"]),
    (b'u', &["|_|"]),
    (b's', &["$", "5"]),
    (b't', &["+", "7"]),
    (b'v', &["<", ">", "/"]),
    (b'w', &["^/", "uu", "vv", "2u", "2v", r"\\/\\/"]),
    (b'x', &["%", "><"]),
    (b'z', &["2"]),
];

/// A word's place in one list.
#[derive(Clone, Copy)]
pub struct Entry {
    pub list: u8,
    /// From 1 for the most common.
    pub rank: u32,
}

pub struct List {
    pub name: String,
    pub word_sequence: bool,
    /// Its longest word, in UTF-16 units.
    pub longest: usize,
}

pub struct Graph {
    pub name: String,
    /// For each key, its neighbours by direction: the plain and the shifted
    /// character.
    pub keys: HashMap<u16, Vec<Option<Vec<u16>>>>,
    pub average_degree: f64,
}

/// One step of the substitutions, by the next character.
#[derive(Default)]
pub struct Node {
    pub children: HashMap<u16, Node>,
    /// The letters the characters up to here stand for.
    pub letters: Vec<u16>,
}

pub struct Data {
    /// The lists in the order they are read.
    pub lists: Vec<List>,
    /// Each word's places, in the lists' order.
    pub words: HashMap<Box<[u16]>, Vec<Entry>>,
    /// The longest word of any list.
    pub longest: usize,
    pub graphs: Vec<Graph>,
    pub substitutions: Node,
}

static DATA: LazyLock<Data> = LazyLock::new(|| {
    let text = miniz_oxide::inflate::decompress_to_vec_zlib(DICTIONARIES)
        .expect("data/dictionaries.zz is a recorded zlib stream");
    let text = String::from_utf8(text).expect("data/dictionaries.zz holds text");
    let graphs = pipette_js_json::parse(GRAPHS).expect("data/adjacency-graphs.json is recorded JSON");
    build(&text, &graphs)
});

pub fn data() -> &'static Data {
    &DATA
}

fn build(text: &str, graphs: &Value) -> Data {
    let mut lists: Vec<List> = Vec::new();
    let mut words: HashMap<Box<[u16]>, Vec<Entry>> = HashMap::with_capacity(200_000);
    let mut rank = 0;
    for line in text.split('\n') {
        if let Some(name) = line.strip_prefix('\t') {
            let word_sequence = WORD_SEQUENCES.iter().any(|start| {
                name == *start || name.strip_prefix(start).is_some_and(|rest| rest.starts_with('-'))
            });
            lists.push(List { name: name.to_owned(), word_sequence, longest: 0 });
            rank = 0;
            continue;
        }
        let Some(list) = lists.len().checked_sub(1) else { continue };
        rank += 1;
        let word: Box<[u16]> = line.encode_utf16().collect();
        lists[list].longest = lists[list].longest.max(word.len());
        let list = u8::try_from(list).unwrap_or(u8::MAX);
        let entries = words.entry(word).or_default();
        // A word listed twice takes its later place.
        match entries.iter_mut().find(|entry| entry.list == list) {
            Some(entry) => entry.rank = rank,
            None => entries.push(Entry { list, rank }),
        }
    }
    let longest = lists.iter().map(|list| list.longest).max().unwrap_or(0);
    Data { lists, words, longest, graphs: read_graphs(graphs), substitutions: substitutions() }
}

fn read_graphs(graphs: &Value) -> Vec<Graph> {
    let Some(graphs) = graphs.as_object() else { return Vec::new() };
    graphs
        .iter()
        .filter_map(|(name, keys)| {
            let keys: HashMap<u16, Vec<Option<Vec<u16>>>> = keys
                .as_object()?
                .iter()
                .filter_map(|(key, neighbours)| {
                    let Value::Array(neighbours) = neighbours else { return None };
                    let neighbours = neighbours
                        .iter()
                        .map(|keys| keys.as_str().map(|keys| keys.encode_utf16().collect()))
                        .collect();
                    Some((key.utf16_units().first().copied()?, neighbours))
                })
                .collect();
            let neighbours: usize =
                keys.values().map(|around| around.iter().filter(|key| key.is_some()).count()).sum();
            let average_degree = neighbours as f64 / keys.len() as f64;
            Some(Graph { name: name.to_string_lossy().into_owned(), keys, average_degree })
        })
        .collect()
}

fn substitutions() -> Node {
    let mut root = Node::default();
    for (letter, substitutes) in SUBSTITUTIONS {
        for substitute in substitutes {
            let mut node = &mut root;
            for unit in substitute.encode_utf16() {
                node = node.children.entry(unit).or_default();
            }
            node.letters.push(u16::from(letter));
        }
    }
    root
}
