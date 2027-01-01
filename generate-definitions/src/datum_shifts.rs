//! Generate `src/datum_shifts/datum_shifts.bin` from the coordinate operations of
//! the EPSG Dataset.
//!
//! EPSG's transformations come in several methods and units. They are converted to
//! the parameters of `+towgs84`: a Position Vector transformation in metres,
//! arc-seconds, and parts per million. The format of the output is documented in
//! `src/datum_shifts/table.rs`.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::deflate::deflate;
use crate::sql::{Database, Row};

// The reader of the crate itself, to check the generated file with.
#[path = "../../src/datum_shifts/table.rs"]
mod table;

use table::{DatumShift, Table};

const OUTPUT: &str = "src/datum_shifts/datum_shifts.bin";

const OPERATIONS: &str = "epsg_coordoperation";
const PARAMETERS: &str = "epsg_coordoperationparamvalue";
const USAGES: &str = "epsg_usage";
const EXTENTS: &str = "epsg_extent";

/// The datum (ensemble) of WGS 84.
const WGS84: i32 = 6326;

/// Radians per arc-second.
const ARC_SECOND: f64 = std::f64::consts::PI / 180.0 / 3600.0;

/// Decimal places to keep: 1e-9 arc-seconds or ppm are less than a micrometre
/// on the ground. No value that EPSG publishes in these units has more.
const DECIMALS: usize = 9;

/// Read the transformations to WGS 84 from the SQL scripts in `directory`, each
/// with the code of its datum. `datums` has the datum of every CRS.
pub(crate) fn read(directory: &Path, datums: &HashMap<i32, i32>) -> Vec<(i32, DatumShift)> {
    let db = Database::read(directory, &[OPERATIONS, PARAMETERS, USAGES, EXTENTS]);

    let mut parameters: HashMap<i32, HashMap<i32, &Row>> = HashMap::new();
    for row in db.rows(PARAMETERS) {
        let of_operation = parameters.entry(row.number("coord_op_code")).or_default();
        of_operation.insert(row.number("parameter_code"), row);
    }
    let extents: HashMap<i32, &Row> = (db.rows(EXTENTS).iter())
        .map(|row| (row.number("extent_code"), row))
        .collect();
    let mut areas: HashMap<i32, Vec<&Row>> = HashMap::new();
    for row in db.rows(USAGES) {
        if row
            .text("object_table_name")
            .eq_ignore_ascii_case(OPERATIONS)
        {
            let extent = extents[&row.number("extent_code")];
            (areas.entry(row.number("object_code")).or_default()).push(extent);
        }
    }

    let mut shifts = Vec::new();
    for row in db.rows(OPERATIONS) {
        let datum_of = |column| {
            // A conversion has no CRSs.
            let code = row.get(column)?.parse::<i32>().ok()?;
            datums.get(&code).copied()
        };
        let Some(datum) = datum_of("source_crs_code") else {
            continue;
        };
        if datum_of("target_crs_code") != Some(WGS84)
            || datum == WGS84
            || row.number::<i32>("deprecated") != 0
        {
            continue;
        }
        let code: i32 = row.number("coord_op_code");
        let name = row.text("coord_op_name");
        let Some(parameters) = parameters.get(&code) else {
            continue; // a concatenated operation
        };
        let method: i32 = row.number("coord_op_method_code");
        let Some(towgs84) = towgs84(method, parameters) else {
            if matches!(method, 1133 | 1063 | 9636) {
                println!("  leaving out {code} {name} (method {method})");
            }
            continue;
        };
        let area = area(&areas[&code]);
        let [west, south, east, north] = bounds(area);
        let shift = DatumShift {
            code,
            name: name.to_string(),
            towgs84: towgs84.map(round),
            accuracy: (row.get("coord_op_accuracy")).map(|_| row.number("coord_op_accuracy")),
            area_name: area.text("extent_name").to_string(),
            west,
            south,
            east,
            north,
        };
        shifts.push((datum, shift));
    }
    // The order that the table needs
    shifts.sort_by_key(|(datum, shift)| (*datum, shift.code));
    assert!(!shifts.is_empty(), "no transformations to WGS 84 found");
    shifts
}

