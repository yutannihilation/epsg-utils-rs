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
use crate::proj_string::mappings::{epsg_code, equivalent_name};
use crate::wkt1::strip_ensemble_suffix;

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
pub(crate) struct DatumDefinition {
    /// Without the " ensemble" that EPSG appends to the name of an ensemble.
    pub(crate) name: String,
    pub(crate) semi_major_axis: f64,
    pub(crate) semi_minor_axis: f64,
    pub(crate) meridian_degrees: f64,
}

/// The datums of the embedded geographic CRSs, by code. The first use reads all
/// of those CRSs.
static DATUMS: LazyLock<HashMap<i32, DatumDefinition>> = LazyLock::new(|| {
    STORE
        .codes_of("GEOGCRS")
        .filter_map(geographic_datum)
        .collect()
});

/// The definition of an EPSG geodetic datum, or `None` if no embedded
/// geographic CRS uses the datum.
pub(crate) fn datum(code: i32) -> Option<&'static DatumDefinition> {
    DATUMS.get(&code)
}

/// The code of the EPSG geodetic datum with this name, by PROJ's rule for
/// comparing names, or `None` if no embedded geographic CRS uses such a datum.
pub(crate) fn datum_code(name: &str) -> Option<i32> {
    let name = strip_ensemble_suffix(name);
    DATUMS
        .iter()
        .find(|(_, datum)| equivalent_name(&datum.name, name))
        .map(|(code, _)| *code)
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
            name: strip_ensemble_suffix(crs.datum.name()).to_string(),
            semi_major_axis: ellipsoid.semi_major_axis * metres,
            semi_minor_axis: ellipsoid.semi_minor_axis() * metres,
            meridian_degrees: meridian.map_or(0.0, |meridian| meridian.degrees(cs_unit)),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn datums_are_found_by_name() {
        for (code, datum) in DATUMS.iter() {
            assert_eq!(datum_code(&datum.name), Some(*code), "{}", datum.name);
        }
        assert_eq!(
            datum_code("World Geodetic System 1984 ensemble"),
            Some(6326)
        );
        assert_eq!(datum_code("north_american_datum_1927"), Some(6267));
        assert_eq!(datum_code("unknown"), None);
    }
}
