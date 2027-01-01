//! Tests of the GeoKey reader. The cases are from real files, all of them USGS
//! historical topographic maps, and the expected PROJ strings are from GDAL's
//! reading of the same files.

use super::*;

struct Case {
    directory: &'static [u16],
    doubles: &'static [f64],
    ascii: &'static str,
}

impl Case {
    fn parse(&self) -> Result<Crs, ParseError> {
        parse(self.directory, self.doubles, self.ascii)
    }

    fn proj_string(&self) -> String {
        self.parse().unwrap().to_proj_string().unwrap()
    }

    /// What tells the datum, which the PROJ string cannot.
    fn datum_identifiers(&self) -> Vec<Identifier> {
        let Crs::ProjectedCrs(crs) = self.parse().unwrap() else {
            panic!("expected ProjectedCrs");
        };
        let Datum::ReferenceFrame(datum) = crs.base_geodetic_crs.datum else {
            panic!("expected a reference frame");
        };
        datum.identifiers
    }
}

/// AK_Anchorage A-7 NE_353583_1979_25000_geo.tif
#[rustfmt::skip]
const TRANSVERSE_MERCATOR: Case = Case {
    directory: &[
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
    ],
    doubles: &[61.125, -149.34375, 1.0, 0.0, 0.0, 294.9786982139006, 6378206.4],
    ascii: "unnamed|NAD27|",
};

/// CO_Albany_466633_1893_125000_geo.tif
#[rustfmt::skip]
const POLYCONIC: Case = Case {
    directory: &[
        1, 1, 0, 17,
        1024, 0, 1, 1,
        1025, 0, 1, 1,
        1026, 34737, 24, 0,
        2048, 0, 1, 4267,
        2049, 34737, 6, 24,
        2054, 0, 1, 9102,
        2057, 34736, 1, 6,
        2059, 34736, 1, 5,
        3072, 0, 1, 32767,
        3074, 0, 1, 32767,
        3075, 0, 1, 22,
        3076, 0, 1, 9001,
        3080, 34736, 1, 1,
        3081, 34736, 1, 0,
        3082, 34736, 1, 3,
        3083, 34736, 1, 4,
        3092, 34736, 1, 2,
    ],
    doubles: &[37.5, -102.25, 1.0, 0.0, 0.0, 294.9786982138982, 6378206.4],
    ascii: "GCS_North_American_1927|NAD27|",
};

/// CO_Campo NE_400492_1978_24000_geo.tif
#[rustfmt::skip]
const LAMBERT_CONIC_CONFORMAL_2SP: Case = Case {
    directory: &[
        1, 1, 0, 18,
        1024, 0, 1, 1,
        1025, 0, 1, 1,
        1026, 34737, 8, 0,
        2048, 0, 1, 4267,
        2049, 34737, 6, 8,
        2054, 0, 1, 9102,
        2057, 34736, 1, 7,
        2059, 34736, 1, 6,
        3072, 0, 1, 32767,
        3074, 0, 1, 32767,
        3075, 0, 1, 8,
        3076, 0, 1, 9001,
        3078, 34736, 1, 2,
        3079, 34736, 1, 3,
        3084, 34736, 1, 1,
        3085, 34736, 1, 0,
        3086, 34736, 1, 4,
        3087, 34736, 1, 5,
    ],
    doubles: &[37.125, -102.5629999999992, 33.0, 45.0, 0.0, 0.0, 294.9786982139006, 6378206.4],
    ascii: "unnamed|NAD27|",
};

/// HI_Keawanui Bay_349451_1957_24000_geo.tif. `GeographicTypeGeoKey` is
/// missing, but the datum has a code.
#[rustfmt::skip]
const OLD_HAWAIIAN: Case = Case {
    directory: &[
        1, 1, 0, 18,
        1024, 0, 1, 1,
        1025, 0, 1, 1,
        1026, 34737, 21, 0,
        2049, 34737, 93, 21,
        2050, 0, 1, 6135,
        2054, 0, 1, 9102,
        2057, 34736, 1, 6,
        2059, 34736, 1, 7,
        2061, 34736, 1, 8,
        3072, 0, 1, 32767,
        3074, 0, 1, 32767,
        3075, 0, 1, 22,
        3076, 0, 1, 9001,
        3080, 34736, 1, 2,
        3081, 34736, 1, 1,
        3082, 34736, 1, 4,
        3083, 34736, 1, 5,
        3092, 34736, 1, 3,
    ],
    doubles: &[0.0, 20.0, -155.9375, 1.0, 0.0, 0.0, 6378206.4, 294.9786982, 0.0],
    ascii: "PCS Name = Polyconic|GCS Name = GCS_Old_Hawaiian|Datum = Old_Hawaiian|Ellipsoid = Clarke_1866|Primem = Greenwich||",
};