/// The parameters of `+towgs84`, or `None` for a method that is left out.
fn towgs84(method: i32, parameters: &HashMap<i32, &Row>) -> Option<[f64; 7]> {
    let value = |code: i32| {
        let row = parameters[&code];
        let factor = match row.number::<i32>("uom_code") {
            // metre, arc-second, parts per million
            9001 | 9104 | 9202 => 1.0,
            // millimetre, milliarc-second, parts per billion
            1025 | 1031 | 1028 => 1e-3,
            // radian, microradian
            9101 => 1.0 / ARC_SECOND,
            9109 => 1e-6 / ARC_SECOND,
            // centesimal second, of which a right angle has 1,000,000
            9113 => 0.324,
            other => panic!("unknown unit {other}"),
        };
        row.number::<f64>("parameter_value") * factor
    };
    let sign = match method {
        // Geocentric translations
        9603 => return Some([value(8605), value(8606), value(8607), 0.0, 0.0, 0.0, 0.0]),
        // Position Vector
        9606 => 1.0,
        // Coordinate Frame rotation (between geographic or geocentric CRSs):
        // the axes turn, not the points
        9607 | 1032 => -1.0,
        // Among the others are:
        // - 1133, Coordinate Frame rotation with the full matrix. `+towgs84` is
        //   the approximation for small angles, which is off by 9 m for Saba,
        //   2 m for Sint Eustatius, and 5 cm for Bonaire.
        // - 1063 and 9636, Molodensky-Badekas, which rotates around a pivot
        //   point. It has an equivalent without one, but the EPSG terms of use
        //   do not list that among the permitted modifications.
        // - methods with a grid file
        _ => return None,
    };
    Some([
        value(8605),
        value(8606),
        value(8607),
        sign * value(8608),
        sign * value(8609),
        sign * value(8610),
        value(8611),
    ])
}

/// West, south, east, and north of an extent.
fn bounds(extent: &Row) -> [f64; 4] {
    [
        "bbox_west_bound_lon",
        "bbox_south_bound_lat",
        "bbox_east_bound_lon",
        "bbox_north_bound_lat",
    ]
    .map(|column| extent.number(column))
}

/// The area of a transformation. One with several usages has an area for each;
/// take the one that holds the others.
fn area<'a>(extents: &[&'a Row]) -> &'a Row {
    if let [only] = extents {
        return only;
    }
    let contains = |outer: &Row, inner: &Row| {
        let [outer, inner] = [outer, inner].map(bounds);
        for [west, _, east, _] in [outer, inner] {
            assert!(west <= east, "an area crosses the antimeridian");
        }
        outer[0] <= inner[0] && outer[1] <= inner[1] && outer[2] >= inner[2] && outer[3] >= inner[3]
    };
    (extents.iter())
        .find(|outer| extents.iter().all(|inner| contains(outer, inner)))
        .unwrap_or_else(|| panic!("no area holds the others"))
}

/// Write the table.
pub(crate) fn write(shifts: &[(i32, DatumShift)]) {
    let mut columns: [Vec<String>; 16] = Default::default();
    for (datum, shift) in shifts {
        for text in [&shift.name, &shift.area_name] {
            assert!(!text.contains(['\t', '\n', '\r']), "{text:?}");
        }
        let accuracy = shift.accuracy.map(format_number).unwrap_or_default();
        let values = [
            datum.to_string(),
            shift.code.to_string(),
            shift.name.clone(),
        ]
        .into_iter()
        .chain(shift.towgs84.map(format_number))
        .chain([accuracy, shift.area_name.clone()])
        .chain([shift.west, shift.south, shift.east, shift.north].map(format_number));
        for (column, value) in columns.iter_mut().zip(values) {
            column.push(value);
        }
    }
    let text = columns.map(|column| column.join("\t")).join("\n");
    let deflated = deflate(text.as_bytes(), 15);

    // The reader must give back every transformation.
    let table = Table::new(&deflated);
    assert_eq!(table.shifts.len(), shifts.len());
    for (datum, shift) in shifts {
        assert!(
            table.of_datum(*datum).any(|found| found == shift),
            "EPSG:{} does not come back unchanged",
            shift.code
        );
    }
    fs::write(OUTPUT, &deflated).unwrap();
    println!(
        "Generated {OUTPUT}: {} transformations, {} bytes -> {} bytes deflated",
        shifts.len(),
        text.len(),
        deflated.len(),
    );
}

/// Round to [`DECIMALS`] places.
fn round(value: f64) -> f64 {
    format_number(value).parse().unwrap()
}

/// A number as short as possible, rounded to [`DECIMALS`] places.
fn format_number(value: f64) -> String {
    let fixed = format!("{value:.DECIMALS$}");
    match fixed.trim_end_matches('0').trim_end_matches('.') {
        "-0" => "0".to_string(),
        short => short.to_string(),
    }
}
