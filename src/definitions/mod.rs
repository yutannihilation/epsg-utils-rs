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

use crate::crs::{Crs, Ellipsoid};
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

/// How far apart two axes of the same ellipsoid may be, in metres. Files round
/// the axes to centimetres, or the inverse flattening to three decimals, which
/// moves the semi-minor axis by 2 cm. This does not tell apart ellipsoids that
/// are closer, such as most variants of Clarke 1880.
pub(crate) const AXIS_TOLERANCE: f64 = 0.1;

impl DatumDefinition {
    /// Whether `ellipsoid` is the one of this datum, give or take rounding.
    pub(crate) fn has_ellipsoid(&self, ellipsoid: &Ellipsoid) -> bool {
        let (semi_major_axis, semi_minor_axis) = axes_in_metres(ellipsoid);
        (semi_major_axis - self.semi_major_axis).abs() <= AXIS_TOLERANCE
            && (semi_minor_axis - self.semi_minor_axis).abs() <= AXIS_TOLERANCE
    }
}

/// The semi-major and the semi-minor axis of an ellipsoid.
fn axes_in_metres(ellipsoid: &Ellipsoid) -> (f64, f64) {
    let unit = ellipsoid.unit.as_ref();
    let metres = unit.and_then(|unit| unit.conversion_factor).unwrap_or(1.0);
    (
        ellipsoid.semi_major_axis * metres,
        ellipsoid.semi_minor_axis() * metres,
    )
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
    let (semi_major_axis, semi_minor_axis) = axes_in_metres(ellipsoid?);
    let cs_unit = crs.coordinate_system.cs_unit.as_ref();
    let code = epsg_code(identifiers);
    (code != 0).then_some((
        code,
        DatumDefinition {
            name: strip_ensemble_suffix(crs.datum.name()).to_string(),
            semi_major_axis,
            semi_minor_axis,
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
