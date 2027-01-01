# Changelog

<!-- next-header -->
## [Unreleased] (ReleaseDate)

## [v0.0.5] (2027-01-01)

### New features

#### WKT1 parsing

`parse_wkt1()` parses a WKT1 string into the same `Crs` types as `parse_wkt2()`,
so WKT1 can now be converted to WKT2 or PROJJSON. It reads both the GDAL dialect
(which derives from OGC 01-009) and the ESRI dialect (`.prj` files), and detects
which one it is.

```rust
// An ESRI .prj string
let crs = epsg_utils::parse_wkt1(
    r#"GEOGCS["GCS_NAD_1983_2011",
        DATUM["D_NAD_1983_2011",SPHEROID["GRS_1980",6378137.0,298.257222101]],
        PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]]"#,
)
.unwrap();

println!("{}", crs.to_wkt2());
// GEOGCRS["NAD 1983 2011",
//     DATUM["NAD83 (National Spatial Reference System 2011)",
//         ELLIPSOID["GRS 1980",6378137,298.257222101,ID["EPSG",7019]],
//         ID["EPSG",1116]],
//     PRIMEM["Greenwich",0,ANGLEUNIT["degree",0.0174532925199433]],
//     CS[ellipsoidal,2],
//     AXIS["Longitude (lon)",east,ORDER[1]],
//     AXIS["Latitude (lat)",north,ORDER[2]],
//     ANGLEUNIT["degree",0.0174532925199433]]
// (on one line; wrapped here)
```

- Method and parameter names are mapped to their EPSG equivalents. Datum,
  ellipsoid, and unit names (e.g. `D_NAD_1983_2011`) are restored to the official
  EPSG names by embedded alias tables. The name of the CRS itself is not looked
  up.
- `parse_wkt1()` is strict: a node that WKT2 cannot hold (`TOWGS84`, `EXTENSION`,
  `METADATA`) is an error. `parse_wkt1_lossy()` discards such nodes instead
  (see below).
- Omitted axes and web mercator are read as PROJ reads them.
- Validated by comparing with PROJ 9.9 on the WKT1 it writes for its EPSG and
  ESRI CRSs.
