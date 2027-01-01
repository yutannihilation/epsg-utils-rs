//! The embedded transformations from geodetic datums to WGS 84.
//!
//! They are part of the EPSG Dataset, which is owned by the International
//! Association of Oil & Gas Producers (IOGP). `datum_shifts.bin` is written by
//! `generate-definitions`, which also normalizes the parameters. It is inflated on
//! the first lookup and kept for the life of the process. See [`table`] for the
//! format.

mod table;

#[cfg(test)]
mod tests;

use std::iter;
use std::sync::LazyLock;

pub use table::DatumShift;
use table::WGS84;

use crate::crs::{Crs, Datum, Identifier, ProjectedCrs, SingleCrs};
use crate::definitions;
use crate::proj_string::mappings::epsg_code;
use crate::wkt1::esri_geodetic_datum_code;

static TABLE: LazyLock<Vec<(i32, DatumShift)>> =
    LazyLock::new(|| table::read(include_bytes!("datum_shifts.bin")));

/// Datums that measure longitude from another meridian than Greenwich, such as
/// NTF (Paris), and the Greenwich version of each, such as NTF: `(datum, Greenwich
/// version)`. EPSG has shifts to WGS 84 only for the Greenwich version.
///
/// The number in each comment is the EPSG transformation between the two, for
/// reference. It only adds the longitude of the meridian, which `+pm=` does in a
/// PROJ string. EPSG has others that add a slightly different angle, such as 3913
/// (MGI (Ferro) to MGI 1901). They must not be here, because `+pm=` would be wrong.
#[rustfmt::skip]
const ON_GREENWICH: [(i32, i32); 19] = [
    (1055, 1052), // 5238: S-JTSK/05 (Ferro)
    (6801, 6149), // 1765: CH1903 (Bern)
    (6802, 6218), // 1755: Bogota 1975 (Bogota)
    (6803, 6207), // 1756: Lisbon (Lisbon)
    (6804, 6257), // 1260: Makassar (Jakarta)
    (6805, 6312), // 3895: MGI (Ferro)
    (6806, 6265), // 1262: Monte Mario (Rome)
    (6807, 6275), // 1763: NTF (Paris)
    (6809, 6215), // 1264: BD50 (Brussels)
    (6810, 6297), // 1265: Tananarive (Paris)
    (6811, 6304), // 1266: Voirol 1875 (Paris)
    (6813, 6211), // 1759: Batavia (Jakarta)
    (6814, 6308), // 1760: RT38 (Stockholm)
    (6815, 6120), // 1761: Greek (Athens)
    (6816, 6223), // 1881: Carthage (Paris)
    (6817, 6273), // 1762: NGO 1948 (Oslo)
    (6818, 6156), // 1884: S-JTSK (Ferro)
    (6820, 6613), // 1883: Segara (Jakarta)
    (6904, 6666), // 1991: Lisbon 1890 (Lisbon)
];