/// PR_Humacao NO_475504_1947_10000_geo.tif. `GeographicTypeGeoKey` is
/// 32767, but the datum has a code.
#[rustfmt::skip]
const PUERTO_RICO: Case = Case {
    directory: &[
        1, 1, 0, 19,
        1024, 0, 1, 1,
        1025, 0, 1, 1,
        1026, 34737, 8, 0,
        2048, 0, 1, 32767,
        2049, 34737, 43, 8,
        2050, 0, 1, 6139,
        2054, 0, 1, 9102,
        2057, 34736, 1, 6,
        2059, 34736, 1, 5,
        2061, 34736, 1, 7,
        3072, 0, 1, 32767,
        3074, 0, 1, 32767,
        3075, 0, 1, 22,
        3076, 0, 1, 9001,
        3080, 34736, 1, 1,
        3081, 34736, 1, 0,
        3082, 34736, 1, 3,
        3083, 34736, 1, 4,
        3092, 34736, 1, 2,
    ],
    doubles: &[18.1875, -65.8435, 1.0, 0.0, 0.0, 294.978698213898, 6378206.4, 0.0],
    ascii: "unnamed|GCS Name = Puerto Rico|Primem = Greenwich||",
};

#[test]
fn transverse_mercator() {
    assert_eq!(
        TRANSVERSE_MERCATOR.proj_string(),
        "+proj=tmerc +lat_0=61.125 +lon_0=-149.34375 +k=1 +x_0=0 +y_0=0 +datum=NAD27 +units=m +no_defs +type=crs"
    );
}

#[test]
fn polyconic() {
    assert_eq!(
        POLYCONIC.proj_string(),
        "+proj=poly +lat_0=37.5 +lon_0=-102.25 +x_0=0 +y_0=0 +datum=NAD27 +units=m +no_defs +type=crs"
    );
}

#[test]
fn lambert_conic_conformal_2sp() {
    assert_eq!(
        LAMBERT_CONIC_CONFORMAL_2SP.proj_string(),
        "+proj=lcc +lat_0=37.125 +lon_0=-102.562999999999 +lat_1=33 +lat_2=45 +x_0=0 +y_0=0 +datum=NAD27 +units=m +no_defs +type=crs"
    );
}

#[test]
fn polyconic_with_datum_code() {
    assert_eq!(
        OLD_HAWAIIAN.proj_string(),
        "+proj=poly +lat_0=20 +lon_0=-155.9375 +x_0=0 +y_0=0 +ellps=clrk66 +units=m +no_defs +type=crs"
    );
    assert_eq!(OLD_HAWAIIAN.datum_identifiers(), [Identifier::epsg(6135)]);
}

#[test]
fn polyconic_with_user_defined_geographic_crs() {
    assert_eq!(
        PUERTO_RICO.proj_string(),
        "+proj=poly +lat_0=18.1875 +lon_0=-65.8435 +x_0=0 +y_0=0 +ellps=clrk66 +units=m +no_defs +type=crs"
    );
    assert_eq!(PUERTO_RICO.datum_identifiers(), [Identifier::epsg(6139)]);
}

/// False easting and northing are in the linear unit of the CRS.
#[test]
fn us_survey_foot() {
    let mut directory = LAMBERT_CONIC_CONFORMAL_2SP.directory.to_vec();
    let mut doubles = LAMBERT_CONIC_CONFORMAL_2SP.doubles.to_vec();
    for entry in directory[4..].as_chunks_mut::<4>().0 {
        match entry[0] {
            3076 => entry[3] = 9003,
            3086 => doubles[usize::from(entry[3])] = 1000000.0,
            _ => {}
        }
    }
    let crs = parse(&directory, &doubles, LAMBERT_CONIC_CONFORMAL_2SP.ascii).unwrap();
    assert_eq!(
        crs.to_proj_string().unwrap(),
        "+proj=lcc +lat_0=37.125 +lon_0=-102.562999999999 +lat_1=33 +lat_2=45 \
         +x_0=304800.609601219 +y_0=0 +datum=NAD27 +units=us-ft +no_defs +type=crs"
    );
}

/// Falling back to the geographic CRS would take metres for degrees.
#[test]
fn projected_without_projection_is_an_error() {
    #[rustfmt::skip]
    let directory = [
        1, 1, 0, 2,
        1024, 0, 1, 1,
        2048, 0, 1, 4267,
    ];
    assert_eq!(
        parse(&directory, &[], ""),
        Err(ParseError::MissingGeoKey { key: 3075 })
    );
}

#[test]
fn truncated_tags_are_errors() {
    fn assert_invalid(directory: &[u16], doubles: &[f64], ascii: &str, what: &str) {
        let result = parse(directory, doubles, ascii);
        assert!(
            matches!(result, Err(ParseError::InvalidGeoKeys { .. })),
            "{what}: {result:?}"
        );
    }

    let Case {
        directory,
        doubles,
        ascii,
    } = OLD_HAWAIIAN;
    for len in 0..directory.len() {
        let what = format!("directory cut to {len}");
        assert_invalid(&directory[..len], doubles, ascii, &what);
    }
    for len in 0..doubles.len() {
        let what = format!("doubles cut to {len}");
        assert_invalid(directory, &doubles[..len], ascii, &what);
    }
    // The offset and the count are both the largest possible, each time in a
    // key that is read from that tag.
    for (key, location) in [(1024, 34735), (2057, 34736), (1026, 34737)] {
        let mut directory = directory.to_vec();
        let entry = directory[4..]
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .find(|entry| entry[0] == key)
            .unwrap();
        *entry = [key, location, u16::MAX, u16::MAX];
        assert_invalid(&directory, doubles, ascii, &format!("GeoKey {key}"));
    }
}
