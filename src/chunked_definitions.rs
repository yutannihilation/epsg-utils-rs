//! Reader for the chunked gzip-compressed EPSG definitions.
//!
//! # Binary format
//!
//! `wkt2_definitions.bin` has the following layout (all integers little-endian):
//!
//! ```text
//! ┌─────────────────────────────────────────────────────┐
//! │ Header (12 bytes)                                   │
//! │   u32  chunk_count                                  │
//! │   u32  entry_count                                  │
//! │   u32  chunk_size  (entries per chunk)              │
//! ├─────────────────────────────────────────────────────┤
//! │ Chunk table (chunk_count × 8 bytes)                 │
//! │   u32  compressed_offset  (into data section)       │
//! │   u32  compressed_len                               │
//! ├─────────────────────────────────────────────────────┤
//! │ Entry index (entry_count × 4 bytes, sorted by code) │
//! │   i32  epsg_code                                    │
//! ├─────────────────────────────────────────────────────┤
//! │ Data section                                        │
//! │   Concatenated gzip streams, one per chunk.         │
//! │   Each stream decompresses to the entries of that   │
//! │   chunk (UTF-8), separated by NUL (U+0000).         │
//! └─────────────────────────────────────────────────────┘
//! ```
//!
//! Entries within the index are sorted by EPSG code so that lookup can use
//! binary search. The index stores nothing but the code: the entry at index
//! position *i* is entry *i* `%` `chunk_size` of chunk *i* `/` `chunk_size`, so
//! nearby codes share a chunk. Every chunk holds `chunk_size` entries, except
//! the last one, which holds the remainder.
//!
//! Within a chunk, entries are located by splitting the decompressed text at
//! the separators. A separator costs almost nothing once compressed, unlike a
//! table of entry lengths or offsets.
//!
//! # Runtime behaviour
//!
//! On lookup, the index is binary-searched (no heap allocation). The matching
//! chunk is decompressed on demand, leaked and cached, so that a
//! `&'static str` can be returned. In practice only a handful of chunks are
//! ever touched.

use std::io::Read as _;
use std::sync::Mutex;

use flate2::read::GzDecoder;

/// Size of the header in bytes.
const HEADER_LEN: usize = 12;

/// Separator between the entries of a chunk.
const ENTRY_SEPARATOR: char = '\0';

/// A lazily-decompressed, chunked definition store.
///
/// Constructed once and stored in a `LazyLock`. The raw bytes come from
/// `include_bytes!`.
pub(crate) struct ChunkedStore {
    /// The full `.bin` file contents (embedded at compile time).
    data: &'static [u8],
    /// Number of entries across all chunks.
    entry_count: usize,
    /// Number of entries per chunk (the last chunk may hold fewer).
    chunk_size: usize,
    /// Byte offset where the chunk table starts.
    chunk_table_offset: usize,
    /// Byte offset where the entry index starts.
    entry_index_offset: usize,
    /// Byte offset where the compressed data section starts.
    data_section_offset: usize,
    /// Per-chunk cache of decompressed chunks. Each slot starts as `None` and
    /// is filled on first access.
    cache: Mutex<Vec<Option<Chunk>>>,
}

/// A decompressed chunk: its entries, in index order. The slice and the text
/// it points into are leaked, so entries can be handed out as `&'static str`.
type Chunk = &'static [&'static str];

impl ChunkedStore {
    /// Parse the header of a `.bin` file and prepare the store for lookups.
    ///
    /// # Panics
    ///
    /// Panics if the data is too short to contain the header, the chunk table
    /// and the entry index, or if the header is inconsistent.
    pub(crate) fn new(data: &'static [u8]) -> Self {
        assert!(
            data.len() >= HEADER_LEN,
            "chunked definitions file too short"
        );

        let chunk_count = read_u32(data, 0) as usize;
        let entry_count = read_u32(data, 4) as usize;
        let chunk_size = read_u32(data, 8) as usize;

        assert!(
            chunk_size > 0 && chunk_count == entry_count.div_ceil(chunk_size),
            "chunked definitions file has an inconsistent header"
        );

        let chunk_table_offset = HEADER_LEN;
        let entry_index_offset = chunk_table_offset + chunk_count * 8;
        let data_section_offset = entry_index_offset + entry_count * 4;

        assert!(
            data.len() >= data_section_offset,
            "chunked definitions file truncated"
        );

        let cache = Mutex::new(vec![None; chunk_count]);

        Self {
            data,
            entry_count,
            chunk_size,
            chunk_table_offset,
            entry_index_offset,
            data_section_offset,
            cache,
        }
    }

