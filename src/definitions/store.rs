//! Reader for the deduplicated store of EPSG definitions.
//!
//! The EPSG definitions repeat the same subtrees over and over: the same few
//! dozen `ELLIPSOID`, `LENGTHUNIT` and `CS` nodes appear in thousands of them.
//! The store keeps each distinct piece once and rebuilds the WKT2 text of a
//! CRS on lookup.
//!
//! This file is also compiled into `generate-definitions`, which uses it to
//! check the file it writes. It must depend on nothing but `std` and `flate2`.
//!
//! # Format
//!
//! The file is one raw DEFLATE stream. Inflated, it is a sequence of LEB128
//! varints followed by two byte sections:
//!
//! ```text
//! code_count
//! atom_count
//! shared_count
//! codes         code_count varints: the first EPSG code, then the difference
//!               of each code from the previous one (codes are ascending)
//! atom lengths  atom_count varints: the byte length of each atom
//! node lengths  (shared_count + code_count) varints: the byte length of
//!               each node record
//! atoms         the atoms, concatenated (UTF-8)
//! nodes         the node records, concatenated: the shared nodes, then one
//!               root node per EPSG code, in the order of the codes
//! ```
//!
//! An *atom* is a piece of text: a keyword (`PROJCRS`), the content of a
//! quoted string, a number or an enumeration value (`north`), exactly as it is
//! written in WKT2. Numbers are kept as text so that they come back unchanged
//! (`1972.0` stays `1972.0`).
//!
//! A *node record* is the WKT2 node `KEYWORD[arg,arg,...]`:
//!
//! ```text
//! keyword   varint: the atom of the keyword
//! arg_count varint
//! args      arg_count arguments
//! ```
//!
//! An argument is a varint whose low 3 bits are a tag ([`TAG_BITS`]) and whose
//! remaining bits are a value:
//!
//! | Tag           | Value               | Written as                         |
//! |---------------|---------------------|------------------------------------|
//! | [`SHARED`]    | index of a node     | that node record                   |
//! | [`QUOTED`]    | index of an atom    | `"atom"`                           |
//! | [`RAW`]       | index of an atom    | `atom`                             |
//! | [`EPSG_ID`]   | an EPSG code        | `ID["EPSG",code]`                  |
//! | [`INLINE`]    | atom of the keyword | a node; `arg_count` and its `args` |
//! |               |                     | follow in place                    |
//!
//! A node that is used only once is written [`INLINE`] in its parent. A node
//! that is used more than once gets a record of its own and is referred to as
//! [`SHARED`].

use std::fmt::Write as _;
use std::io::Read as _;

use flate2::read::DeflateDecoder;

/// Number of low bits of an argument that hold its tag.
pub(crate) const TAG_BITS: u32 = 3;
/// Argument tag: a node that has its own record.
pub(crate) const SHARED: usize = 0;
/// Argument tag: an atom written in double quotes.
pub(crate) const QUOTED: usize = 1;
/// Argument tag: an atom written as is.
pub(crate) const RAW: usize = 2;
/// Argument tag: `ID["EPSG",code]`.
pub(crate) const EPSG_ID: usize = 3;
/// Argument tag: a node written in place.
pub(crate) const INLINE: usize = 4;

/// The inflated store, indexed for lookup.
pub(crate) struct Store {
    /// The EPSG codes, ascending.
    codes: Vec<i32>,
    /// All atoms, concatenated.
    atoms: String,
    /// Where each atom starts in `atoms`, plus the end of the last one.
    atom_starts: Vec<u32>,
    /// All node records, concatenated.
    nodes: Vec<u8>,
    /// Where each node record starts in `nodes`, plus the end of the last one.
    node_starts: Vec<u32>,
    /// Number of shared nodes. The root of `codes[i]` is node
    /// `shared_count + i`.
    shared_count: usize,
}

impl Store {
    /// Inflate and index a store.
    ///
    /// # Panics
    ///
    /// Panics if `deflated` is not a store that `generate-definitions` wrote.
    /// It is only ever called with the embedded file.
    pub(crate) fn new(deflated: &[u8]) -> Self {
        // The store inflates to about 3.5 times its size.
        let mut data = Vec::with_capacity(deflated.len() * 4);
        DeflateDecoder::new(deflated)
            .read_to_end(&mut data)
            .expect("the store is a DEFLATE stream");

        let mut reader = Reader::new(&data);
        let code_count = reader.varint();
        let atom_count = reader.varint();
        let shared_count = reader.varint();

        let mut code = 0;
        let codes = (0..code_count)
            .map(|_| {
                code += reader.varint() as i32;
                code
            })
            .collect();
        let atom_starts = reader.starts(atom_count);
        let node_starts = reader.starts(shared_count + code_count);

        let atoms_start = reader.pos;
        let nodes_start = atoms_start + *atom_starts.last().expect("never empty") as usize;
        let nodes = data.split_off(nodes_start);
        data.drain(..atoms_start);
        data.shrink_to_fit();
        let atoms = String::from_utf8(data).expect("atoms are UTF-8");

        Store {
            codes,
            atoms,
            atom_starts,
            nodes,
            node_starts,
            shared_count,
        }
    }

    /// Every EPSG code in the store, in ascending order.
    // Only the tests and `generate-definitions` use it.
    #[allow(dead_code)]
    pub(crate) fn codes(&self) -> &[i32] {
        &self.codes
    }