- The mapping tables are transcribed from [PROJ](https://github.com/OSGeo/PROJ)
  (MIT). The ESRI aliases derive from
  [projection-engine-db-doc](https://github.com/Esri/projection-engine-db-doc)
  (Apache 2.0).

```rust
let wkt1 = r#"GEOGCS["Tokyo",
    DATUM["Tokyo",SPHEROID["Bessel 1841",6377397.155,299.1528128],
        TOWGS84[-146.414,507.337,680.507,0,0,0,0]],
    PRIMEM["Greenwich",0],UNIT["degree",0.0174532925199433]]"#;

println!("{}", epsg_utils::parse_wkt1(wkt1).unwrap_err());
// WKT1 node 'TOWGS84' at position 91 cannot be represented without data loss
// (use parse_wkt1_lossy to discard it)

let crs = epsg_utils::parse_wkt1_lossy(wkt1).unwrap();
assert_eq!(crs.to_epsg(), None);
```

#### PROJ strings

`Crs::to_proj_string()` (also on `ProjectedCrs`, `GeogCrs`, `GeodCrs`, and
`CompoundCrs`) writes a CRS as a PROJ string, for software that takes those, such
as proj4rs and proj4js.

```rust
let proj_string = |code| {
    let wkt2 = epsg_utils::epsg_to_wkt2(code).unwrap();
    epsg_utils::parse_wkt2(&wkt2).unwrap().to_proj_string()
};

// WGS 84 / UTM zone 31N
assert_eq!(
    proj_string(32631).unwrap(),
    "+proj=utm +zone=31 +datum=WGS84 +units=m +no_defs +type=crs"
);
// JGD2024 / Japan Plane Rectangular CS X
assert_eq!(
    proj_string(6678).unwrap(),
    "+proj=tmerc +lat_0=40 +lon_0=140.833333333334 +k=0.9999 +x_0=0 +y_0=0 \
     +ellps=GRS80 +units=m +no_defs +type=crs"
);
// EGM96 height
assert_eq!(
    proj_string(5773).unwrap_err().to_string(),
    "a vertical CRS on its own cannot be written as a PROJ string"
);
```

- The output is what PROJ itself writes: 8,997 of the 9,429 embedded EPSG
  definitions have a PROJ string, each byte-identical to what PROJ 9.8.1 writes
  for the same WKT2.
- A PROJ string holds less than WKT2: no datum shift (`+towgs84` / `+nadgrids`;
  see [below](#datum-shifts-to-wgs-84) for how to add one) and no axis order.
- It returns the new `ProjStringError` for a vertical CRS on its own and for
  projection methods that PROJ has no equivalent of.
- The rules and tables are ported from [PROJ](https://github.com/OSGeo/PROJ)
  (MIT).

#### GeoTIFF GeoKeys

`parse_geokeys()` reads the CRS of a GeoTIFF from the values of its tags 34735,
34736, and 34737 (#28). Reading the tags from the file is up to the caller.

```rust
// A USGS historical topographic map of Anchorage: a Transverse Mercator
// projection of NAD27 (EPSG:4267) that has no EPSG code of its own.
#[rustfmt::skip]
let directory = [ // tag 34735
    1, 1, 0, 17,
    1024, 0, 1, 1,
    1025, 0, 1, 1,
    1026, 34737, 8, 0,
    2048, 0, 1, 4267,
    2049, 34737, 6, 8,
    2054, 0, 1, 9102,
    2057, 34736, 1, 6,
    2059, 34736, 1, 5,
    3072, 0, 1, 32767,
    3074, 0, 1, 32767,
    3075, 0, 1, 1,
    3076, 0, 1, 9001,
    3080, 34736, 1, 1,
    3081, 34736, 1, 0,
    3082, 34736, 1, 3,
    3083, 34736, 1, 4,
    3092, 34736, 1, 2,
];
let doubles = [61.125, -149.34375, 1.0, 0.0, 0.0, 294.9786982139006, 6378206.4]; // tag 34736
let ascii = "unnamed|NAD27|"; // tag 34737

let crs = epsg_utils::parse_geokeys(&directory, &doubles, ascii).unwrap();

assert_eq!(crs.to_epsg(), None);
assert_eq!(
    crs.to_proj_string().unwrap(),
    "+proj=tmerc +lat_0=61.125 +lon_0=-149.34375 +k=1 +x_0=0 +y_0=0 +datum=NAD27 \
     +units=m +no_defs +type=crs"
);
```

- A projection that has no EPSG code can be Transverse Mercator, American
  Polyconic, Lambert Conic Conformal, Albers Equal Area, or Mercator.
- What it cannot read is an error, never a simpler CRS.
- It needs the `definitions` feature.

#### Datum shifts to WGS 84

`shifts_to_wgs84()` returns the known transformations from the datum of a CRS to
WGS 84 as `DatumShift`s: the parameters in the convention of `+towgs84`, the
accuracy, and the area. `Crs::to_proj_string_with_towgs84()` (also on
`ProjectedCrs`, `GeogCrs`, `GeodCrs`, and `CompoundCrs`) writes a PROJ string
with the chosen one, as PROJ does for a `BOUNDCRS` (#30).

```rust
// Tokyo / Japan Plane Rectangular CS IX
let crs = epsg_utils::parse_wkt2(&epsg_utils::epsg_to_wkt2(30169).unwrap()).unwrap();

let shifts = epsg_utils::shifts_to_wgs84(&crs);
for s in &shifts {
    println!("{}: {} ({:?} m), {}", s.code, s.name, s.accuracy, s.area_name);
}
// 1230: Tokyo to WGS 84 (1) (Some(29.0) m), Asia - Japan and South Korea
// 1231: Tokyo to WGS 84 (2) (Some(13.0) m), Japan - onshore mainland and adjacent islands
// 1232: Tokyo to WGS 84 (3) (Some(13.0) m), South Korea - onshore
// 1233: Tokyo to WGS 84 (4) (Some(29.0) m), Japan - Okinawa
// 1305: Tokyo to WGS 84 (5) (Some(4.0) m), South Korea - onshore
// 15484: Tokyo to WGS 84 (108) (Some(9.0) m), Japan - onshore

let shift = shifts.iter().find(|s| s.code == 15484).unwrap();
assert_eq!(
    crs.to_proj_string_with_towgs84(shift.towgs84).unwrap(),
    "+proj=tmerc +lat_0=36 +lon_0=139.833333333334 +k=0.9999 +x_0=0 +y_0=0 +ellps=bessel \
     +towgs84=-146.414,507.337,680.507,0,0,0,0 +units=m +no_defs +type=crs"
);
```

- A datum can have several transformations, and choosing one is up to the
  caller.
- The table has 833 transformations for 399 datums from the EPSG Dataset
  v13.113, and adds 27 KB of embedded data. Each was checked to move coordinates
  as PROJ 9.9.1 does.
- A datum with another prime meridian, such as NTF (Paris), has the ones of the
  same datum on Greenwich.
- There are no grid files, no Molodensky-Badekas transformations (the only ones
  for Korean 1985 and Macao 1920), and none with a full rotation matrix, which
  `+towgs84` only approximates (Saba, Sint Eustatius, and Bonaire).
- For web mercator, whose PROJ string cannot have a shift, any shift but zero is
  an error in `to_proj_string_with_towgs84()`. `to_proj_string()` is unchanged.
- `shifts_to_wgs84()` needs the `definitions` feature.

#### License

The crate's license is now `MIT AND Apache-2.0`, because the ESRI aliases are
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
[Unreleased]: https://github.com/yutannihilation/epsg-utils-rs/compare/v0.0.5...HEAD
[v0.0.5]: https://github.com/yutannihilation/epsg-utils-rs/compare/v0.0.4...v0.0.5
[v0.0.4]: https://github.com/yutannihilation/epsg-utils-rs/compare/v0.0.3...v0.0.4
[v0.0.3]: https://github.com/yutannihilation/epsg-utils-rs/compare/v0.0.2...v0.0.3
[v0.0.2]: https://github.com/yutannihilation/rusqlite-gpkg/compare/v0.0.1...v0.0.2
