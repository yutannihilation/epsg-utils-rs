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
use std::num::NonZeroU64;

// The reader of the crate itself, to check the generated file with.
#[path = "../../../src/datum_shifts/table.rs"]
mod table;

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
        columns.map(|column| self.text(column).parse::<f64>().unwrap() * factor)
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
        let (rotation, has_pivot) = match method {
            // Position Vector
            "9606" => (rotation, false),
            // Coordinate Frame rotation: the axes turn, not the points
            "9607" => (rotation.map(|r| -r), false),
            // Molodensky-Badekas, in the conventions of the two above
            "1063" => (rotation, true),
            "9636" => (rotation.map(|r| -r), true),
            // Coordinate Frame rotation with the full matrix. `+towgs84` is
            // the approximation for small angles, which is off by 9 m for
            // Saba, 2 m for Sint Eustatius, and 5 cm for Bonaire.
            "1133" => return None,
            other => panic!("unknown method {other}"),
        };
        let mut translation = [dx, dy, dz];
        if has_pivot {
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
    let mut rows: Vec<Row> = lines
        .map(|line| {
            let values: Vec<&str> = line.split('\t').collect();
            assert_eq!(values.len(), header.len(), "{line}");
            Row(header.iter().copied().zip(values).collect())
        })
        .collect();
    let code = |row: &Row, column| row.text(column).parse::<i32>().unwrap();
    rows.sort_by_key(|row| (code(row, "datum"), code(row, "code")));

    // The columns of the shifts: datum, code, name, seven parameters,
    // accuracy, and area.
    let mut shifts: [Vec<String>; 12] = Default::default();
    // The columns of the areas: name and four bounds.
    let mut areas: [Vec<String>; 5] = Default::default();
    let mut area_ids: HashMap<[String; 5], usize> = HashMap::new();
    for row in &rows {
        let Some(towgs84) = row.towgs84() else {
            println!("  skipping {} {}", row.text("code"), row.text("name"));
            continue;
        };
        let number = |column| format_number(row.text(column).parse().unwrap());

        let area = [
            row.text("area").to_string(),
            number("west"),
            number("south"),
            number("east"),
            number("north"),
        ];
        let next_id = area_ids.len();
        let area_id = *area_ids.entry(area.clone()).or_insert(next_id);
        if area_id == next_id {
            for (column, value) in areas.iter_mut().zip(area) {
                column.push(value);
            }
        }

        let accuracy = match row.text("accuracy") {
            "" => String::new(),
            _ => number("accuracy"),
        };
        let values = ["datum", "code", "name"]
            .map(|column| row.text(column).to_string())
            .into_iter()
            .chain(towgs84.map(format_number))
            .chain([accuracy, area_id.to_string()]);
        for (column, value) in shifts.iter_mut().zip(values) {
            column.push(value);
        }
    }

    let columns: Vec<String> = (shifts.iter().chain(&areas))
        .map(|column| column.join("\t"))
        .collect();
    let text = columns.join("\n");
    let options = zopfli::Options {
        iteration_count: NonZeroU64::new(15).unwrap(),
        ..Default::default()
    };
    let mut deflated = Vec::new();
    zopfli::compress(
        options,
        zopfli::Format::Deflate,
        text.as_bytes(),
        &mut deflated,
    )
    .unwrap();

    check(&Table::new(&deflated), &rows);
    fs::write(OUTPUT, &deflated).unwrap();
    println!(
        "Generated {OUTPUT}: {} transformations, {} areas, {} bytes -> {} bytes deflated",
        shifts[0].len(),
        areas[0].len(),
        text.len(),
        deflated.len(),
    );
}

/// Check that the reader gives back every transformation.
fn check(table: &Table, rows: &[Row]) {
    let mut expected = 0;
    for row in rows {
        let Some(towgs84) = row.towgs84() else {
            continue;
        };
        expected += 1;
        let number = |column| row.text(column).parse::<f64>().unwrap();
        let code = number("code") as i32;
        let shift = table
            .of_datum(number("datum") as i32)
            .find(|shift| shift.code == code)
            .unwrap_or_else(|| panic!("EPSG:{code} is missing"));
        assert_eq!(shift.name, row.text("name"));
        assert_eq!(shift.accuracy, row.text("accuracy").parse().ok());
        assert_eq!(shift.area_name, row.text("area"));
        assert_eq!(
            [shift.west, shift.south, shift.east, shift.north],
            ["west", "south", "east", "north"].map(number),
        );
        for (actual, expected) in shift.towgs84.iter().zip(towgs84) {
            assert!((actual - expected).abs() <= 1e-9, "EPSG:{code}");
        }
    }
    assert_eq!(table.shifts().len(), expected);
}
