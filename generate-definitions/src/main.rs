use std::fs;
use std::io::Write;
use std::path::Path;

use flate2::Compression;
use flate2::write::GzEncoder;

/// Number of entries per independently-compressed chunk.
///
/// Each chunk is a separate gzip stream so that a runtime lookup only needs to
/// decompress one chunk (≈64 entries) rather than the entire dataset. The value
/// is a trade-off: smaller chunks mean less data to decompress per lookup, but
/// worse compression ratios due to less cross-entry repetition.
const CHUNK_SIZE: usize = 64;

/// Separator between the entries of a chunk. NUL cannot appear in WKT.
const ENTRY_SEPARATOR: char = '\0';

fn main() {
    let wkt_dir = Path::new("data-raw/EPSG-v13_113-WKT");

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

    // Sort by code so the entry index supports binary search at runtime.
    entries.sort_by_key(|(code, _)| *code);

    write_chunked_bin("src/wkt2_definitions.bin", &entries);

    println!("{skipped} files skipped");
}

/// Write a chunked `.bin` file.
///
/// The binary format is documented in `src/chunked_definitions.rs`. In short:
///
/// ```text
/// [header]         12 bytes: u32 chunk_count, u32 entry_count, u32 chunk_size
/// [chunk table]    chunk_count × 8 bytes: (u32 offset, u32 len) per chunk
/// [entry index]    entry_count × 4 bytes: i32 code
/// [data section]   concatenated gzip streams; each decompresses to the
///                  entries of the chunk, separated by NUL
/// ```
///
/// `entries` must be sorted by code.
fn write_chunked_bin(path: &str, entries: &[(i32, String)]) {
    let chunks: Vec<&[(i32, String)]> = entries.chunks(CHUNK_SIZE).collect();
    let chunk_count = chunks.len() as u32;
    let entry_count = entries.len() as u32;

    // --- Compress each chunk independently ---
    let mut compressed_chunks: Vec<Vec<u8>> = Vec::with_capacity(chunks.len());
    let mut total_uncompressed = 0usize;

    for chunk in &chunks {
        // Join the entries with a separator, so that the reader can locate an
        // entry by its position in the chunk. This compresses far better than
        // storing the length of each entry.
        let mut payload = String::new();
        for (i, (code, text)) in chunk.iter().enumerate() {
            assert!(
                !text.contains(ENTRY_SEPARATOR),
                "EPSG:{code} contains the entry separator"
            );
            if i > 0 {
                payload.push(ENTRY_SEPARATOR);
            }
            payload.push_str(text);
        }
        total_uncompressed += payload.len();

        let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
        encoder.write_all(payload.as_bytes()).unwrap();
        compressed_chunks.push(encoder.finish().unwrap());
    }

    // --- Assemble the binary file ---
    let mut out = Vec::new();

    // Header
    out.extend_from_slice(&chunk_count.to_le_bytes());
    out.extend_from_slice(&entry_count.to_le_bytes());
    out.extend_from_slice(&(CHUNK_SIZE as u32).to_le_bytes());

    // Chunk table: (u32 offset_in_data_section, u32 compressed_len)
    let mut data_offset = 0u32;
    for compressed in &compressed_chunks {
        out.extend_from_slice(&data_offset.to_le_bytes());
        out.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
        data_offset += compressed.len() as u32;
    }

    // Entry index: i32 code. The chunk that holds an entry and the entry's
    // position in it follow from the entry's position in this index.
    for (code, _) in entries {
        out.extend_from_slice(&code.to_le_bytes());
    }

    // Data section: concatenated gzip streams
    for compressed in &compressed_chunks {
        out.extend_from_slice(compressed);
    }

    let total_compressed: usize = compressed_chunks.iter().map(Vec::len).sum();

    fs::write(path, &out).unwrap();
    println!(
        "Generated {path} ({entry_count} entries in {chunk_count} chunks, \
         uncompressed {total_uncompressed} -> file {} bytes, \
         data section {total_compressed} bytes, {:.0}% reduction)",
        out.len(),
        (1.0 - total_compressed as f64 / total_uncompressed as f64) * 100.0
    );
}
