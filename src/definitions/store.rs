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
//! indexed_count
//! shared_count
//! atoms_length  the byte length of the atoms section
//! codes         code_count varints: the first EPSG code, then the difference
//!               of each code from the previous one (codes are ascending)
//! atoms         the atoms (UTF-8), each followed by a line feed: first the
//!               indexed_count atoms that node records refer to by index,
//!               then the atoms that are used once
//! nodes         the node records, concatenated: the shared nodes, then one
//!               root node per EPSG code, in the order of the codes
//! ```
//!
//! An *atom* is a piece of text: a keyword (`PROJCRS`), the content of a
//! quoted string, a number or an enumeration value (`north`), exactly as it is
//! written in WKT2. Numbers are kept as text so that they come back unchanged
//! (`1972.0` stays `1972.0`).
//!
//! Most atoms (names, above all) are used by a single argument. Such an
//! argument does not name its atom: it takes the next one of the atoms that
//! are used once, which are stored in the order in which the node records
//! reach them.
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
//! | Tag             | Value               | Written as                       |
//! |-----------------|---------------------|----------------------------------|
//! | [`SHARED`]      | index of a node     | that node record                 |
//! | [`QUOTED`]      | index of an atom    | `"atom"`                         |
//! | [`RAW`]         | index of an atom    | `atom`                           |
//! | [`EPSG_ID`]     | an EPSG code        | `ID["EPSG",code]`                |
//! | [`INLINE`]      | atom of the keyword | a node; `arg_count` and its      |
//! |                 |                     | `args` follow in place           |
//! | [`NEXT_QUOTED`] | 0                   | `"atom"`, the next atom that is  |
//! |                 |                     | used once                        |
//! | [`NEXT_RAW`]    | 0                   | `atom`, the next atom that is    |
//! |                 |                     | used once                        |
//! | [`OWN_ID`]      | 0                   | `ID["EPSG",code]` with the code  |
//! |                 |                     | of the root node it is in        |
//!
//! A node that is used only once is written [`INLINE`] in its parent. A node
//! that is used more than once gets a record of its own and is referred to as
//! [`SHARED`]; so is a root node that is part of another definition (a
//! `VERTCRS` in a `COMPOUNDCRS`). [`OWN_ID`] only appears in the records of
//! root nodes.
//!
//! Neither the atoms nor the node records come with a table of their
//! positions: [`Store::new`] finds them by reading both sections once.

use std::fmt::Write as _;
use std::io::Read as _;

use flate2::read::DeflateDecoder;

/// Number of low bits of an argument that hold its tag.
pub(crate) const TAG_BITS: u32 = 3;
const TAG_MASK: usize = (1 << TAG_BITS) - 1;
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
/// Argument tag: the next atom that is used once, written in double quotes.
pub(crate) const NEXT_QUOTED: usize = 5;
/// Argument tag: the next atom that is used once, written as is.
pub(crate) const NEXT_RAW: usize = 6;
/// Argument tag: `ID["EPSG",code]` with the code of the root node it is in.
pub(crate) const OWN_ID: usize = 7;

/// What follows each atom in the store. No atom contains it.
pub(crate) const ATOM_END: u8 = b'\n';

/// The inflated store, indexed for lookup.
pub(crate) struct Store {
    /// The EPSG codes, ascending.
    codes: Vec<i32>,
    /// All atoms, each followed by [`ATOM_END`].
    atoms: String,
    /// Where each atom starts in `atoms`, plus the end of `atoms`.
    atom_starts: Vec<u32>,
    /// All node records, concatenated.
    nodes: Vec<u8>,
    /// Where to start reading each node record.
    records: Vec<Cursor>,
    /// Number of shared nodes. The root of `codes[i]` is node
    /// `shared_count + i`.
    shared_count: usize,
}

/// A position in the node records.
#[derive(Clone, Copy, Default)]
struct Cursor {
    /// Offset in [`Store::nodes`].
    pos: u32,
    /// The atom that the next [`NEXT_QUOTED`] or [`NEXT_RAW`] argument takes.
    next_atom: u32,
}

