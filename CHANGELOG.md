# Changelog

<!-- next-header -->
## [Unreleased] (ReleaseDate)

## [v0.0.4] (2026-12-24)

- Update the EPSG Dataset to v13.113 (#14)
- Fix PROJJSON that PROJ rejected: `base_crs` of projected and derived vertical
  CRSs now has a `coordinate_system`. This applies to both `to_projjson()` and
  `epsg_to_projjson()`.
- `parse_projjson()` now reads the angle unit of `base_crs`.
- `to_projjson()` now writes the implied unit (degree, metre, or unity) of a WKT2
  `PARAMETER` that has no unit. PROJ rejected the PROJJSON without it.

## [v0.0.3] (2026-07-13)

- Update the EPSG Dataset to v12.057

## [v0.0.2] (2026-04-22)

- Update the EPSG Dataset to v12.055

## v0.0.1 (2026-04-05)

- Initial release

<!-- next-url -->
[Unreleased]: https://github.com/yutannihilation/epsg-utils-rs/compare/v0.0.4...HEAD
[v0.0.4]: https://github.com/yutannihilation/epsg-utils-rs/compare/v0.0.3...v0.0.4
[v0.0.3]: https://github.com/yutannihilation/epsg-utils-rs/compare/v0.0.2...v0.0.3
[v0.0.2]: https://github.com/yutannihilation/rusqlite-gpkg/compare/v0.0.1...v0.0.2
