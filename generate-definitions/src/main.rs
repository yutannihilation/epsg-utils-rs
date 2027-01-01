//! Generate the embedded files from the EPSG Dataset:
//!
//! - `src/definitions/epsg.bin`, the CRS definitions, from the WKT2 files
//! - `src/datum_shifts/datum_shifts.bin`, the transformations to WGS 84, from the
//!   PostgreSQL scripts. The WKT2 files do not have their areas.
//!
//! Download both from <https://epsg.org/download-dataset.html>, in the same
//! version, and unpack them to [`WKT_DIR`] and [`SQL_DIR`]. Then run this from the
//! repository root:
//!
//! ```sh
//! cargo run -p generate-definitions --release
//! ```
//!
//! The formats are documented in `src/definitions/store.rs` and
//! `src/datum_shifts/table.rs`.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

// The reader of the crate itself, to check the generated file with.
#[path = "../../src/definitions/store.rs"]
mod store;

mod datum_shifts;
mod deflate;
mod sql;

use deflate::deflate;
use epsg_utils::crs::{AuthorityId, Crs, Datum};
use store::{
    ATOM_END, EPSG_ID, INLINE, NEXT_QUOTED, NEXT_RAW, OWN_ID, QUOTED, RAW, SHARED, Store, TAG_BITS,
};

const WKT_DIR: &str = "data-raw/EPSG-v13_113-WKT";
const SQL_DIR: &str = "data-raw/EPSG-v13_113-PostgreSQL";
const OUTPUT: &str = "src/definitions/epsg.bin";

fn main() {
    let wkt_dir = Path::new(WKT_DIR);
    let sql_dir = Path::new(SQL_DIR);
    for dir in [wkt_dir, sql_dir] {
        assert!(
            dir.is_dir(),
            "{} is missing. Unpack the download from epsg.org there.",
            dir.display()
        );
    }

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
    // The datum of each, by the code of the CRS.
    let mut datums: HashMap<i32, i32> = HashMap::new();
    let mut skipped = 0u32;

    for filename in &files {
        let path = wkt_dir.join(filename);
        let wkt = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("Failed to read {}: {e}", path.display()));
        let wkt = wkt.trim().to_string();

        let crs = match epsg_utils::parse_wkt2(&wkt) {
            Ok(crs) => crs,
            Err(e) => {
                eprintln!("  WARN: skipping {} (parse error: {e})", filename);
                skipped += 1;
                continue;
            }
        };

        let code: i32 = filename
            .strip_prefix("EPSG-CRS-")
            .and_then(|s| s.strip_suffix(".wkt"))
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(|| panic!("Cannot extract EPSG code from {filename}"));

        if let Some(datum) = geodetic_datum_code(&crs) {
            datums.insert(code, datum);
        }
        entries.push((code, wkt));
    }

    // The store keeps the codes ascending, as differences.
    entries.sort_by_key(|(code, _)| *code);
    assert!(
        entries.is_sorted_by(|a, b| a.0 < b.0)
            && entries.first().is_none_or(|(code, _)| *code >= 0),
        "EPSG codes must be unique and not negative"
    );

    // Before anything is written, so that the files cannot get out of step.
    let shifts = datum_shifts::read(sql_dir, &datums);

    let data = encode(&entries);
    let deflated = deflate(&data, 5);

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
         -> {} bytes deflated",
        entries.len(),
        data.len(),
        deflated.len(),
    );

    datum_shifts::write(&shifts);
}

