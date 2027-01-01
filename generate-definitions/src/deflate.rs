//! Compression of the embedded files. Shared by the binaries of this package.

use std::num::NonZeroU64;

/// Compress to a raw DEFLATE stream.
///
/// Zopfli writes an ordinary DEFLATE stream, about 6% smaller than flate2's
/// best. `iterations` is how hard it tries; past some number, which depends on
/// the data, the result does not get smaller.
pub(crate) fn deflate(data: &[u8], iterations: u64) -> Vec<u8> {
    let options = zopfli::Options {
        iteration_count: NonZeroU64::new(iterations).unwrap(),
        ..Default::default()
    };
    let mut deflated = Vec::new();
    zopfli::compress(options, zopfli::Format::Deflate, data, &mut deflated).unwrap();
    deflated
}