impl Store {
    /// Inflate and index a store.
    ///
    /// # Panics
    ///
    /// Panics if `deflated` is not a store that `generate-definitions` wrote.
    /// It is only ever called with the embedded file.
    pub(crate) fn new(deflated: &[u8]) -> Self {
        // The store inflates to about 4.5 times its size.
        let mut data = Vec::with_capacity(deflated.len() * 5);
        DeflateDecoder::new(deflated)
            .read_to_end(&mut data)
            .expect("the store is a DEFLATE stream");

        let mut header = Reader::new(&data, Cursor::default());
        let code_count = header.varint();
        let indexed_count = header.varint();
        let shared_count = header.varint();
        let atoms_length = header.varint();

        let mut code = 0;
        let codes = (0..code_count)
            .map(|_| {
                code += header.varint() as i32;
                code
            })
            .collect();

        let atoms_start = header.cursor.pos as usize;
        let nodes = data.split_off(atoms_start + atoms_length);
        data.drain(..atoms_start);
        data.shrink_to_fit();
        let atoms = String::from_utf8(data).expect("atoms are UTF-8");

        let atom_starts = atom_starts(atoms.as_bytes());

        // The records follow one another, and so do the atoms they take.
        let mut reader = Reader::new(
            &nodes,
            Cursor {
                pos: 0,
                next_atom: indexed_count as u32,
            },
        );
        let records = (0..shared_count + code_count)
            .map(|_| {
                let start = reader.cursor;
                reader.varint(); // keyword
                reader.skip_args();
                start
            })
            .collect();

        Store {
            codes,
            atoms,
            atom_starts,
            nodes,
            records,
            shared_count,
        }
    }

    /// Every EPSG code in the store, in ascending order.
    // Only the tests and `generate-definitions` use it.
    #[allow(dead_code)]
    pub(crate) fn codes(&self) -> &[i32] {
        &self.codes
    }

