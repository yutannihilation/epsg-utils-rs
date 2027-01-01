# Changelog

<!-- next-header -->
## [Unreleased] (ReleaseDate)

### New features

- **WKT1 parsing**: `parse_wkt1()` and `parse_wkt1_lossy()` parse WKT1
  strings — both the GDAL dialect (deriving from OGC 01-009) and the ESRI
  dialect (`.prj` files), detected automatically — into the same `Crs` types
  as `parse_wkt2()`, enabling WKT1 → WKT2 / PROJJSON conversion. Method and
  parameter names are mapped to their EPSG equivalents, and datum, ellipsoid,
  and unit names (e.g. `D_NAD_1983_2011`) are restored to official EPSG names
  via embedded alias tables; CRS names are kept as written. The strict
  `parse_wkt1()` errors on nodes that cannot be represented without data loss
  (`TOWGS84`, `EXTENSION`, `METADATA`); `parse_wkt1_lossy()` discards them.
  Omitted axes and web mercator are read as PROJ reads them. Validated by
  comparing with PROJ 9.9 on the WKT1 it writes for its EPSG and ESRI CRSs.
  Mapping tables are transcribed from
  [PROJ](https://github.com/OSGeo/PROJ) (MIT); the ESRI aliases derive from
  [projection-engine-db-doc](https://github.com/Esri/projection-engine-db-doc)
  (Apache 2.0).
- **PROJ strings**: `Crs::to_proj_string()` (also on `ProjectedCrs`,
  `GeogCrs`, `GeodCrs`, and `CompoundCrs`) writes a CRS as a PROJ string, e.g.
  `+proj=utm +zone=31 +datum=WGS84 +units=m +no_defs +type=crs`, for software
  that takes those, such as proj4rs and proj4js. The output is what PROJ
  itself writes: 8,997 of the 9,429 embedded EPSG definitions have a PROJ
  string, each byte-identical to what PROJ 9.8.1 writes for the same WKT2.
  A PROJ string holds less than WKT2: no datum shift (`+towgs84` /
  `+nadgrids`) and no axis order. It returns the new `ProjStringError` for a
  vertical CRS on its own and for projection methods PROJ has no equivalent
  of. The rules and tables are ported from
  [PROJ](https://github.com/OSGeo/PROJ) (MIT).
- **GeoTIFF GeoKeys**: `parse_geokeys()` reads the CRS of a GeoTIFF from the
  values of its tags 34735, 34736, and 34737, including a projection that has no
  EPSG code (Transverse Mercator, American Polyconic, Lambert Conic Conformal,
  Albers Equal Area, and Mercator). What it cannot read is an error, never a
  simpler CRS. It needs the `definitions` feature (#28).
- **Datum shifts**: `shifts_to_wgs84()` returns the known transformations from
  the datum of a CRS to WGS 84 as `DatumShift`s: the parameters in the
  convention of `+towgs84`, the accuracy, and the area. A datum can have several,
  and choosing one is up to the caller. The table has 833 transformations for
  399 datums from the EPSG Dataset v13.113, and adds 27 KB of embedded data. Each
  was checked to move coordinates as PROJ 9.9.1 does. A datum with another prime
  meridian, such as NTF (Paris), has the ones of the same datum on Greenwich. There
  are no grid files, no Molodensky-Badekas transformations (the only ones for Korean
  1985 and Macao 1920), and none with a full rotation matrix, which `+towgs84` only
  approximates (Saba, Sint Eustatius, and Bonaire). It needs the `definitions`
  feature (#30).
- `Crs::to_proj_string_with_towgs84()` (also on `ProjectedCrs`, `GeogCrs`,
  `GeodCrs`, and `CompoundCrs`) writes a PROJ string with a given shift to
  WGS 84, as PROJ does for a `BOUNDCRS`. For web mercator, whose string cannot
  have one, any shift but zero is an error. `to_proj_string()` is unchanged (#30).
- The crate's license is now `MIT AND Apache-2.0`, because the ESRI aliases are
  under Apache 2.0. The code itself stays MIT. See `THIRD-PARTY-LICENSES.txt`,
  which now also names the terms of use of the EPSG Dataset.

### Bug fixes

- `parse_wkt2()` no longer drops `DEFININGTRANSFORMATION`, so `to_wkt2()`
  keeps it. 162 of the embedded EPSG definitions have one (e.g. EPSG:2932).
  PROJJSON, WKT1 and PROJ strings have no counterpart, so it is dropped there
  (#20).
- `parse_projjson()` now reads a prime meridian longitude given as a bare
  number as degrees, which is what it is in PROJJSON. It was taken to be in the
  unit of the axes of the base CRS, so a meridian other than Greenwich in a CRS
  in grads came out wrong: `to_wkt2()` wrote `"longitude": 10` as
  `PRIMEM["Foo",10]`, which is 10 grads. The parsed `PrimeMeridian` now has the
  degree as its `unit` in that case, and `to_wkt2()` writes it. Nothing changes
  for a CRS in degrees.
- `to_projjson()` now writes the unit of a prime meridian whose WKT2 `PRIMEM`
  has none, if the CRS gives an angle unit other than the degree for all its
  axes (after the `AXIS` nodes, or in `BASEGEOGCRS`). Such a longitude is in
  that unit, but was written as a bare number, which is degrees. A unit on each
  `AXIS` is not used for this, as in PROJ.
- `parse_projjson()` now takes the angle unit of a `base_crs` from its latitude
  and longitude axes. It took the unit of the first axis, which is a length if
  the height comes first.

### Breaking changes

- `GeogCrs`, `GeodCrs` and `BaseGeodeticCrs` have a new public field,
  `defining_transformations`. Code that builds these structs with a struct
  literal needs to set it (an empty `Vec` keeps the old behaviour).
- `ParseError` has nine new variants (six emitted only by the WKT1 parser, three
  only by `parse_geokeys()`). The enum is not `#[non_exhaustive]`, so exhaustive
  `match`es on `ParseError` need new arms even if you never call these
  functions; code using a `_` arm or `Display` is unaffected.
- `epsg_to_wkt2()` now returns `String` instead of `&'static str`. The
  definitions are no longer embedded as compressed text but as a deduplicated
  tree (each distinct WKT2 node is stored once), and the WKT2 string is built
  from it on each call, with the same output as before. This shrinks the
  embedded data from 617 KB to 169 KB. The first lookup now inflates all
  definitions at once (about 3 ms and 1 MB of memory) instead of one chunk of
  64; a lookup then takes about 1 µs, and the text it returns is no longer kept
  in memory for the life of the process (#21, which replaces the smaller index
  of #18).
- `epsg_to_projjson()` now returns `String` instead of `&'static str`. PROJJSON
  is no longer embedded in the crate; it is converted from the WKT2
  definition on each call, with the same output as before. This removes about
  700 KB of embedded data (#17).
- The `wkt2-definitions` and `projjson-definitions` features are merged into a
  single `definitions` feature (enabled by default), which enables both
  `epsg_to_wkt2()` and `epsg_to_projjson()`.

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
