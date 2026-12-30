//! Generate `src/definitions/epsg.bin` from the WKT2 files of the EPSG Dataset.
//!
//! Run from the repository root, with the dataset's WKT export unpacked in
//! `data-raw/`:
//!
//! ```sh
//! cargo run -p generate-definitions --release
//! ```
//!
//! The format of the file is documented in `src/definitions/store.rs`.

use std::collections::HashMap;
use std::fs;
use std::num::NonZeroU64;
use std::path::Path;

// The reader of the crate itself, to check the generated file with.
#[path = "../../src/definitions/store.rs"]
mod store;

use store::{EPSG_ID, INLINE, QUOTED, RAW, SHARED, Store, TAG_BITS};

const INPUT_DIR: &str = "data-raw/EPSG-v13_113-WKT";
const OUTPUT: &str = "src/definitions/epsg.bin";

fn main() {
    let wkt_dir = Path::new(INPUT_DIR);

    // Collect all EPSG-CRS-*.wkt files
    let mut files: Vec<_> = fs::read_dir(wkt_dir)
        .unwrap_or_else(|e| panic!("Failed to read {}: {e}", wkt_dir.display()))
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            if name.starts_with("EPSG-CRS-") && name.ends_with(".wkt") {
                Some(name)
            } else {
                None
            }
        })
        .collect();
    files.sort();

    println!("Found {} CRS files", files.len());

    // Keep the CRS files this crate can parse, as (code, wkt) pairs.
    let mut entries: Vec<(i32, String)> = Vec::new();
    let mut skipped = 0u32;

    for filename in &files {
        let path = wkt_dir.join(filename);
        let wkt = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("Failed to read {}: {e}", path.display()));
        let wkt = wkt.trim().to_string();

        if let Err(e) = epsg_utils::parse_wkt2(&wkt) {
            eprintln!("  WARN: skipping {} (parse error: {e})", filename);
            skipped += 1;
            continue;
        }

        let code: i32 = filename
            .strip_prefix("EPSG-CRS-")
            .and_then(|s| s.strip_suffix(".wkt"))
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(|| panic!("Cannot extract EPSG code from {filename}"));

        entries.push((code, wkt));
    }

    // The store keeps the codes ascending, as differences.
    entries.sort_by_key(|(code, _)| *code);
    assert!(
        entries.windows(2).all(|pair| pair[0].0 < pair[1].0)
            && entries.first().is_none_or(|(code, _)| *code >= 0),
        "EPSG codes must be unique and not negative"
    );

    let (data, stats) = encode(&entries);
    // Zopfli writes an ordinary DEFLATE stream, about 6% smaller than flate2's
    // best. More iterations than this do not make it smaller.
    let options = zopfli::Options {
        iteration_count: NonZeroU64::new(5).unwrap(),
        ..Default::default()
    };
    let mut deflated = Vec::new();
    zopfli::compress(options, zopfli::Format::Deflate, &data[..], &mut deflated).unwrap();

    // The reader must give back every definition byte for byte.
    let store = Store::new(&deflated);
    let codes: Vec<i32> = entries.iter().map(|(code, _)| *code).collect();
    assert_eq!(store.codes(), codes, "the store lists other codes");
    for (code, wkt) in &entries {
        assert_eq!(
            store.wkt2(*code).as_ref(),
            Some(wkt),
            "EPSG:{code} does not come back unchanged"
        );
    }

    fs::write(OUTPUT, &deflated).unwrap();

    let text: usize = entries.iter().map(|(_, wkt)| wkt.len()).sum();
    println!("{skipped} files skipped");
    println!(
        "Generated {OUTPUT}: {} definitions, {text} bytes of WKT2 -> {} bytes in the store \
         ({} atoms, {} shared nodes, {} nodes written in place) -> {} bytes deflated",
        entries.len(),
        data.len(),
        stats.atoms,
        stats.shared,
        stats.inline,
        deflated.len(),
    );
}

// ---------------------------------------------------------------------------
// WKT2 as a generic tree
// ---------------------------------------------------------------------------

/// An argument of a WKT2 node.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Arg {
    /// A child node, as its index in [`Tree::nodes`].
    Node(usize),
    /// The content of a quoted string.
    Quoted(String),
    /// A number or an enumeration value, as written.
    Raw(String),
    /// `ID["EPSG",code]`, by far the most common node.
    EpsgId(u32),
}

/// A WKT2 node: `KEYWORD[arg,arg,...]`.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Node {
    keyword: String,
    args: Vec<Arg>,
}

/// All definitions as one set of distinct nodes.
#[derive(Default)]
struct Tree {
    /// Every distinct node. Children come before their parents.
    nodes: Vec<Node>,
    ids: HashMap<Node, usize>,
}

impl Tree {
    /// Add a WKT2 string and return the index of its root node.
    ///
    /// # Panics
    ///
    /// Panics on anything but `KEYWORD[...]` nodes, quoted strings and bare
    /// tokens separated by commas, without whitespace in between. The store
    /// can only give back text of this form unchanged.
    fn add(&mut self, wkt: &str) -> usize {
        let mut rest = wkt;
        let root = self.parse_arg(&mut rest);
        assert!(rest.is_empty(), "text after the root node: {rest}");
        match root {
            Arg::Node(id) => id,
            _ => panic!("not a WKT2 node: {wkt}"),
        }
    }