    /// The EPSG codes whose definition is a `keyword` node, such as `GEOGCRS`,
    /// without building any of them.
    // `generate-definitions` does not use it.
    #[allow(dead_code)]
    pub(crate) fn codes_of(&self, keyword: &'static str) -> impl Iterator<Item = i32> + '_ {
        let records = &self.records[self.shared_count..];
        self.codes
            .iter()
            .zip(records)
            .filter(move |&(_, &record)| {
                self.atom(Reader::new(&self.nodes, record).varint()) == keyword
            })
            .map(|(&code, _)| code)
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
        let mut reader = Reader::new(&self.nodes, self.records[index]);
        let keyword = reader.varint();
        self.write_node(out, &mut reader, keyword, index);
    }

    /// Write a node of the record at `record`, whose `arg_count` is next in
    /// `reader`.
    fn write_node(&self, out: &mut String, reader: &mut Reader, keyword: usize, record: usize) {
        out.push_str(self.atom(keyword));
        out.push('[');
        for i in 0..reader.varint() {
            if i > 0 {
                out.push(',');
            }
            let arg = reader.varint();
            let value = arg >> TAG_BITS;
            match arg & TAG_MASK {
                SHARED => self.write_record(out, value),
                QUOTED => self.write_quoted(out, value),
                RAW => out.push_str(self.atom(value)),
                EPSG_ID => write_epsg_id(out, value),
                INLINE => self.write_node(out, reader, value, record),
                NEXT_QUOTED => self.write_quoted(out, reader.take_atom()),
                NEXT_RAW => out.push_str(self.atom(reader.take_atom())),
                OWN_ID => write_epsg_id(out, self.codes[record - self.shared_count]),
                _ => unreachable!("a tag has {TAG_BITS} bits"),
            }
        }
        out.push(']');
    }

    fn write_quoted(&self, out: &mut String, atom: usize) {
        out.push('"');
        out.push_str(self.atom(atom));
        out.push('"');
    }

    fn atom(&self, index: usize) -> &str {
        let start = self.atom_starts[index] as usize;
        let end = self.atom_starts[index + 1] as usize;
        &self.atoms[start..end - 1]
    }
}

/// Where each atom starts in `atoms`, plus the end of `atoms`.
fn atom_starts(atoms: &[u8]) -> Vec<u32> {
    let mut starts = vec![0];
    // 32 bytes at a time: the comparisons are vectorized, which makes this
    // several times faster than looking at one byte after the other.
    let (chunks, rest) = atoms.as_chunks::<32>();
    let mut chunk_start = 0;
    for chunk in chunks {
        let mut ends = 0u32;
        for (i, byte) in chunk.iter().enumerate() {
            ends |= u32::from(*byte == ATOM_END) << i;
        }
        while ends != 0 {
            starts.push(chunk_start + ends.trailing_zeros() + 1);
            ends &= ends - 1;
        }
        chunk_start += 32;
    }
    let rest = rest.iter().zip(chunk_start + 1..);
    starts.extend(
        rest.filter(|(byte, _)| **byte == ATOM_END)
            .map(|(_, end)| end),
    );
    starts.shrink_to_fit();
    starts
}

fn write_epsg_id(out: &mut String, code: impl std::fmt::Display) {
    out.push_str("ID[\"EPSG\",");
    write!(out, "{code}").expect("writing to a String");
    out.push(']');
}

/// Reads varints at a [`Cursor`].
struct Reader<'a> {
    data: &'a [u8],
    cursor: Cursor,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8], cursor: Cursor) -> Self {
        Reader { data, cursor }
    }

    /// Read one LEB128 varint.
    fn varint(&mut self) -> usize {
        let mut value = 0;
        let mut shift = 0;
        loop {
            let byte = self.data[self.cursor.pos as usize];
            self.cursor.pos += 1;
            value |= usize::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return value;
            }
            shift += 7;
        }
    }

    /// The atom of a [`NEXT_QUOTED`] or [`NEXT_RAW`] argument.
    fn take_atom(&mut self) -> usize {
        let atom = self.cursor.next_atom;
        self.cursor.next_atom += 1;
        atom as usize
    }

    /// Skip `arg_count` and the arguments of a node, with the nodes written
    /// in place in it.
    fn skip_args(&mut self) {
        let mut left = self.varint();
        while left > 0 {
            left -= 1;
            match self.varint() & TAG_MASK {
                INLINE => left += self.varint(),
                NEXT_QUOTED | NEXT_RAW => {
                    self.take_atom();
                }
                _ => {}
            }
        }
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
        let indexed = ["GEOGCRS", "CS", "AXIS", "north", "a b"];
        // In the order in which the node records below take them.
        let used_once = ["é", "ten", "1.5", ""];
        let atom = |text| indexed.iter().position(|atom| *atom == text).unwrap() as u8;
        let arg = |value: u8, tag: usize| value << TAG_BITS | tag as u8;

        let nodes: [&[u8]; 3] = [
            // Shared node 0: AXIS["a b",north,"é"]
            &[
                atom("AXIS"),
                3,
                arg(atom("a b"), QUOTED),
                arg(atom("north"), RAW),
                arg(0, NEXT_QUOTED),
            ],
            // Root of 10 (node 1), which contains the root of 12 (node 2):
            // GEOGCRS["ten",CS[1.5,AXIS[...]],AXIS[...],GEOGCRS[...],
            //     ID["EPSG",10],ID["EPSG",4]]
            &[
                atom("GEOGCRS"),
                6,
                arg(0, NEXT_QUOTED),
                arg(atom("CS"), INLINE),
                2,
                arg(0, NEXT_RAW),
                arg(0, SHARED),
                arg(0, SHARED),
                arg(2, SHARED),
                arg(0, OWN_ID),
                arg(4, EPSG_ID),
            ],
            // Root of 12: GEOGCRS["",CS[],ID["EPSG",12]]
            &[
                atom("GEOGCRS"),
                3,
                arg(0, NEXT_QUOTED),
                arg(atom("CS"), INLINE),
                0,
                arg(0, OWN_ID),
            ],
        ];

        let atoms: Vec<u8> = (indexed.iter().chain(&used_once))
            .flat_map(|atom| atom.bytes().chain([ATOM_END]))
            .collect();
        let mut data = vec![2, indexed.len() as u8, 1, atoms.len() as u8];
        data.extend([10, 2]); // codes 10 and 12
        data.extend(atoms);
        data.extend(nodes.concat());
        Store::new(&deflate(&data))
    }

    #[test]
    fn writes_every_kind_of_argument() {
        let store = tiny_store();
        assert_eq!(store.codes(), [10, 12]);
        // Looked up out of order, each still takes its own atoms.
        assert_eq!(store.wkt2(12).unwrap(), r#"GEOGCRS["",CS[],ID["EPSG",12]]"#);
        assert_eq!(
            store.wkt2(10).unwrap(),
            concat!(
                r#"GEOGCRS["ten",CS[1.5,AXIS["a b",north,"é"]],AXIS["a b",north,"é"],"#,
                r#"GEOGCRS["",CS[],ID["EPSG",12]],ID["EPSG",10],ID["EPSG",4]]"#
            )
        );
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
        let mut reader = Reader::new(
            &[0x00, 0x7f, 0x80, 0x01, 0xe5, 0x8e, 0x26],
            Cursor::default(),
        );
        assert_eq!(reader.varint(), 0);
        assert_eq!(reader.varint(), 127);
        assert_eq!(reader.varint(), 128);
        assert_eq!(reader.varint(), 624_485);
        assert_eq!(reader.cursor.pos, 7);
    }
}