/// The known transformations from the datum of a CRS to WGS 84.
///
/// A CRS definition does not say how its datum relates to WGS 84, so software
/// that takes PROJ strings needs to be given a shift to transform between
/// datums. This returns the candidates, in ascending order of their EPSG codes.
/// Write the chosen one with
/// [`to_proj_string_with_towgs84`](Crs::to_proj_string_with_towgs84).
///
/// The datum is the one of the base CRS for a projected CRS, and of the
/// horizontal component for a compound CRS. It is looked up by its EPSG code, by
/// that of the (base) CRS if it has none, or else by its name. A datum whose
/// ellipsoid is not the one that EPSG gives is taken to be another datum.
///
/// A datum with another prime meridian than Greenwich, such as NTF (Paris), has the
/// transformations of the same datum on Greenwich (NTF). They are right for it as
/// well, because the PROJ string has the meridian (`+pm=paris`). The bounding boxes
/// always count from Greenwich.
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
/// CRS and a datum that is not recognized, these have none:
///
/// - Many modern datums that agree with WGS 84 within a metre or so, such as
///   ITRF2014 and NAD83(CSRS)v7, and the single realizations of WGS 84, such as
///   WGS 84 (G1762). Whether zeros are good enough for them is up to the caller.
///   This is not true of every datum on the GRS 1980 ellipsoid.
/// - Datums that EPSG only relates to WGS 84 by a grid file, by way of another
///   datum, or by a method that this crate leaves out: Molodensky-Badekas
///   (Korean 1985 and Macao 1920), and a full rotation matrix, which `+towgs84`
///   only approximates (Saba, Sint Eustatius, and Bonaire).
///
/// Six other datums have Molodensky-Badekas transformations as well, which are
/// missing from the result: PSAD56, La Canoa, LUREF, Egypt 1907, Katanga 1955,
/// and Ocotepeque 1935.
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
    match datum_code(crs) {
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
        Some(code) => {
            let on_greenwich = ON_GREENWICH.iter().find(|(datum, _)| *datum == code);
            let code = on_greenwich.map_or(code, |(_, greenwich)| *greenwich);
            (TABLE.iter())
                .filter(|(datum, _)| *datum == code)
                .map(|(_, shift)| shift.clone())
                .collect()
        }
        None => vec![],
    }
}

/// The EPSG code of the geodetic datum of a CRS. For a compound CRS, this is the
/// datum of the horizontal component.
fn datum_code(crs: &Crs) -> Option<i32> {
    // The identifiers are of the CRSs that are on the datum, innermost first.
    let (datum, identifiers): (&Datum, Vec<&[Identifier]>) = match crs {
        Crs::ProjectedCrs(crs) => projected_datum(crs),
        Crs::GeogCrs(crs) => (&crs.datum, vec![&crs.identifiers]),
        Crs::GeodCrs(crs) => (&crs.datum, vec![&crs.identifiers]),
        Crs::VertCrs(_) => return None,
        Crs::CompoundCrs(compound) => {
            let horizontal = compound.components.iter().find_map(|crs| match crs {
                SingleCrs::ProjectedCrs(crs) => Some(projected_datum(crs)),
                SingleCrs::GeogCrs(crs) => Some((&crs.datum, vec![&crs.identifiers[..]])),
                SingleCrs::GeodCrs(crs) => Some((&crs.datum, vec![&crs.identifiers[..]])),
                SingleCrs::VertCrs(_) | SingleCrs::Other(_) => None,
            });
            let (datum, mut identifiers) = horizontal?;
            identifiers.push(&compound.identifiers);
            (datum, identifiers)
        }
    };

    let (own_identifiers, ellipsoid, _) = datum.parts();
    let fits = |code: &i32| {
        definitions::datum(*code).is_some_and(|defined| {
            ellipsoid.is_none_or(|ellipsoid| defined.has_ellipsoid(ellipsoid))
        })
    };
    // PROJ writes WKT2 and PROJJSON with the codes of the CRSs, but not of the
    // datum. The name is the last resort, because EPSG renames datums.
    iter::once(epsg_code(own_identifiers))
        .chain(
            (identifiers.into_iter())
                .map(epsg_code)
                .filter_map(datum_code_of_epsg),
        )
        .chain(esri_geodetic_datum_code(datum.name()))
        .chain(iter::once_with(|| definitions::datum_code(datum.name())).flatten())
        .find(fits)
}

fn projected_datum(crs: &ProjectedCrs) -> (&Datum, Vec<&[Identifier]>) {
    let base = &crs.base_geodetic_crs;
    (&base.datum, vec![&base.identifiers, &crs.identifiers])
}

/// The code of the datum of an EPSG CRS. Its definition has all codes.
fn datum_code_of_epsg(crs_code: i32) -> Option<i32> {
    let crs = crate::parse_wkt2(&definitions::wkt2(crs_code)?).ok()?;
    datum_code(&crs)
}
