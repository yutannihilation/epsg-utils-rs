//! Generate `src/datum_shifts/datum_shifts.bin` from a vendored extract of the
//! EPSG Dataset, as written by `scripts/extract_datum_shifts.py`.
//!
//! Run from the repository root:
//!
//! ```sh
//! cargo run -p generate-definitions --release --bin datum_shifts
//! ```
//!
//! EPSG's transformations come in several methods and units. All are converted
//! to the parameters of `+towgs84`: a Position Vector transformation in metres,
//! arc-seconds, and parts per million. The format of the output is documented
//! in `src/datum_shifts/table.rs`.

use std::collections::HashMap;
use std::fs;
use std::str::FromStr;

// The reader of the crate itself, to check the generated file with.
#[path = "../../../src/datum_shifts/table.rs"]
mod table;

#[path = "../deflate.rs"]
mod deflate;

use deflate::deflate;
use table::Table;

const INPUT: &str = "generate-definitions/data-raw/datum_shifts.tsv";
const OUTPUT: &str = "src/datum_shifts/datum_shifts.bin";

/// Radians per arc-second.
const ARC_SECOND: f64 = std::f64::consts::PI / 180.0 / 3600.0;

/// Decimal places to keep: 1e-9 arc-seconds or ppm are less than a micrometre
/// on the ground. No value that EPSG publishes in these units has more.
const DECIMALS: usize = 9;

/// A row of the input, by column name.
struct Row<'a>(HashMap<&'a str, &'a str>);

impl<'a> Row<'a> {
    fn text(&self, column: &str) -> &'a str {
        self.0[column]
    }

    fn parse<T: FromStr>(&self, column: &str) -> T {
        let text = self.text(column);
        text.parse()
            .unwrap_or_else(|_| panic!("{column} is not a number: {text:?}"))
    }

    /// The accuracy in metres, if known.
    fn accuracy(&self) -> Option<f64> {
        (!self.text("accuracy").is_empty()).then(|| self.parse("accuracy"))
    }

    fn bounds(&self) -> [f64; 4] {
        ["west", "south", "east", "north"].map(|column| self.parse(column))
    }

    /// The values of some columns, converted from the unit in column `unit`.
    fn values<const N: usize>(&self, columns: [&str; N], unit: &str) -> [f64; N] {
        let factor = match self.text(unit) {
            // metre, arc-second, parts per million
            "9001" | "9104" | "9202" => 1.0,
            // millimetre, milliarc-second, parts per billion
            "1025" | "1031" | "1028" => 1e-3,
            // radian, microradian
            "9101" => 1.0 / ARC_SECOND,
            "9109" => 1e-6 / ARC_SECOND,
            // centesimal second, of which a right angle has 1,000,000
            "9113" => 0.324,
            other => panic!("unknown unit {other}"),
        };
        columns.map(|column| self.parse::<f64>(column) * factor)
    }

    /// The parameters of `+towgs84`, or `None` if it cannot express the
    /// transformation.
    fn towgs84(&self) -> Option<[f64; 7]> {
        let [dx, dy, dz] = self.values(["tx", "ty", "tz"], "translation_unit");
        let method = self.text("method");
        // Geocentric translations
        if method == "9603" {
            return Some([dx, dy, dz, 0.0, 0.0, 0.0, 0.0]);
        }

        let rotation = self.values(["rx", "ry", "rz"], "rotation_unit");
        let [ds] = self.values(["scale"], "scale_unit");
        let rotation = match method {
            // Position Vector, and Molodensky-Badekas in the same convention
            "9606" | "1063" => rotation,
            // Coordinate Frame rotation (between geographic or geocentric
            // CRSs), and Molodensky-Badekas in the same convention: the axes
            // turn, not the points
            "9607" | "1032" | "9636" => rotation.map(|r| -r),
            // Coordinate Frame rotation with the full matrix. `+towgs84` is
            // the approximation for small angles, which is off by 9 m for
            // Saba, 2 m for Sint Eustatius, and 5 cm for Bonaire.
            "1133" => return None,
            other => panic!("unknown method {other}"),
        };
        let mut translation = [dx, dy, dz];
        // Molodensky-Badekas rotates around a pivot point.
        if matches!(method, "1063" | "9636") {
            // T + P + M (X - P) = (T + P - M P) + M X
            let pivot = self.values(["px", "py", "pz"], "pivot_unit");
            let turned = rotate_and_scale(rotation, ds, pivot);
            for i in 0..3 {
                translation[i] += pivot[i] - turned[i];
            }
        }
        let ([dx, dy, dz], [rx, ry, rz]) = (translation, rotation);
        Some([dx, dy, dz, rx, ry, rz, ds])
    }
}

