//! Parser for WKT1, covering the GDAL dialect (deriving from OGC 01-009) and
//! the ESRI dialect (as written to `.prj` files).

pub(crate) mod esri_alias_data;
pub(crate) mod mappings;
pub(crate) mod mappings_data;
mod parser;

#[cfg(feature = "definitions")]
pub(crate) use parser::strip_ensemble_suffix;
pub(crate) use parser::{
    WEB_MERCATOR_NAMES, esri_geodetic_datum_code, known_prime_meridian_degrees, parse,
    sexagesimal_prime_meridian_degrees,
};

#[cfg(test)]
mod tests;
