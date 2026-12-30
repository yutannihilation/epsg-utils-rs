pub(crate) mod reader;
mod writer;

#[cfg(test)]
mod tests;

use crate::crs::Unit;

/// Whether `longitude` in `unit` is the same angle as `longitude` degrees,
/// which is what PROJJSON takes a longitude without a unit to be in. Zero is
/// the same in any unit.
fn same_in_degrees(longitude: f64, unit: &Unit) -> bool {
    longitude == 0.0 || unit.is_degree()
}
