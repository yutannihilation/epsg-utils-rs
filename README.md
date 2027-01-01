epsg-utils
==========

[![Test](https://github.com/yutannihilation/epsg-utils-rs/actions/workflows/test.yml/badge.svg)](https://github.com/yutannihilation/epsg-utils-rs/actions/workflows/test.yml)
[![crates.io](https://img.shields.io/crates/v/epsg-utils.svg)](https://crates.io/crates/epsg-utils)
[![docs.rs](https://docs.rs/epsg-utils/badge.svg)](https://docs.rs/epsg-utils)

This crate provides three main capabilities:

1. **EPSG lookup** -- look up the WKT2 or PROJJSON representation of a CRS by its EPSG code.
2. **Parsing** -- parse OGC WKT2 strings, WKT1 strings (GDAL and ESRI dialects), PROJJSON strings, or the GeoKeys of a GeoTIFF into structured Rust types.
3. **Conversion** -- convert between WKT2 and PROJJSON (and from WKT1 to either), or write a PROJ string from any of them, with a datum shift to WGS 84 if needed.

## Examples

### Look up EPSG code

```rust
// Both lookups require the "definitions" feature, which is enabled by default.

// Get WKT2 representation (built from the embedded definitions on each call)
let wkt = epsg_utils::epsg_to_wkt2(6678).unwrap();

// Get PROJJSON representation (converted from the WKT2 on each call)
let projjson = epsg_utils::epsg_to_projjson(6678).unwrap();
```

### Parse WKT2

```rust
let crs = epsg_utils::parse_wkt2(r#"PROJCRS["WGS 84 / UTM zone 31N",
    BASEGEOGCRS["WGS 84", DATUM["World Geodetic System 1984",
        ELLIPSOID["WGS 84", 6378137, 298.257223563]]],
    CONVERSION["UTM zone 31N", METHOD["Transverse Mercator"]],
    CS[Cartesian, 2],
    ID["EPSG", 32631]]"#).unwrap();

assert_eq!(crs.to_epsg(), Some(32631));
```

### Parse WKT1 (GDAL / ESRI dialect)

```rust
// An ESRI .prj string
let crs = epsg_utils::parse_wkt1(r#"PROJCS["WGS_1984_Web_Mercator_Auxiliary_Sphere",
    GEOGCS["GCS_WGS_1984",DATUM["D_WGS_1984",
        SPHEROID["WGS_1984",6378137.0,298.257223563]],
    PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]],
    PROJECTION["Mercator_Auxiliary_Sphere"],
    PARAMETER["False_Easting",0.0],PARAMETER["False_Northing",0.0],
    PARAMETER["Central_Meridian",0.0],PARAMETER["Standard_Parallel_1",0.0],
    PARAMETER["Auxiliary_Sphere_Type",0.0],UNIT["Meter",1.0]]"#).unwrap();

// Method/parameter/datum names are normalized to their EPSG equivalents,
// so the result converts cleanly to WKT2 or PROJJSON.
let wkt2 = crs.to_wkt2();
```

Datum, ellipsoid, and unit names are restored to official EPSG names via
embedded ESRI alias tables; CRS names are kept as written.

`parse_wkt1` fails on nodes that cannot be represented without data loss
(`TOWGS84`, `EXTENSION`, `METADATA`); use `parse_wkt1_lossy` to discard them
instead.

When `AXIS` is omitted, as in every ESRI `.prj` file, a `GEOGCS` is read as
longitude, latitude unless it carries an EPSG or ESRI `AUTHORITY`. This matches
PROJ.

### Parse PROJJSON

```rust
let crs = epsg_utils::parse_projjson(&projjson).unwrap();
assert_eq!(crs.name, "JGD2024 / Japan Plane Rectangular CS X");
```

### Parse GeoTIFF GeoKeys

```rust
// The values of the TIFF tags 34735, 34736, and 34737. Reading them from the
// file is up to you. This requires the "definitions" feature.
let crs = epsg_utils::parse_geokeys(&directory, &doubles, &ascii).unwrap();
```

This also reads a projection that has no EPSG code, if its method is Transverse
Mercator, American Polyconic, Lambert Conic Conformal (1SP or 2SP), Albers Equal
Area, or Mercator. Any other method is an error, and so is a projection that
cannot be read completely, or a key that contradicts the EPSG code of the CRS
or of the datum.
Vertical keys are ignored.

### Convert between WKT2 and PROJJSON

```rust
let crs = epsg_utils::parse_wkt2(wkt).unwrap();

// To PROJJSON (serde_json::Value)
let projjson_value = crs.to_projjson();

// Back to WKT2
let wkt2 = crs.to_wkt2();
```

### Write a PROJ string

For software that takes PROJ strings, such as
[proj4rs](https://crates.io/crates/proj4rs) or proj4js.

```rust
let crs = epsg_utils::parse_wkt2(&epsg_utils::epsg_to_wkt2(32631).unwrap()).unwrap();

assert_eq!(
    crs.to_proj_string().unwrap(),
    "+proj=utm +zone=31 +datum=WGS84 +units=m +no_defs +type=crs"
);
```

The string is what PROJ writes for the same CRS (`projinfo -o PROJ`). A PROJ
string holds less than WKT2 or PROJJSON:

- **No datum shift.** Only WGS 84, NAD27, and NAD83 are named (`+datum=`).
  Any other datum is reduced to its ellipsoid (`+ellps=GRS80`), with no
  `+towgs84` or `+nadgrids`, because a CRS definition does not say how to get
  to WGS 84. Transforming between two such strings changes the projection
  only and treats the datums as the same. See [below](#find-a-datum-shift) for
  how to add one.
- **No axis order.** Coordinates are easting, northing (or longitude,
  latitude in degrees), whatever order the CRS defines.
- **Not every CRS.** `to_proj_string()` returns an error for a vertical CRS on
  its own and for projection methods that PROJ has no `+proj=` for. Of the
  9,429 embedded EPSG definitions, 8,997 have a PROJ string; nearly all the
  rest are vertical CRSs.

### Find a datum shift

A CRS definition does not say how its datum relates to WGS 84, so software that
takes PROJ strings also needs a shift (`+towgs84`) to transform between datums.
`shifts_to_wgs84()` returns the ones in the EPSG Dataset.

```rust
let crs = epsg_utils::parse_wkt2(&epsg_utils::epsg_to_wkt2(30169).unwrap()).unwrap();

// Requires the "definitions" feature.
let shifts = epsg_utils::shifts_to_wgs84(&crs);
let shift = shifts.iter().find(|s| s.code == 15484).unwrap();
assert_eq!(shift.name, "Tokyo to WGS 84 (108)");
assert_eq!(shift.accuracy, Some(9.0));

assert_eq!(
    crs.to_proj_string_with_towgs84(shift.towgs84).unwrap(),
    "+proj=tmerc +lat_0=36 +lon_0=139.833333333334 +k=0.9999 +x_0=0 +y_0=0 +ellps=bessel \
     +towgs84=-146.414,507.337,680.507,0,0,0,0 +units=m +no_defs +type=crs"
);
```

- **Choosing one is up to you.** A datum can have a shift per region (30 for
  NAD27). Each comes with its accuracy and the name and bounding box of its area.
- **An empty result means "unknown", not "no shift needed".** Many modern datums
  that are close to WGS 84, such as ITRF2014, have none.
- **Other prime meridians are fine.** NTF (Paris) has the shifts of NTF, because
  the PROJ string has `+pm=paris` as well. The bounding boxes count from Greenwich.
- **Write zeros too.** proj4rs applies no datum shift, without an error, unless
  both the source and the destination have a `+towgs84`.
- **No grid files.** In many places, they are needed for better accuracy.
- **No Molodensky-Badekas transformations.** They rotate around a pivot point,
  which `+towgs84` has no parameters for. Korean 1985 and Macao 1920 have no
  other transformation, so their result is empty. PSAD56, La Canoa, LUREF, Egypt
  1907, Katanga 1955, and Ocotepeque 1935 have others, but miss one or two.
- **No full-matrix rotations**, which `+towgs84` only approximates. The results
  for Saba, Sint Eustatius, and Bonaire are empty.

## EPSG Dataset

The data in this crate is based on the EPSG Dataset v13.113. It includes 9,429
CRS definitions (engineering CRS and derived projected CRS are not supported) and
833 datum shifts.

The EPSG Dataset is owned by the [International Association of Oil & Gas
Producers (IOGP)](https://www.iogp.org/). The source files were
downloaded from <https://epsg.org/download-dataset.html>. See
[generate-definitions](https://github.com/yutannihilation/epsg-utils-rs/tree/main/generate-definitions)
for how to update them to a new version.

The data is not under the license of this crate, but under the [EPSG Dataset Terms
of Use](https://epsg.org/terms-of-use.html), which also apply to what you pass on.
It comes without warranty. Of the datum shifts, this crate changed the signs of the
rotations and the units where needed, as the terms permit.

## Tables and rules from PROJ

The WKT1 parser and the PROJ string writer embed two kinds of static tables:

- Projection method / parameter name mappings, and the ellipsoids, units, and
  prime meridians that PROJ strings name, transcribed from
  [PROJ](https://github.com/OSGeo/PROJ) (MIT License). The PROJ string writer
  also follows PROJ's rules for writing them.
- ESRI object-name aliases (datum, ellipsoid, unit names) extracted from
  PROJ's `esri.sql`, which is derived from ESRI's
  [projection-engine-db-doc](https://github.com/Esri/projection-engine-db-doc)
  (Apache License 2.0).

Their copyright notices and license texts are in
[THIRD-PARTY-LICENSES.txt](https://github.com/yutannihilation/epsg-utils-rs/blob/main/THIRD-PARTY-LICENSES.txt).

## References

- OGC GeoTIFF 1.1: https://docs.ogc.org/is/19-008r4/19-008r4.html
- OGC WKT2: https://www.ogc.org/standards/wkt-crs/
- PROJJSON: https://proj.org/en/stable/specifications/projjson.html
  - v0.7: https://proj.org/en/latest/schemas/v0.7/projjson.schema.json

## Prior work

- [@developmentseed/epsg](https://github.com/developmentseed/deck.gl-raster/tree/main/packages/epsg): This gives me most of the ideas, from the existence of EPSG dataset and including gzip-compressed data.
- [crs-definitions](https://crates.io/crates/crs-definitions)
- [epsg](https://crates.io/crates/epsg)