/// The rotation and the scale of `+towgs84`, applied to a point.
fn rotate_and_scale(rotation: [f64; 3], ds: f64, [x, y, z]: [f64; 3]) -> [f64; 3] {
    let [rx, ry, rz] = rotation.map(|r| r * ARC_SECOND);
    [
        x - rz * y + ry * z,
        rz * x + y - rx * z,
        -ry * x + rx * y + z,
    ]
    .map(|v| v * (1.0 + ds * 1e-6))
}

/// A number as short as possible, rounded to [`DECIMALS`] places.
fn format_number(value: f64) -> String {
    let fixed = format!("{value:.DECIMALS$}");
    match fixed.trim_end_matches('0').trim_end_matches('.') {
        "-0" => "0".to_string(),
        short => short.to_string(),
    }
}

fn main() {
    let input = fs::read_to_string(INPUT).unwrap_or_else(|e| panic!("Failed to read {INPUT}: {e}"));
    let mut lines = input.lines().filter(|line| !line.starts_with('#'));
    let header: Vec<&str> = lines.next().expect("a header").split('\t').collect();

    // The input is in the order that the table needs: by datum, then by code.
    let mut shifts: Vec<(Row, [f64; 7])> = Vec::new();
    for line in lines {
        let values: Vec<&str> = line.split('\t').collect();
        assert_eq!(values.len(), header.len(), "{line}");
        let row = Row(header.iter().copied().zip(values).collect());
        match row.towgs84() {
            Some(towgs84) => shifts.push((row, towgs84)),
            None => println!("  skipping {} {}", row.text("code"), row.text("name")),
        }
    }

    let mut columns: [Vec<String>; 16] = Default::default();
    for (row, towgs84) in &shifts {
        let accuracy = row.accuracy().map(format_number).unwrap_or_default();
        let values = ["datum", "code", "name"]
            .map(|column| row.text(column).to_string())
            .into_iter()
            .chain(towgs84.map(format_number))
            .chain([accuracy, row.text("area").to_string()])
            .chain(row.bounds().map(format_number));
        for (column, value) in columns.iter_mut().zip(values) {
            column.push(value);
        }
    }
    let text = columns.map(|column| column.join("\t")).join("\n");
    let deflated = deflate(text.as_bytes(), 15);

    check(&Table::new(&deflated), &shifts);
    fs::write(OUTPUT, &deflated).unwrap();
    println!(
        "Generated {OUTPUT}: {} transformations, {} bytes -> {} bytes deflated",
        shifts.len(),
        text.len(),
        deflated.len(),
    );
}

/// Check that the reader gives back every transformation.
fn check(table: &Table, expected: &[(Row, [f64; 7])]) {
    assert_eq!(table.shifts.len(), expected.len());
    for (row, towgs84) in expected {
        let code: i32 = row.parse("code");
        let shift = table
            .of_datum(row.parse("datum"))
            .find(|shift| shift.code == code)
            .unwrap_or_else(|| panic!("EPSG:{code} is missing"));
        assert_eq!(shift.name, row.text("name"));
        assert_eq!(shift.accuracy, row.accuracy());
        assert_eq!(shift.area_name, row.text("area"));
        assert_eq!(
            [shift.west, shift.south, shift.east, shift.north],
            row.bounds()
        );
        for (actual, expected) in shift.towgs84.iter().zip(towgs84) {
            assert!((actual - expected).abs() <= 1e-9, "EPSG:{code}");
        }
    }
}
