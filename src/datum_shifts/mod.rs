//! The embedded transformations from geodetic datums to WGS 84.
//!
//! They are part of the EPSG Dataset, which is owned by the International
//! Association of Oil & Gas Producers (IOGP). `datum_shifts.bin` is written by
//! the `datum_shifts` binary of `generate-definitions`, which also normalizes
//! the parameters. It is inflated on the first lookup and kept for the life of
//! the process. See [`table`] for the format.

mod table;

#[cfg(test)]
mod tests;

use std::sync::LazyLock;

pub use table::DatumShift;
use table::Table;

use crate::crs::{Crs, Datum, SingleCrs};
use crate::definitions;
use crate::proj_string::mappings::epsg_code;
use crate::wkt1::esri_geodetic_datum_code;

static TABLE: LazyLock<Table> = LazyLock::new(|| Table::new(include_bytes!("datum_shifts.bin")));

const WGS84: i32 = 6326;

/// The known transformations from the datum of a CRS to WGS 84.
///
/// A CRS definition does not say how its datum relates to WGS 84, so software
/// that takes PROJ strings needs to be given a shift to transform between
/// datums. This returns the candidates, in ascending order of their EPSG codes.
/// Write the chosen one with
/// [`to_proj_string_with_towgs84`](Crs::to_proj_string_with_towgs84).
///
/// The datum is the one of the base CRS for a projected CRS, and of the
/// horizontal component for a compound CRS. It is looked up by its EPSG code,
/// or by its name if it has none. The code of the CRS itself is not needed.
///
/// # Choosing a candidate
///
/// Many datums have a single transformation, but some have one per region (30
/// for NAD27), and the right one depends on where the data is. Start with the
/// ones whose bounding box contains the data. If several are left, no simple
/// rule is always right, because a box also holds places outside of the area:
///
/// - In Calgary, the most accurate one (1182, 8 m) is for the Northwest
///   Territories, Nunavut, and Saskatchewan. The right one is 1179 (13 m).
/// - In Cuba, the one with the smallest box (1185, 44 m) is much less accurate
///   than 15978 (1 m).
///
/// [`DatumShift::area_name`] tells them apart.
///
/// # No transformation
///
/// **An empty result means "unknown", not "no shift needed".** Besides a vertical
/// CRS and a datum that is not in the EPSG Dataset, these have none:
///
/// - Many modern datums that agree with WGS 84 within a metre or so, such as
///   ITRF2014 and NAD83(CSRS)v7, and the single realizations of WGS 84, such as
///   WGS 84 (G1762). Whether zeros are good enough for them is up to the caller.
///   This is not true of every datum on the GRS 1980 ellipsoid.
/// - Datums that EPSG only relates to WGS 84 by a grid file, by way of another
///   datum, or with a full rotation matrix, which `+towgs84` only approximates
///   (Saba, Sint Eustatius, and Bonaire).
///
/// WGS 84 itself has one result, which is not an EPSG transformation: its
/// [`code`](DatumShift::code) is 0, and so are the shift and its accuracy.
///
/// # Example
///
/// ```
/// let crs = epsg_utils::parse_wkt2(&epsg_utils::epsg_to_wkt2(4267).unwrap()).unwrap();
/// // Calgary
/// let (lon, lat) = (-114.0, 51.0);
///
/// let shifts = epsg_utils::shifts_to_wgs84(&crs);
/// let candidates: Vec<_> = shifts
///     .iter()
///     .filter(|s| {
///         // The box crosses the antimeridian if west > east.
///         let in_longitude = if s.west <= s.east {
///             s.west <= lon && lon <= s.east
///         } else {
///             s.west <= lon || lon <= s.east
///         };
///         in_longitude && s.south <= lat && lat <= s.north
///     })
///     .collect();
///
/// let shift = candidates.iter().find(|s| s.code == 1179).unwrap();
/// assert_eq!(shift.area_name, "Canada - Alberta and British Columbia");
/// assert_eq!(
///     crs.to_proj_string_with_towgs84(shift.towgs84).unwrap(),
///     "+proj=longlat +ellps=clrk66 +towgs84=-7,162,188,0,0,0,0 +no_defs +type=crs",
/// );
/// ```
pub fn shifts_to_wgs84(crs: &Crs) -> Vec<DatumShift> {
    match horizontal_datum(crs).and_then(datum_code) {
        Some(WGS84) => vec![DatumShift {
            code: 0,
            name: "WGS 84 to WGS 84".to_string(),
            towgs84: [0.0; 7],
            accuracy: Some(0.0),
            area_name: "World".to_string(),
            west: -180.0,
            south: -90.0,
            east: 180.0,
            north: 90.0,
        }],
        Some(code) => TABLE.of_datum(code).cloned().collect(),
        None => vec![],
    }
}

/// The geodetic datum of a CRS, if it has one.
fn horizontal_datum(crs: &Crs) -> Option<&Datum> {
    match crs {
        Crs::ProjectedCrs(crs) => Some(&crs.base_geodetic_crs.datum),
        Crs::GeogCrs(crs) => Some(&crs.datum),
        Crs::GeodCrs(crs) => Some(&crs.datum),
        Crs::VertCrs(_) => None,
        Crs::CompoundCrs(crs) => crs.components.iter().find_map(|component| match component {
            SingleCrs::ProjectedCrs(crs) => Some(&crs.base_geodetic_crs.datum),
            SingleCrs::GeogCrs(crs) => Some(&crs.datum),
            SingleCrs::GeodCrs(crs) => Some(&crs.datum),
            SingleCrs::VertCrs(_) | SingleCrs::Other(_) => None,
        }),
    }
}

/// The EPSG code of a datum. PROJ and GDAL write WKT2 and PROJJSON with the
/// identifier of the CRS only, which leaves the name.
fn datum_code(datum: &Datum) -> Option<i32> {
    match epsg_code(datum.parts().0) {
        0 => {
            esri_geodetic_datum_code(datum.name()).or_else(|| definitions::datum_code(datum.name()))
        }
        code => Some(code),
    }
}
