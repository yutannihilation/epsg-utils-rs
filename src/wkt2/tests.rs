#[cfg(test)]
mod tests {
    use crate::parse_wkt2;

    /// Parse WKT2, emit it back, parse again, and assert the two structs are equal.
    fn assert_roundtrip(wkt: &str) {
        let parsed = parse_wkt2(wkt).unwrap();
        let emitted = parsed.to_string();
        let reparsed = parse_wkt2(&emitted)
            .unwrap_or_else(|e| panic!("Failed to re-parse emitted WKT2:\n{emitted}\nError: {e}"));
        assert_eq!(
            parsed, reparsed,
            "Round-trip mismatch.\nOriginal:\n{wkt}\nEmitted:\n{emitted}"
        );
    }

    #[test]
    fn roundtrip_minimal() {
        assert_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian, 2]]"#,
        );
    }

    #[test]
    fn roundtrip_full_utm() {
        assert_roundtrip(
            r#"PROJCRS["WGS 84 / UTM zone 31N",
                BASEGEOGCRS["WGS 84",
                    DATUM["World Geodetic System 1984",
                        ELLIPSOID["WGS 84",6378137,298.257223563,LENGTHUNIT["metre",1]]]],
                CONVERSION["UTM zone 31N",
                    METHOD["Transverse Mercator",ID["EPSG",9807]],
                    PARAMETER["Latitude of natural origin",0,
                        ANGLEUNIT["degree",0.0174532925199433],ID["EPSG",8801]],
                    PARAMETER["Longitude of natural origin",3,
                        ANGLEUNIT["degree",0.0174532925199433],ID["EPSG",8802]],
                    PARAMETER["Scale factor at natural origin",0.9996,
                        SCALEUNIT["unity",1],ID["EPSG",8805]],
                    PARAMETER["False easting",500000,
                        LENGTHUNIT["metre",1],ID["EPSG",8806]],
                    PARAMETER["False northing",0,
                        LENGTHUNIT["metre",1],ID["EPSG",8807]]],
                CS[Cartesian,2],
                    AXIS["easting (E)",east,ORDER[1]],
                    AXIS["northing (N)",north,ORDER[2]],
                    LENGTHUNIT["metre",1],
                ID["EPSG",32631]]"#,
        );
    }

    #[test]
    fn roundtrip_with_axes_units() {
        assert_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["WGS 84", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2],
                    AXIS["easting",east,LENGTHUNIT["metre",1]],
                    AXIS["northing",north,LENGTHUNIT["metre",1]]]"#,
        );
    }

    #[test]
    fn roundtrip_ellipsoidal_cs() {
        assert_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["WGS 84", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[ellipsoidal,2],
                    AXIS["latitude",north,ORDER[1],ANGLEUNIT["degree",0.0174532925199433]],
                    AXIS["longitude",east,ORDER[2],ANGLEUNIT["degree",0.0174532925199433]]]"#,
        );
    }

    #[test]
    fn roundtrip_with_meridian() {
        assert_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["WGS 84", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2],
                    AXIS["x",north,MERIDIAN[90,ANGLEUNIT["degree",0.0174532925199433]]],
                    AXIS["y",north,MERIDIAN[0,ANGLEUNIT["degree",0.0174532925199433]]]]"#,
        );
    }

    #[test]
    fn roundtrip_bearing_and_range() {
        assert_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2],
                    AXIS["x",clockwise,BEARING[90],ORDER[1],AXISMINVALUE[0],AXISMAXVALUE[360],RANGEMEANING[wraparound]],
                    AXIS["y",clockwise,BEARING[0],ORDER[2]]]"#,
        );
    }

    #[test]
    fn roundtrip_dynamic_crs() {
        assert_roundtrip(
            r#"PROJCRS["test",
                BASEGEODCRS["WGS 84",
                    DYNAMIC[FRAMEEPOCH[2010]],
                    DATUM["World Geodetic System 1984",
                        ELLIPSOID["WGS 84",6378137,298.257223563]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );
    }

    #[test]
    fn roundtrip_dynamic_with_model() {
        assert_roundtrip(
            r#"PROJCRS["test",
                BASEGEODCRS["NAD83",
                    DYNAMIC[FRAMEEPOCH[2010],MODEL["NAD83(CSRS)v6 velocity grid"]],
                    DATUM["NAD83",ELLIPSOID["GRS 1980",6378137,298.257222101]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );
    }

    #[test]
    fn roundtrip_datum_with_anchor() {
        assert_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["Tananarive 1925",
                    GEODETICDATUM["Tananarive 1925",
                        ELLIPSOID["International 1924",6378388,297,LENGTHUNIT["metre",1]],
                        ANCHOR["Tananarive observatory"]],
                    PRIMEM["Paris",2.5969213,ANGLEUNIT["grad",0.015707963267949]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );
    }

    #[test]
    fn roundtrip_datum_with_anchor_epoch() {
        assert_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["NAD83",
                    DATUM["NAD83 (NSRS2011)",
                        ELLIPSOID["GRS 1980",6378137,298.257222101,LENGTHUNIT["metre",1]],
                        ANCHOREPOCH[2010]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );
    }

    #[test]
    fn roundtrip_trf_keyword() {
        assert_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["WGS 84",
                    TRF["World Geodetic System 1984",
                        ELLIPSOID["WGS 84",6378388,298.257223563,LENGTHUNIT["metre",1]]],
                    PRIMEM["Greenwich",0]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );
    }

    #[test]
    fn roundtrip_geodetic_datum_ensemble() {
        assert_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["WGS 84",
                    ENSEMBLE["WGS 84 ensemble",
                        MEMBER["WGS 84 (TRANSIT)"],
                        MEMBER["WGS 84 (G730)",ID["EPSG",1152]],
                        MEMBER["WGS 84 (G834)"],
                        ELLIPSOID["WGS 84",6378137,298.2572236,LENGTHUNIT["metre",1]],
                        ENSEMBLEACCURACY[2]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );
    }

    #[test]
    fn roundtrip_vertical_datum_ensemble() {
        assert_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["x",
                    ENSEMBLE["EVRS ensemble",
                        MEMBER["EVRF2000"],
                        MEMBER["EVRF2007"],
                        ENSEMBLEACCURACY[0.01]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );
    }

    #[test]
    fn roundtrip_base_crs_with_unit_and_id() {
        assert_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["WGS 84",
                    DATUM["WGS 1984",ELLIPSOID["WGS 84",6378137,298.257223563]],
                    ANGLEUNIT["degree",0.0174532925199433],
                    ID["EPSG",4326]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );
    }

    #[test]
    fn roundtrip_cs_with_id() {
        assert_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2,ID["EPSG",4400]],
                    AXIS["easting",east],
                    AXIS["northing",north],
                    LENGTHUNIT["metre",1]]"#,
        );
    }

    #[test]
    fn roundtrip_usage_and_remark() {
        assert_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2],
                USAGE[SCOPE["Engineering survey"],AREA["Netherlands"]],
                USAGE[SCOPE["Cadastre"],AREA["Germany"]],
                ID["EPSG",32631],
                REMARK["This is a test CRS"]]"#,
        );
    }

    #[test]
    fn roundtrip_usage_with_bbox() {
        assert_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2],
                USAGE[SCOPE["Cadastre"],AREA["Finland"],BBOX[60.36,26.5,70.05,27.5]]]"#,
        );
    }

    #[test]
    fn roundtrip_usage_with_vertical_extent() {
        assert_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2],
                USAGE[SCOPE["Offshore"],VERTICALEXTENT[-1000,0,LENGTHUNIT["metre",1]]]]"#,
        );
    }

    #[test]
    fn roundtrip_usage_with_temporal_dates() {
        assert_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2],
                USAGE[SCOPE["Spatial referencing"],TIMEEXTENT[1976-01,2001-04]]]"#,
        );
    }

    #[test]
    fn roundtrip_usage_with_temporal_quoted() {
        assert_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2],
                USAGE[SCOPE["Geology"],TIMEEXTENT["Jurassic","Quaternary"]]]"#,
        );
    }

    #[test]
    fn roundtrip_identifier_with_version_and_uri() {
        assert_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2,ID["EPSG",4400,URI["urn:ogc:def:cs:EPSG::4400"]]]]"#,
        );
    }

    #[test]
    fn roundtrip_identifier_text_with_version() {
        assert_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2,ID["Authority name","Abcd_Ef",7.1]]]"#,
        );
    }

    // -----------------------------------------------------------------------
    // GEOGCRS roundtrips
    // -----------------------------------------------------------------------

    #[test]
    fn roundtrip_geogcrs_minimal() {
        assert_roundtrip(
            r#"GEOGCRS["WGS 84",
                DATUM["World Geodetic System 1984",
                    ELLIPSOID["WGS 84",6378137,298.257223563]],
                CS[ellipsoidal,2],
                    AXIS["latitude",north],
                    AXIS["longitude",east],
                    ANGLEUNIT["degree",0.0174532925199433]]"#,
        );
    }

    #[test]
    fn roundtrip_geogcrs_with_prime_meridian() {
        assert_roundtrip(
            r#"GEOGCRS["NTF (Paris)",
                DATUM["Nouvelle Triangulation Francaise",
                    ELLIPSOID["Clarke 1880 (IGN)",6378249.2,293.4660213]],
                PRIMEM["Paris",2.5969213,ANGLEUNIT["grad",0.015707963267949]],
                CS[ellipsoidal,2],
                    AXIS["latitude",north],
                    AXIS["longitude",east],
                    ANGLEUNIT["grad",0.015707963267949]]"#,
        );
    }

    #[test]
    fn roundtrip_geogcrs_dynamic() {
        assert_roundtrip(
            r#"GEOGCRS["ITRF2014",
                DYNAMIC[FRAMEEPOCH[2010]],
                TRF["International Terrestrial Reference Frame 2014",
                    ELLIPSOID["GRS 1980",6378137,298.257222101]],
                CS[ellipsoidal,3],
                    AXIS["latitude",north],
                    AXIS["longitude",east],
                    AXIS["ellipsoidal height",up],
                    ANGLEUNIT["degree",0.0174532925199433]]"#,
        );
    }

    #[test]
    fn roundtrip_geogcrs_with_ensemble() {
        assert_roundtrip(
            r#"GEOGCRS["WGS 84",
                ENSEMBLE["WGS 84 ensemble",
                    MEMBER["WGS 84 (TRANSIT)"],
                    MEMBER["WGS 84 (G730)"],
                    ELLIPSOID["WGS 84",6378137,298.257223563],
                    ENSEMBLEACCURACY[2]],
                CS[ellipsoidal,2],
                    AXIS["latitude",north],
                    AXIS["longitude",east],
                    ANGLEUNIT["degree",0.0174532925199433],
                ID["EPSG",4326]]"#,
        );
    }

    #[test]
    fn roundtrip_geogcrs_with_usage_and_remark() {
        assert_roundtrip(
            r#"GEOGCRS["WGS 84",
                DATUM["WGS 1984",ELLIPSOID["WGS 84",6378137,298.257223563]],
                CS[ellipsoidal,2],
                    AXIS["latitude",north],
                    AXIS["longitude",east],
                    ANGLEUNIT["degree",0.0174532925199433],
                USAGE[SCOPE["Horizontal component of 3D system"],
                    AREA["World"],BBOX[-90,-180,90,180]],
                ID["EPSG",4326],
                REMARK["WGS 84 geographic 2D"]]"#,
        );
    }

    #[test]
    fn roundtrip_geogcrs_datum_with_anchor() {
        assert_roundtrip(
            r#"GEOGCRS["Tananarive 1925",
                GEODETICDATUM["Tananarive 1925",
                    ELLIPSOID["International 1924",6378388,297,LENGTHUNIT["metre",1]],
                    ANCHOR["Tananarive observatory"]],
                PRIMEM["Paris",2.5969213,ANGLEUNIT["grad",0.015707963267949]],
                CS[ellipsoidal,2],
                    AXIS["latitude",north],
                    AXIS["longitude",east],
                    ANGLEUNIT["grad",0.015707963267949]]"#,
        );
    }

    #[test]
    fn roundtrip_geographiccrs_keyword() {
        assert_roundtrip(
            r#"GEOGRAPHICCRS["WGS 84",
                DATUM["WGS 1984",ELLIPSOID["WGS 84",6378137,298.257223563]],
                CS[ellipsoidal,2],
                    AXIS["latitude",north],
                    AXIS["longitude",east],
                    ANGLEUNIT["degree",0.0174532925199433]]"#,
        );
    }

    // -----------------------------------------------------------------------
    // GEODCRS roundtrips
    // -----------------------------------------------------------------------

    #[test]
    fn roundtrip_geodcrs_cartesian() {
        assert_roundtrip(
            r#"GEODCRS["WGS 84 (geocentric)",
                DATUM["World Geodetic System 1984",
                    ELLIPSOID["WGS 84",6378137,298.257223563,LENGTHUNIT["metre",1]]],
                CS[Cartesian,3],
                    AXIS["(X)",geocentricX],
                    AXIS["(Y)",geocentricY],
                    AXIS["(Z)",geocentricZ],
                    LENGTHUNIT["metre",1]]"#,
        );
    }

    #[test]
    fn roundtrip_geodcrs_dynamic() {
        assert_roundtrip(
            r#"GEODCRS["ITRF2014 (geocentric)",
                DYNAMIC[FRAMEEPOCH[2010]],
                TRF["International Terrestrial Reference Frame 2014",
                    ELLIPSOID["GRS 1980",6378137,298.257222101]],
                CS[Cartesian,3],
                    AXIS["(X)",geocentricX],
                    AXIS["(Y)",geocentricY],
                    AXIS["(Z)",geocentricZ],
                    LENGTHUNIT["metre",1]]"#,
        );
    }

    #[test]
    fn roundtrip_geodeticcrs_keyword() {
        assert_roundtrip(
            r#"GEODETICCRS["WGS 84 (geocentric)",
                DATUM["WGS 1984",ELLIPSOID["WGS 84",6378137,298.257223563]],
                CS[Cartesian,3],
                    AXIS["(X)",geocentricX],
                    AXIS["(Y)",geocentricY],
                    AXIS["(Z)",geocentricZ],
                    LENGTHUNIT["metre",1]]"#,
        );
    }

    #[test]
    fn roundtrip_geodcrs_with_id() {
        assert_roundtrip(
            r#"GEODCRS["WGS 84 (geocentric)",
                DATUM["World Geodetic System 1984",
                    ELLIPSOID["WGS 84",6378137,298.257223563]],
                CS[Cartesian,3],
                    AXIS["(X)",geocentricX],
                    AXIS["(Y)",geocentricY],
                    AXIS["(Z)",geocentricZ],
                    LENGTHUNIT["metre",1],
                ID["EPSG",4978]]"#,
        );
    }

    // -----------------------------------------------------------------------
    // VERTCRS roundtrips
    // -----------------------------------------------------------------------

    #[test]
    fn roundtrip_vertcrs_minimal() {
        assert_roundtrip(
            r#"VERTCRS["NAVD88",
                VDATUM["North American Vertical Datum 1988"],
                CS[vertical,1],
                    AXIS["gravity-related height (H)",up],
                    LENGTHUNIT["metre",1]]"#,
        );
    }

    #[test]
    fn roundtrip_vertcrs_with_geoid_model() {
        assert_roundtrip(
            r#"VERTCRS["CGVD2013",
                VRF["Canadian Geodetic Vertical Datum of 2013"],
                CS[vertical,1],
                    AXIS["gravity-related height (H)",up],
                    LENGTHUNIT["metre",1],
                GEOIDMODEL["CGG2013",ID["EPSG",6648]]]"#,
        );
    }

    #[test]
    fn roundtrip_vertcrs_dynamic() {
        assert_roundtrip(
            r#"VERTCRS["RH2000",
                DYNAMIC[FRAMEEPOCH[2000],MODEL["NKG2016LU"]],
                VDATUM["Rikets Hojdsystem 2000"],
                CS[vertical,1],
                    AXIS["gravity-related height (H)",up],
                    LENGTHUNIT["metre",1]]"#,
        );
    }

    #[test]
    fn roundtrip_vertcrs_with_anchor() {
        assert_roundtrip(
            r#"VERTCRS["test",
                VERTICALDATUM["Newlyn",ANCHOR["Mean Sea Level 1915 to 1921."]],
                CS[vertical,1],
                    AXIS["gravity-related height (H)",up],
                    LENGTHUNIT["metre",1]]"#,
        );
    }

    #[test]
    fn roundtrip_verticalcrs_keyword() {
        assert_roundtrip(
            r#"VERTICALCRS["NAVD88",
                VDATUM["North American Vertical Datum 1988"],
                CS[vertical,1],
                    AXIS["gravity-related height (H)",up],
                    LENGTHUNIT["metre",1]]"#,
        );
    }

    #[test]
    fn roundtrip_vertcrs_with_anchor_epoch() {
        assert_roundtrip(
            r#"VERTCRS["test",
                VRF["test datum",ANCHOREPOCH[2002]],
                CS[vertical,1],
                    AXIS["gravity-related height (H)",up],
                    LENGTHUNIT["metre",1]]"#,
        );
    }

    // -----------------------------------------------------------------------
    // COMPOUNDCRS roundtrips
    // -----------------------------------------------------------------------

    #[test]
    fn roundtrip_compoundcrs_geog_vert() {
        assert_roundtrip(
            r#"COMPOUNDCRS["NAD83 + NAVD88",
                GEOGCRS["NAD83",
                    DATUM["North American Datum 1983",
                        ELLIPSOID["GRS 1980",6378137,298.257222101,LENGTHUNIT["metre",1]]],
                    PRIMEM["Greenwich",0],
                    CS[ellipsoidal,2],
                        AXIS["latitude",north,ORDER[1]],
                        AXIS["longitude",east,ORDER[2]],
                        ANGLEUNIT["degree",0.0174532925199433]],
                VERTCRS["NAVD88",
                    VDATUM["North American Vertical Datum 1983"],
                    CS[vertical,1],
                        AXIS["gravity-related height (H)",up],
                        LENGTHUNIT["metre",1]]]"#,
        );
    }

    #[test]
    fn roundtrip_compoundcrs_with_unsupported() {
        assert_roundtrip(
            r#"COMPOUNDCRS["2D GPS position with civil time",
                GEOGCRS["WGS 84",
                    DATUM["World Geodetic System 1984",
                        ELLIPSOID["WGS 84",6378137,298.257223563]],
                    CS[ellipsoidal,2],
                        AXIS["(lat)",north],
                        AXIS["(lon)",east],
                        ANGLEUNIT["degree",0.0174532925199433]],
                TIMECRS["DateTime",TDATUM["Gregorian Calendar"],CS[TemporalDateTime,1],AXIS["Time (T)",future]]]"#,
        );
    }

    #[test]
    fn roundtrip_compoundcrs_with_id() {
        assert_roundtrip(
            r#"COMPOUNDCRS["test",
                GEOGCRS["WGS 84",
                    DATUM["WGS 1984",ELLIPSOID["WGS 84",6378137,298.257223563]],
                    CS[ellipsoidal,2],
                        AXIS["latitude",north],
                        AXIS["longitude",east],
                        ANGLEUNIT["degree",0.0174532925199433]],
                VERTCRS["NAVD88",
                    VDATUM["NAVD88"],
                    CS[vertical,1],
                        AXIS["gravity-related height (H)",up],
                        LENGTHUNIT["metre",1]],
                ID["EPSG",8888]]"#,
        );
    }

    #[test]
    fn roundtrip_defining_transformation() {
        // The writer must reproduce these byte for byte: this is how EPSG
        // publishes them (EPSG:4289 and EPSG:2932, abridged).
        for wkt in [
            concat!(
                r#"GEOGCRS["Amersfoort",DATUM["Amersfoort","#,
                r#"ELLIPSOID["Bessel 1841",6377397.155,299.1528128]],"#,
                r#"CS[ellipsoidal,2],AXIS["Geodetic latitude (Lat)",north],"#,
                r#"AXIS["Geodetic longitude (Lon)",east],"#,
                r#"ANGLEUNIT["degree",0.0174532925199433],"#,
                r#"DEFININGTRANSFORMATION["Amersfoort to ETRS89-NLD [AGRS2010] (9)","#,
                r#"ID["EPSG",11481]],ID["EPSG",4289]]"#,
            ),
            concat!(
                r#"GEODCRS["NAD83(CORS96)",DATUM["NAD83","#,
                r#"ELLIPSOID["GRS 1980",6378137,298.257222101]],CS[Cartesian,3],"#,
                r#"DEFININGTRANSFORMATION["ITRF96 to NAD83(CORS96) (1)",ID["EPSG",6864]],"#,
                r#"DEFININGTRANSFORMATION["ITRF97 to NAD83(CORS96) (1)",ID["EPSG",6865]],"#,
                r#"ID["EPSG",6781]]"#,
            ),
            concat!(
                r#"PROJCRS["QND95 / Qatar National Grid",BASEGEOGCRS["QND95","#,
                r#"DATUM["Qatar National Datum 1995","#,
                r#"ELLIPSOID["International 1924",6378388,297]],"#,
                r#"DEFININGTRANSFORMATION["QND95 to WGS 84 (1)",ID["EPSG",1840]],"#,
                r#"ID["EPSG",4614]],CONVERSION["Qatar National Grid","#,
                r#"METHOD["Transverse Mercator"]],CS[Cartesian,2]]"#,
            ),
        ] {
            assert_roundtrip(wkt);
            assert_eq!(parse_wkt2(wkt).unwrap().to_wkt2(), wkt);
        }
    }
}