/// The EPSG code of the datum of a geographic or geocentric CRS.
fn geodetic_datum_code(crs: &Crs) -> Option<i32> {
    let datum = match crs {
        Crs::GeogCrs(crs) => &crs.datum,
        Crs::GeodCrs(crs) => &crs.datum,
        _ => return None,
    };
    let identifiers = match datum {
        Datum::ReferenceFrame(frame) => &frame.identifiers,
        Datum::Ensemble(ensemble) => &ensemble.identifiers,
    };
    identifiers
        .iter()
        .find_map(|id| match id.authority_unique_id {
            AuthorityId::Number(code) if id.authority_name == "EPSG" => Some(code as i32),
            _ => None,
        })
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

/// Keys sorted so that the most used come first (and get the shortest
/// varints). Keys that are used equally often are sorted, which keeps the
/// output reproducible.
fn by_use<K: Ord>(uses: impl Iterator<Item = (usize, K)>) -> Vec<K> {
    let mut uses: Vec<_> = uses.collect();
    uses.sort_by(|(a_uses, a), (b_uses, b)| b_uses.cmp(a_uses).then_with(|| a.cmp(b)));
    uses.into_iter().map(|(_, key)| key).collect()
}

/// Encode the definitions (sorted by code) as an uncompressed store.
fn encode(entries: &[(i32, String)]) -> Vec<u8> {
    let mut tree = Tree::default();
    let roots: Vec<usize> = entries.iter().map(|(_, wkt)| tree.add(wkt)).collect();

    // Each distinct node is written once, so its arguments are counted once.
    let mut node_uses = vec![0usize; tree.nodes.len()];
    let mut atom_uses: HashMap<&str, usize> = HashMap::new();
    let mut keywords: HashSet<&str> = HashSet::new();
    for node in &tree.nodes {
        keywords.insert(&node.keyword);
        *atom_uses.entry(&node.keyword).or_default() += 1;
        for arg in &node.args {
            match arg {
                Arg::Node(id) => node_uses[*id] += 1,
                Arg::Quoted(text) | Arg::Raw(text) => *atom_uses.entry(text).or_default() += 1,
                Arg::EpsgId(_) => {}
            }
        }
    }
    // A node that is used more than once gets its own record. Every root has
    // one anyway, after those.
    let is_root: HashSet<usize> = roots.iter().copied().collect();
    let shared: Vec<usize> = by_use(
        (node_uses.into_iter().zip(0..)).filter(|(uses, id)| *uses > 1 && !is_root.contains(id)),
    );
    // A keyword is always referred to by index, even if it is used once.
    let indexed = by_use(
        (atom_uses.into_iter())
            .filter(|(text, uses)| *uses > 1 || keywords.contains(text))
            .map(|(text, uses)| (uses, text)),
    );

    let mut encoder = Encoder {
        tree: &tree,
        record_index: (shared.iter().chain(&roots).copied().zip(0..)).collect(),
        atom_index: indexed.iter().copied().zip(0..).collect(),
        used_once: Vec::new(),
        records: Vec::new(),
    };
    for id in &shared {
        encoder.write_record(*id, None);
    }
    for ((code, _), root) in entries.iter().zip(&roots) {
        encoder.write_record(*root, Some(*code as u32));
    }

    let mut atoms = Vec::new();
    for atom in indexed.iter().chain(&encoder.used_once) {
        assert!(!atom.as_bytes().contains(&ATOM_END), "{atom:?}");
        atoms.extend(atom.bytes());
        atoms.push(ATOM_END);
    }

    let mut out = Vec::new();
    write_varint(&mut out, entries.len());
    write_varint(&mut out, indexed.len());
    write_varint(&mut out, shared.len());
    write_varint(&mut out, atoms.len());
    let mut previous = 0;
    for (code, _) in entries {
        write_varint(&mut out, (code - previous) as usize);
        previous = *code;
    }
    out.extend(atoms);
    out.extend(&encoder.records);

    println!(
        "{} indexed atoms, {} atoms used once, {} shared nodes, {} nodes written in place",
        indexed.len(),
        encoder.used_once.len(),
        shared.len(),
        tree.nodes.len() - shared.len() - roots.len(),
    );
    out
}

struct Encoder<'a> {
    tree: &'a Tree,
    /// Index in [`Tree::nodes`] -> index of its record, for the nodes that
    /// have one.
    record_index: HashMap<usize, usize>,
    /// The atoms that are referred to by index.
    atom_index: HashMap<&'a str, usize>,
    /// The other atoms, in the order in which they were written.
    used_once: Vec<&'a str>,
    /// The node records written so far.
    records: Vec<u8>,
}

impl<'a> Encoder<'a> {
    /// Write the record of a node. `own_code` is the EPSG code of the
    /// definition, if the node is its root.
    fn write_record(&mut self, id: usize, own_code: Option<u32>) {
        let node = &self.tree.nodes[id];
        write_varint(&mut self.records, self.atom_index[node.keyword.as_str()]);
        self.write_args(node, own_code);
    }

    /// Write `arg_count` and the arguments of `node`.
    fn write_args(&mut self, node: &'a Node, own_code: Option<u32>) {
        let tree = self.tree;
        write_varint(&mut self.records, node.args.len());
        for arg in &node.args {
            match arg {
                Arg::Node(id) => match self.record_index.get(id) {
                    Some(record) => write_arg(&mut self.records, *record, SHARED),
                    None => {
                        let child = &tree.nodes[*id];
                        let keyword = self.atom_index[child.keyword.as_str()];
                        write_arg(&mut self.records, keyword, INLINE);
                        self.write_args(child, own_code);
                    }
                },
                Arg::Quoted(text) => self.write_atom(text, QUOTED, NEXT_QUOTED),
                Arg::Raw(text) => self.write_atom(text, RAW, NEXT_RAW),
                Arg::EpsgId(code) if own_code == Some(*code) => {
                    write_arg(&mut self.records, 0, OWN_ID)
                }
                Arg::EpsgId(code) => write_arg(&mut self.records, *code as usize, EPSG_ID),
            }
        }
    }

    /// Write an atom by its index, or as the next atom that is used once.
    fn write_atom(&mut self, text: &'a str, indexed: usize, next: usize) {
        match self.atom_index.get(text) {
            Some(index) => write_arg(&mut self.records, *index, indexed),
            None => {
                self.used_once.push(text);
                write_arg(&mut self.records, 0, next);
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
