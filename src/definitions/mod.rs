//! The embedded EPSG CRS definitions.
//!
//! The EPSG Dataset is owned by the International Association of Oil & Gas
//! Producers (IOGP). The source definitions were downloaded from
//! <https://epsg.org/download-dataset.html>.
//!
//! `epsg.bin` is written by `generate-definitions`. It is inflated as a whole
//! on the first lookup (about 1 MB, kept for the life of the process); each
//! lookup then builds the WKT2 text from it. See [`store`] for the format.

mod store;

use std::sync::LazyLock;

use store::Store;

static STORE: LazyLock<Store> = LazyLock::new(|| Store::new(include_bytes!("epsg.bin")));

/// Build the WKT2 text of an EPSG code, or `None` if it is not embedded.
pub(crate) fn wkt2(code: i32) -> Option<String> {
    STORE.wkt2(code)
}

/// Every embedded EPSG code, in ascending order.
#[cfg(test)]
pub(crate) fn codes() -> impl Iterator<Item = i32> {
    STORE.codes().iter().copied()
}
