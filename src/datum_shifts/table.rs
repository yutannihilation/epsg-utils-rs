//! Reader for the table of transformations to WGS 84.
//!
//! This file is also compiled into `generate-definitions`, which uses it to
//! check the file it writes. It must depend on nothing but `std` and `flate2`.
//!
//! # Format
//!
//! The file is one raw DEFLATE stream of UTF-8 text. Each line is one column,
//! with its values separated by tabs; values of a kind compress better next to
//! each other. First come the columns of the shifts, in ascending order of the
//! datum and then of their own code:
//!
//! ```text
//! the EPSG code of the datum
//! the EPSG code of the transformation
//! the name
//! dx, dy, dz, rx, ry, rz, ds (seven lines)
//! the accuracy, empty if unknown
//! the area, as an index in the columns below
//! ```
//!
//! and then those of the distinct areas:
//!
//! ```text
//! the name
//! west, south, east, north (four lines)
//! ```

use std::io::Read as _;

use flate2::read::DeflateDecoder;

/// A transformation from a geodetic datum to WGS 84, as found by
/// [`shifts_to_wgs84`](crate::shifts_to_wgs84).
#[derive(Debug, Clone, PartialEq)]
pub struct DatumShift {
    /// The EPSG code of the transformation, e.g. 1175. 0 for the shift of
    /// WGS 84 to itself, which is not an EPSG transformation.
    pub code: i32,
    /// The name of the transformation, e.g. "NAD27 to WGS 84 (6)".
    pub name: String,
    /// dx, dy, dz (metres), rx, ry, rz (arc-seconds), and ds (parts per
    /// million), in the convention of `+towgs84` (Position Vector).
    pub towgs84: [f64; 7],
    /// The accuracy in metres.
    pub accuracy: Option<f64>,
    /// The name of the area in which the transformation is valid, e.g.
    /// "USA - CONUS west of Mississippi River - onshore".
    pub area_name: String,
    /// The western bound of the area's bounding box in degrees. It is greater
    /// than `east` if the box crosses the antimeridian.
    pub west: f64,
    /// The southern bound of the area's bounding box in degrees.
    pub south: f64,
    /// The eastern bound of the area's bounding box in degrees.
    pub east: f64,
    /// The northern bound of the area's bounding box in degrees.
    pub north: f64,
}

/// The inflated table.
pub(crate) struct Table {
    /// Each shift with the EPSG code of its datum, which is ascending.
    shifts: Vec<(i32, DatumShift)>,
}

impl Table {
    /// Inflate and read a table.
    ///
    /// # Panics
    ///
    /// Panics if `deflated` is not a table that `generate-definitions` wrote.
    /// It is only ever called with the embedded file.
    pub(crate) fn new(deflated: &[u8]) -> Self {
        let mut text = String::new();
        DeflateDecoder::new(deflated)
            .read_to_string(&mut text)
            .expect("the table of datum shifts is valid");

        let mut columns = text.lines().map(|line| line.split('\t'));
        let mut column = || columns.next().expect("the table has all columns");
        let (datums, mut codes, mut names) = (column(), column(), column());
        let mut towgs84: [_; 7] = std::array::from_fn(|_| column());
        let (mut accuracies, mut areas) = (column(), column());
        let area_names: Vec<&str> = column().collect();
        let bounds: [Vec<f64>; 4] = std::array::from_fn(|_| column().map(parse).collect());

        let shifts = datums
            .map(|datum| {
                let accuracy = next(&mut accuracies);
                let area: usize = parse(next(&mut areas));
                let [west, south, east, north] = bounds.each_ref().map(|bound| bound[area]);
                let shift = DatumShift {
                    code: parse(next(&mut codes)),
                    name: next(&mut names).to_string(),
                    towgs84: towgs84.each_mut().map(|values| parse(next(values))),
                    accuracy: (!accuracy.is_empty()).then(|| parse(accuracy)),
                    area_name: area_names[area].to_string(),
                    west,
                    south,
                    east,
                    north,
                };
                (parse(datum), shift)
            })
            .collect();
        Table { shifts }
    }

    /// The shifts of an EPSG geodetic datum, in ascending order of their codes.
    pub(crate) fn of_datum(&self, code: i32) -> impl Iterator<Item = &DatumShift> {
        let start = self.shifts.partition_point(|(datum, _)| *datum < code);
        self.shifts[start..]
            .iter()
            .take_while(move |(datum, _)| *datum == code)
            .map(|(_, shift)| shift)
    }

    /// Every shift with the EPSG code of its datum.
    #[allow(dead_code)] // for the tests and generate-definitions
    pub(crate) fn shifts(&self) -> &[(i32, DatumShift)] {
        &self.shifts
    }
}

fn next<'a>(column: &mut std::str::Split<'a, char>) -> &'a str {
    column.next().expect("the columns are equally long")
}

fn parse<T: std::str::FromStr>(value: &str) -> T {
    value.parse().ok().expect("the table holds valid numbers")
}