    /// Look up a definition string by EPSG code.
    ///
    /// Returns `None` if the code is not in the index. Decompresses the
    /// containing chunk on first access (subsequent lookups in the same chunk
    /// are free).
    pub(crate) fn lookup(&self, code: i32) -> Option<&'static str> {
        // Binary search the entry index for `code`.
        let mut lo = 0usize;
        let mut hi = self.entry_count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            match self.read_code(mid).cmp(&code) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => {
                    // The position in the index tells where the entry is.
                    let chunk = self.ensure_chunk(mid / self.chunk_size);
                    return Some(chunk[mid % self.chunk_size]);
                }
            }
        }
        None
    }

    /// Iterate over every EPSG code in the index, in ascending order.
    #[cfg(test)]
    pub(crate) fn codes(&self) -> impl Iterator<Item = i32> {
        (0..self.entry_count).map(|i| self.read_code(i))
    }

    /// Read the EPSG code of the `i`-th entry from the entry index.
    fn read_code(&self, i: usize) -> i32 {
        read_u32(self.data, self.entry_index_offset + i * 4) as i32
    }

    /// Ensure chunk `chunk_id` is decompressed and cached, and return it.
    fn ensure_chunk(&self, chunk_id: usize) -> Chunk {
        // Fast path: already cached.
        {
            let cache = self.cache.lock().unwrap();
            if let Some(chunk) = cache[chunk_id] {
                return chunk;
            }
        }

        // Slow path: decompress the chunk.
        let chunk = self.decompress_chunk(chunk_id);

        let mut cache = self.cache.lock().unwrap();
        // Another thread may have filled it while we were decompressing.
        if let Some(chunk) = cache[chunk_id] {
            // We already leaked our copy — that's a small, bounded waste
            // (at most one chunk's worth per race).
            return chunk;
        }
        cache[chunk_id] = Some(chunk);
        chunk
    }

    /// Decompress chunk `chunk_id` and split it into its entries.
    fn decompress_chunk(&self, chunk_id: usize) -> Chunk {
        let (offset, len) = self.read_chunk_table(chunk_id);
        let compressed = &self.data[offset..offset + len];

        let mut text = String::new();
        GzDecoder::new(compressed)
            .read_to_string(&mut text)
            .expect("failed to decompress chunk");

        // Leak the string so we can return &'static str.
        let text: &'static str = text.leak();
        let entries: Vec<&'static str> = text.split(ENTRY_SEPARATOR).collect();

        let entries_in_chunk = self
            .chunk_size
            .min(self.entry_count - chunk_id * self.chunk_size);
        assert_eq!(
            entries.len(),
            entries_in_chunk,
            "chunk {chunk_id} holds an unexpected number of entries"
        );

        Box::leak(entries.into_boxed_slice())
    }

    /// Read the compressed offset and length for a chunk from the chunk table.
    fn read_chunk_table(&self, chunk_id: usize) -> (usize, usize) {
        let base = self.chunk_table_offset + chunk_id * 8;
        let offset = read_u32(self.data, base) as usize;
        let len = read_u32(self.data, base + 4) as usize;
        // Offset in the chunk table is relative to the data section.
        (self.data_section_offset + offset, len)
    }
}

/// Read a little-endian `u32` at byte offset `pos`.
fn read_u32(data: &[u8], pos: usize) -> u32 {
    u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]])
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use flate2::Compression;
    use flate2::write::GzEncoder;

    use super::*;

    /// Build a store the way `generate-definitions` does.
    fn build_store(entries: &[(i32, &str)], chunk_size: usize) -> ChunkedStore {
        let mut chunk_table = Vec::new();
        let mut data_section = Vec::new();
        for chunk in entries.chunks(chunk_size) {
            let payload = chunk
                .iter()
                .map(|(_, text)| *text)
                .collect::<Vec<_>>()
                .join("\0");

            let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
            encoder.write_all(payload.as_bytes()).unwrap();
            let compressed = encoder.finish().unwrap();

            chunk_table.extend_from_slice(&(data_section.len() as u32).to_le_bytes());
            chunk_table.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
            data_section.extend_from_slice(&compressed);
        }

        let mut out = Vec::new();
        out.extend_from_slice(&(entries.len().div_ceil(chunk_size) as u32).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        out.extend_from_slice(&(chunk_size as u32).to_le_bytes());
        out.extend_from_slice(&chunk_table);
        for (code, _) in entries {
            out.extend_from_slice(&code.to_le_bytes());
        }
        out.extend_from_slice(&data_section);

        ChunkedStore::new(out.leak())
    }

    /// Every entry comes back from its own position: full chunks, a partial
    /// last chunk, empty entries and multi-byte text.
    #[test]
    fn lookup_returns_each_entry() {
        let long = "x".repeat(100_000);
        let entries = [
            (-5, ""),
            (1, "first"),
            (2, ""),
            (7, "測地系"),
            (8, long.as_str()),
            (20, "a b\nc"),
            (300, ""),
        ];

        // 3 + 3 + 1 entries, then 7 in a single partial chunk, then one each.
        for chunk_size in [3, 64, 1] {
            let store = build_store(&entries, chunk_size);
            for (code, text) in entries {
                assert_eq!(
                    store.lookup(code),
                    Some(text),
                    "code {code}, chunk_size {chunk_size}"
                );
            }
            // A second lookup is served from the cache.
            assert_eq!(store.lookup(7), Some("測地系"));

            assert!(store.codes().eq(entries.iter().map(|(code, _)| *code)));
        }
    }

    /// Unknown codes are rejected by the index alone: before the first code,
    /// between two codes, and after the last one.
    #[test]
    fn lookup_unknown_code() {
        let store = build_store(&[(10, "a"), (20, "b"), (30, "c")], 2);
        for code in [i32::MIN, 9, 15, 31, i32::MAX] {
            assert_eq!(store.lookup(code), None, "code {code}");
        }
        assert!(store.cache.lock().unwrap().iter().all(Option::is_none));
    }

    #[test]
    fn lookup_in_empty_store() {
        let store = build_store(&[], 64);
        assert_eq!(store.lookup(4326), None);
    }
}
