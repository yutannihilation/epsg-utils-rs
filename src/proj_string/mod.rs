//! Writer for PROJ strings, as taken by proj4rs, proj4js, and older software.

pub(crate) mod mappings;
pub(crate) mod mappings_data;
mod writer;

#[cfg(test)]
mod tests;