    fn parse_arg(&mut self, rest: &mut &str) -> Arg {
        if let Some(after_quote) = rest.strip_prefix('"') {
            let (content, after) = after_quote.split_once('"').expect("unterminated string");
            *rest = after;
            return Arg::Quoted(content.to_string());
        }

        let end = rest.find([',', '[', ']']).unwrap_or(rest.len());
        let (token, after) = rest.split_at(end);
        assert!(
            !token.is_empty() && !token.contains(char::is_whitespace),
            "unexpected text: {rest}"
        );
        *rest = after;
        let Some(after_bracket) = rest.strip_prefix('[') else {
            return Arg::Raw(token.to_string());
        };
        *rest = after_bracket;

        let mut args = Vec::new();
        loop {
            if let Some(after) = rest.strip_prefix(']') {
                *rest = after;
                break;
            }
            if !args.is_empty() {
                *rest = rest.strip_prefix(',').expect("a comma between arguments");
            }
            args.push(self.parse_arg(rest));
        }

        if token == "ID"
            && let [Arg::Quoted(authority), Arg::Raw(code)] = args.as_slice()
            && authority == "EPSG"
            && let Ok(number) = code.parse::<u32>()
            // The reader writes the number back; `007` would not survive.
            && number.to_string() == *code
        {
            return Arg::EpsgId(number);
        }

        let node = Node {
            keyword: token.to_string(),
            args,
        };
        let next_id = self.nodes.len();
        let id = *self.ids.entry(node.clone()).or_insert(next_id);
        if id == next_id {
            self.nodes.push(node);
        }
        Arg::Node(id)
    }
}

// ---------------------------------------------------------------------------
// Encoding
// ---------------------------------------------------------------------------

struct Stats {
    atoms: usize,
    shared: usize,
    inline: usize,
}

/// Keys sorted so that the most used come first (and get the shortest
/// varints). Keys that are used equally often are sorted, which keeps the
/// output reproducible and, for atoms, puts similar text side by side: that
/// compresses about 2% better than the order of first use.
fn by_use<K: Ord>(uses: impl Iterator<Item = (usize, K)>) -> Vec<K> {
    let mut uses: Vec<_> = uses.collect();
    uses.sort_by(|(a_uses, a), (b_uses, b)| b_uses.cmp(a_uses).then_with(|| a.cmp(b)));
    uses.into_iter().map(|(_, key)| key).collect()
}

/// Encode the definitions (sorted by code) as an uncompressed store.
fn encode(entries: &[(i32, String)]) -> (Vec<u8>, Stats) {
    let mut tree = Tree::default();
    let roots: Vec<usize> = entries.iter().map(|(_, wkt)| tree.add(wkt)).collect();

    // A node that is used more than once gets its own record. Each distinct
    // node is written once, so its arguments are counted once.
    let mut node_uses = vec![0usize; tree.nodes.len()];
    let mut atom_uses: HashMap<&str, usize> = HashMap::new();
    for node in &tree.nodes {
        *atom_uses.entry(&node.keyword).or_default() += 1;
        for arg in &node.args {
            match arg {
                Arg::Node(id) => node_uses[*id] += 1,
                Arg::Quoted(text) | Arg::Raw(text) => *atom_uses.entry(text).or_default() += 1,
                Arg::EpsgId(_) => {}
            }
        }
    }
    let shared: Vec<usize> = by_use(node_uses.into_iter().zip(0..).filter(|(uses, _)| *uses > 1));
    let atoms = by_use(atom_uses.into_iter().map(|(text, uses)| (uses, text)));

    let encoder = Encoder {
        tree: &tree,
        shared_index: shared.iter().copied().zip(0..).collect(),
        atom_index: atoms.iter().copied().zip(0..).collect(),
    };
    let records: Vec<Vec<u8>> = (shared.iter().chain(&roots))
        .map(|id| {
            let node = &tree.nodes[*id];
            let mut record = Vec::new();
            write_varint(&mut record, encoder.atom_index[node.keyword.as_str()]);
            encoder.write_args(&mut record, node);
            record
        })
        .collect();

    let mut out = Vec::new();
    write_varint(&mut out, entries.len());
    write_varint(&mut out, atoms.len());
    write_varint(&mut out, shared.len());
    let mut previous = 0;
    for (code, _) in entries {
        write_varint(&mut out, (code - previous) as usize);
        previous = *code;
    }
    for atom in &atoms {
        write_varint(&mut out, atom.len());
    }
    for record in &records {
        write_varint(&mut out, record.len());
    }
    out.extend(atoms.iter().flat_map(|atom| atom.bytes()));
    out.extend(records.iter().flatten());

    let stats = Stats {
        atoms: atoms.len(),
        shared: shared.len(),
        inline: tree.nodes.len() - shared.len() - roots.len(),
    };
    (out, stats)
}

struct Encoder<'a> {
    tree: &'a Tree,
    /// Index in [`Tree::nodes`] -> index of its record.
    shared_index: HashMap<usize, usize>,
    atom_index: HashMap<&'a str, usize>,
}

impl Encoder<'_> {
    /// Write `arg_count` and the arguments of `node`.
    fn write_args(&self, out: &mut Vec<u8>, node: &Node) {
        write_varint(out, node.args.len());
        for arg in &node.args {
            match arg {
                Arg::Node(id) => match self.shared_index.get(id) {
                    Some(record) => write_arg(out, *record, SHARED),
                    None => {
                        let child = &self.tree.nodes[*id];
                        write_arg(out, self.atom_index[child.keyword.as_str()], INLINE);
                        self.write_args(out, child);
                    }
                },
                Arg::Quoted(text) => write_arg(out, self.atom_index[text.as_str()], QUOTED),
                Arg::Raw(text) => write_arg(out, self.atom_index[text.as_str()], RAW),
                Arg::EpsgId(code) => write_arg(out, *code as usize, EPSG_ID),
            }
        }
    }
}

fn write_arg(out: &mut Vec<u8>, value: usize, tag: usize) {
    write_varint(out, value << TAG_BITS | tag);
}

/// Write one LEB128 varint.
fn write_varint(out: &mut Vec<u8>, mut value: usize) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}
