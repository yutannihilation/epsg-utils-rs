//! The embedded EPSG CRS definitions.
//!
//! The EPSG Dataset is owned by the International Association of Oil & Gas
//! Producers (IOGP). The source definitions were downloaded from
//! <https://epsg.org/download-dataset.html>.
//!
//! `epsg.bin` is written by `generate-definitions`. It is inflated as a whole
//! on the first lookup and kept for the life of the process; each lookup then
//! builds the WKT2 text from it. See [`store`] for the format.

mod store;

use std::collections::HashMap;
use std::sync::LazyLock;

use store::Store;

use crate::crs::Crs;
use crate::proj_string::mappings::epsg_code;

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

/// What an EPSG geodetic datum includes, in metres and degrees.
#[derive(Clone, Copy)]
pub(crate) struct DatumDefinition {
    pub(crate) semi_major_axis: f64,
    pub(crate) semi_minor_axis: f64,
    pub(crate) meridian_degrees: f64,
}

/// The definition of an EPSG geodetic datum, or `None` if no embedded
/// geographic CRS uses the datum. The first call reads all of those CRSs.
pub(crate) fn datum(code: i32) -> Option<DatumDefinition> {
    static BY_DATUM: LazyLock<HashMap<i32, DatumDefinition>> = LazyLock::new(|| {
        STORE
            .codes_of("GEOGCRS")
            .filter_map(geographic_datum)
            .collect()
    });
    BY_DATUM.get(&code).copied()
}

/// The datum of an embedded geographic CRS, with its code.
fn geographic_datum(crs_code: i32) -> Option<(i32, DatumDefinition)> {
    let Ok(Crs::GeogCrs(crs)) = crate::parse_wkt2(&wkt2(crs_code)?) else {
        return None;
    };
    let (identifiers, ellipsoid, meridian) = crs.datum.parts();
    let ellipsoid = ellipsoid?;
    let metres = ellipsoid
        .unit
        .as_ref()
        .and_then(|unit| unit.conversion_factor);
    let metres = metres.unwrap_or(1.0);
    let cs_unit = crs.coordinate_system.cs_unit.as_ref();
    let code = epsg_code(identifiers);
    (code != 0).then_some((
        code,
        DatumDefinition {
            semi_major_axis: ellipsoid.semi_major_axis * metres,
            semi_minor_axis: ellipsoid.semi_minor_axis() * metres,
            meridian_degrees: meridian.map_or(0.0, |meridian| meridian.degrees(cs_unit)),
        },
    ))
}
