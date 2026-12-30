pub(crate) mod reader;
mod writer;

#[cfg(test)]
mod tests;

use crate::crs::{Unit, UnitKeyword};

/// Radians per degree, to the precision EPSG publishes.
const DEGREE: f64 = 0.0174532925199433;

/// The unit that PROJJSON abbreviates to `"degree"`.
fn degree_unit() -> Unit {
    Unit {
        keyword: UnitKeyword::AngleUnit,
        name: "degree".into(),
        conversion_factor: Some(DEGREE),
        identifiers: vec![],
    }
}

/// Whether an angle in `unit` is the same number in degrees, within PROJ's
/// tolerance for unit factors. A unit without a factor is not known to be.
fn is_degree(unit: &Unit) -> bool {
    unit.conversion_factor
        .is_some_and(|factor| (factor - DEGREE).abs() <= 1e-10 * DEGREE)
}
