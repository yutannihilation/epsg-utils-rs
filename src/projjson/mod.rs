pub(crate) mod reader;
mod writer;

#[cfg(test)]
mod tests;

use crate::crs::{CoordinateSystem, CsType, Unit};

/// The unit of the latitude and longitude axes of an ellipsoidal coordinate
/// system, which is also that of a prime meridian that gives none. The height
/// axis of a 3D one has a unit of length, and need not come last.
fn ellipsoidal_angle_unit(cs: &CoordinateSystem) -> Option<&Unit> {
    if cs.cs_type != CsType::Ellipsoidal {
        return None;
    }
    let is_height = |direction: &str| {
        direction.eq_ignore_ascii_case("up") || direction.eq_ignore_ascii_case("down")
    };
    cs.axes
        .iter()
        .find(|axis| !is_height(&axis.direction))
        .and_then(|axis| axis.unit.as_ref())
        .or(cs.cs_unit.as_ref())
}

/// Whether `longitude` in `unit` is the same angle as `longitude` degrees,
/// which is what PROJJSON takes a longitude without a unit to be in. Zero is
/// the same in any unit.
fn same_in_degrees(longitude: f64, unit: &Unit) -> bool {
    longitude == 0.0 || unit.is_degree()
}