    /// Build the WKT2 text of an EPSG code, or `None` if it is not in the
    /// store.
    pub(crate) fn wkt2(&self, code: i32) -> Option<String> {
        let index = self.codes.binary_search(&code).ok()?;
        // Enough for 95% of the definitions without growing; most are about
        // 1 KB.
        let mut wkt = String::with_capacity(1536);
        self.write_record(&mut wkt, self.shared_count + index);
        Some(wkt)
    }

    /// Write the node that has its own record at `index`.
    fn write_record(&self, out: &mut String, index: usize) {
        let mut reader = Reader::new(&self.nodes[self.node_starts[index] as usize..]);
        let keyword = reader.varint();
        self.write_node(out, &mut reader, keyword);
    }

    /// Write a node whose `arg_count` is next in `reader`.
    fn write_node(&self, out: &mut String, reader: &mut Reader, keyword: usize) {
        out.push_str(self.atom(keyword));
        out.push('[');
        for i in 0..reader.varint() {
            if i > 0 {
                out.push(',');
            }
            let arg = reader.varint();
            let value = arg >> TAG_BITS;
            match arg & ((1 << TAG_BITS) - 1) {
                SHARED => self.write_record(out, value),
                QUOTED => {
                    out.push('"');
                    out.push_str(self.atom(value));
                    out.push('"');
                }
                RAW => out.push_str(self.atom(value)),
                EPSG_ID => {
                    out.push_str("ID[\"EPSG\",");
                    write!(out, "{value}").expect("writing to a String");
                    out.push(']');
                }
                INLINE => self.write_node(out, reader, value),
                tag => panic!("unknown argument tag {tag}"),
            }
        }
        out.push(']');
    }

    fn atom(&self, index: usize) -> &str {
        let start = self.atom_starts[index] as usize;
        let end = self.atom_starts[index + 1] as usize;
        &self.atoms[start..end]
    }
}

/// A cursor over varints.
struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Reader { data, pos: 0 }
    }

    /// Read one LEB128 varint.
    fn varint(&mut self) -> usize {
        let mut value = 0;
        let mut shift = 0;
        loop {
            let byte = self.data[self.pos];
            self.pos += 1;
            value |= usize::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return value;
            }
            shift += 7;
        }
    }

    /// Read `count` lengths and return where each item starts, plus the end
    /// of the last one.
    fn starts(&mut self, count: usize) -> Vec<u32> {
        let mut starts = Vec::with_capacity(count + 1);
        let mut start = 0;
        starts.push(start);
        for _ in 0..count {
            start += self.varint() as u32;
            starts.push(start);
        }
        starts
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use flate2::Compression;
    use flate2::write::DeflateEncoder;

    use super::*;

    fn deflate(data: &[u8]) -> Vec<u8> {
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    /// A hand-written store with two codes that uses every argument tag.
    ///
    /// All values are below 128, so every varint is one byte; the multi-byte
    /// case is covered by `varint_spans_bytes`.
    fn tiny_store() -> Store {
        let atoms = ["GEOGCRS", "CS", "AXIS", "north", "2", "a b", "", "é"];
        let atom = |text| atoms.iter().position(|atom| *atom == text).unwrap() as u8;
        let arg = |value: u8, tag: usize| value << TAG_BITS | tag as u8;

        let nodes: [&[u8]; 3] = [
            // Shared node 0: AXIS["a b",north]
            &[
                atom("AXIS"),
                2,
                arg(atom("a b"), QUOTED),
                arg(atom("north"), RAW),
            ],
            // Root of 10: GEOGCRS["é",CS[2,AXIS[...]],AXIS[...],ID["EPSG",10]]
            &[
                atom("GEOGCRS"),
                4,
                arg(atom("é"), QUOTED),
                arg(atom("CS"), INLINE),
                2,
                arg(atom("2"), RAW),
                arg(0, SHARED),
                arg(0, SHARED),
                arg(10, EPSG_ID),
            ],
            // Root of 12: GEOGCRS["",CS[]]
            &[
                atom("GEOGCRS"),
                2,
                arg(atom(""), QUOTED),
                arg(atom("CS"), INLINE),
                0,
            ],
        ];

        let mut data = vec![2, atoms.len() as u8, 1];
        data.extend([10, 2]); // codes 10 and 12
        data.extend(atoms.iter().map(|atom| atom.len() as u8));
        data.extend(nodes.iter().map(|node| node.len() as u8));
        data.extend(atoms.concat().bytes());
        data.extend(nodes.concat());
        Store::new(&deflate(&data))
    }

    #[test]
    fn writes_every_kind_of_argument() {
        let store = tiny_store();
        assert_eq!(store.codes(), [10, 12]);
        assert_eq!(
            store.wkt2(10).unwrap(),
            r#"GEOGCRS["é",CS[2,AXIS["a b",north]],AXIS["a b",north],ID["EPSG",10]]"#
        );
        assert_eq!(store.wkt2(12).unwrap(), r#"GEOGCRS["",CS[]]"#);
    }

    #[test]
    fn unknown_codes() {
        let store = tiny_store();
        for code in [i32::MIN, -1, 0, 9, 11, 13, i32::MAX] {
            assert_eq!(store.wkt2(code), None, "{code}");
        }
    }

    #[test]
    fn varint_spans_bytes() {
        let mut reader = Reader::new(&[0x00, 0x7f, 0x80, 0x01, 0xe5, 0x8e, 0x26]);
        assert_eq!(reader.varint(), 0);
        assert_eq!(reader.varint(), 127);
        assert_eq!(reader.varint(), 128);
        assert_eq!(reader.varint(), 624_485);
        assert_eq!(reader.pos, 7);
    }
}
