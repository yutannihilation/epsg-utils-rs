#[cfg(test)]
mod tests {
    use crate::{Crs, parse_wkt2};

    fn parse_to_projjson(wkt: &str) -> serde_json::Value {
        parse_wkt2(wkt).unwrap().to_projjson()
    }

    #[test]
    fn minimal_structure() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian, 2]]"#,
        );

        assert_eq!(j["type"], "ProjectedCRS");
        assert_eq!(j["name"], "test");
        assert_eq!(j["base_crs"]["type"], "GeographicCRS");
        assert_eq!(j["base_crs"]["name"], "x");
        assert_eq!(j["base_crs"]["datum"]["type"], "GeodeticReferenceFrame");
        assert_eq!(j["base_crs"]["datum"]["name"], "d");
        assert_eq!(j["base_crs"]["datum"]["ellipsoid"]["name"], "e");
        assert_eq!(
            j["base_crs"]["datum"]["ellipsoid"]["semi_major_axis"],
            6378137.0
        );
        assert_eq!(
            j["base_crs"]["datum"]["ellipsoid"]["inverse_flattening"],
            298.257
        );
        assert_eq!(j["conversion"]["name"], "y");
        assert_eq!(j["conversion"]["method"]["name"], "m");
        assert_eq!(j["coordinate_system"]["subtype"], "Cartesian");
    }

    #[test]
    fn full_utm() {
        let j = parse_to_projjson(
            r#"PROJCRS["WGS 84 / UTM zone 31N",
                BASEGEOGCRS["WGS 84",
                    DATUM["World Geodetic System 1984",
                        ELLIPSOID["WGS 84",6378137,298.257223563]]],
                CONVERSION["UTM zone 31N",
                    METHOD["Transverse Mercator",ID["EPSG",9807]],
                    PARAMETER["Latitude of natural origin",0,ANGLEUNIT["degree",0.0174532925199433],ID["EPSG",8801]],
                    PARAMETER["Longitude of natural origin",3,ANGLEUNIT["degree",0.0174532925199433],ID["EPSG",8802]],
                    PARAMETER["Scale factor at natural origin",0.9996,SCALEUNIT["unity",1],ID["EPSG",8805]],
                    PARAMETER["False easting",500000,LENGTHUNIT["metre",1],ID["EPSG",8806]],
                    PARAMETER["False northing",0,LENGTHUNIT["metre",1],ID["EPSG",8807]]],
                CS[Cartesian,2],
                    AXIS["easting (E)",east,ORDER[1]],
                    AXIS["northing (N)",north,ORDER[2]],
                    LENGTHUNIT["metre",1],
                ID["EPSG",32631]]"#,
        );

        assert_eq!(j["name"], "WGS 84 / UTM zone 31N");

        // method ID
        assert_eq!(j["conversion"]["method"]["id"]["authority"], "EPSG");
        assert_eq!(j["conversion"]["method"]["id"]["code"], 9807);

        // parameters
        let params = j["conversion"]["parameters"].as_array().unwrap();
        assert_eq!(params.len(), 5);
        assert_eq!(params[0]["name"], "Latitude of natural origin");
        assert_eq!(params[0]["value"], 0.0);
        assert_eq!(params[0]["unit"], "degree"); // shorthand
        assert_eq!(params[0]["id"]["authority"], "EPSG");
        assert_eq!(params[0]["id"]["code"], 8801);

        assert_eq!(params[2]["unit"], "unity"); // shorthand for scale
        assert_eq!(params[3]["unit"], "metre"); // shorthand for length

        // axes
        let axes = j["coordinate_system"]["axis"].as_array().unwrap();
        assert_eq!(axes.len(), 2);
        assert_eq!(axes[0]["name"], "easting");
        assert_eq!(axes[0]["abbreviation"], "E");
        assert_eq!(axes[0]["direction"], "east");
        assert_eq!(axes[0]["unit"], "metre"); // from cs_unit

        // top-level ID
        assert_eq!(j["id"]["authority"], "EPSG");
        assert_eq!(j["id"]["code"], 32631);
    }

    #[test]
    fn unit_shorthand() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"],
                    PARAMETER["p1",1,LENGTHUNIT["metre",1]],
                    PARAMETER["p2",2,ANGLEUNIT["degree",0.0174532925199433]],
                    PARAMETER["p3",3,SCALEUNIT["unity",1]]],
                CS[Cartesian,2]]"#,
        );

        let params = j["conversion"]["parameters"].as_array().unwrap();
        assert_eq!(params[0]["unit"], "metre");
        assert_eq!(params[1]["unit"], "degree");
        assert_eq!(params[2]["unit"], "unity");
    }

    #[test]
    fn unit_full_object() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"],
                    PARAMETER["p1",1,ANGLEUNIT["grad",0.015707963267949]]],
                CS[Cartesian,2]]"#,
        );

        let unit = &j["conversion"]["parameters"][0]["unit"];
        assert_eq!(unit["type"], "AngularUnit");
        assert_eq!(unit["name"], "grad");
        assert_eq!(unit["conversion_factor"], 0.015707963267949);
    }

    #[test]
    fn implied_parameter_units() {
        // Neither the unit of the base CRS nor that of the CS applies.
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x",
                    DATUM["d", ELLIPSOID["e",6378137,298.257]],
                    ANGLEUNIT["grad",0.015707963267949]],
                CONVERSION["y", METHOD["m"],
                    PARAMETER["Latitude of natural origin",1],
                    PARAMETER["Scale factor at natural origin",0.9996],
                    PARAMETER["False easting",500000]],
                CS[Cartesian,2],
                AXIS["(E)",east],
                AXIS["(N)",north],
                LENGTHUNIT["US survey foot",0.304800609601219]]"#,
        );

        let params = j["conversion"]["parameters"].as_array().unwrap();
        assert_eq!(params[0]["unit"], "degree");
        assert_eq!(params[1]["unit"], "unity");
        assert_eq!(params[2]["unit"], "metre");
    }

    #[test]
    fn axis_name_abbreviation_split() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2],
                    AXIS["easting (E)",east],
                    AXIS["northing (N)",north]]"#,
        );

        let axes = j["coordinate_system"]["axis"].as_array().unwrap();
        assert_eq!(axes[0]["name"], "easting");
        assert_eq!(axes[0]["abbreviation"], "E");
        assert_eq!(axes[1]["name"], "northing");
        assert_eq!(axes[1]["abbreviation"], "N");
    }

    #[test]
    fn axis_no_abbreviation() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2],
                    AXIS["easting",east],
                    AXIS["northing",north]]"#,
        );

        let axes = j["coordinate_system"]["axis"].as_array().unwrap();
        assert_eq!(axes[0]["name"], "easting");
        assert_eq!(axes[0]["abbreviation"], "");
    }

    #[test]
    fn base_crs_coordinate_system_default_unit() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );

        assert_eq!(
            j["base_crs"]["coordinate_system"],
            serde_json::json!({
                "subtype": "ellipsoidal",
                "axis": [
                    {
                        "name": "Geodetic latitude",
                        "abbreviation": "Lat",
                        "direction": "north",
                        "unit": "degree"
                    },
                    {
                        "name": "Geodetic longitude",
                        "abbreviation": "Lon",
                        "direction": "east",
                        "unit": "degree"
                    }
                ]
            })
        );
    }

    #[test]
    fn base_crs_coordinate_system_explicit_unit() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x",
                    DATUM["d", ELLIPSOID["e",6378137,298.257]],
                    ANGLEUNIT["grad",0.015707963267949]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );

        let axes = j["base_crs"]["coordinate_system"]["axis"]
            .as_array()
            .unwrap();
        assert_eq!(axes.len(), 2);
        for axis in axes {
            assert_eq!(axis["unit"]["type"], "AngularUnit");
            assert_eq!(axis["unit"]["name"], "grad");
            assert_eq!(axis["unit"]["conversion_factor"], 0.015707963267949);
        }

        // The unit survives reading the PROJJSON back.
        let reparsed = crate::parse_projjson(&j.to_string()).unwrap();
        let unit = reparsed
            .base_geodetic_crs
            .ellipsoidal_cs_unit
            .as_ref()
            .unwrap();
        assert_eq!(unit.name, "grad");
        assert_eq!(reparsed.to_projjson(), j);
    }

    #[test]
    fn dynamic_crs() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEODCRS["WGS 84",
                    DYNAMIC[FRAMEEPOCH[2010]],
                    DATUM["World Geodetic System 1984",
                        ELLIPSOID["WGS 84",6378137,298.257223563]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );

        assert_eq!(j["base_crs"]["type"], "GeodeticCRS");
        assert_eq!(
            j["base_crs"]["datum"]["type"],
            "DynamicGeodeticReferenceFrame"
        );
        assert_eq!(j["base_crs"]["datum"]["frame_reference_epoch"], 2010.0);
    }

    #[test]
    fn dynamic_crs_with_deformation_model() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEODCRS["NAD83",
                    DYNAMIC[FRAMEEPOCH[2010],MODEL["NAD83(CSRS)v6 velocity grid"]],
                    DATUM["NAD83",ELLIPSOID["GRS 1980",6378137,298.257222101]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );

        let models = j["base_crs"]["deformation_models"].as_array().unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0]["name"], "NAD83(CSRS)v6 velocity grid");
    }

    /// PROJJSON has no counterpart for DEFININGTRANSFORMATION, so it is dropped.
    #[test]
    fn defining_transformation_is_dropped() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["QND95",
                    DATUM["Qatar National Datum 1995",
                        ELLIPSOID["International 1924",6378388,297]],
                    DEFININGTRANSFORMATION["QND95 to WGS 84 (1)",ID["EPSG",1840]],
                    ID["EPSG",4614]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );

        assert!(!j.to_string().contains("QND95 to WGS 84"));
        assert_eq!(j["base_crs"]["id"]["code"], 4614);
    }

    #[test]
    fn datum_ensemble() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["WGS 84",
                    ENSEMBLE["WGS 84 ensemble",
                        MEMBER["WGS 84 (TRANSIT)"],
                        MEMBER["WGS 84 (G730)",ID["EPSG",1152]],
                        ELLIPSOID["WGS 84",6378137,298.2572236,LENGTHUNIT["metre",1]],
                        ENSEMBLEACCURACY[2]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );

        assert!(j["base_crs"]["datum"].is_null());
        let ens = &j["base_crs"]["datum_ensemble"];
        assert_eq!(ens["type"], "DatumEnsemble");
        assert_eq!(ens["name"], "WGS 84 ensemble");
        assert_eq!(ens["accuracy"], "2"); // string per schema

        let members = ens["members"].as_array().unwrap();
        assert_eq!(members.len(), 2);
        assert_eq!(members[0]["name"], "WGS 84 (TRANSIT)");
        assert!(members[0].get("id").is_none());
        assert_eq!(members[1]["name"], "WGS 84 (G730)");
        assert_eq!(members[1]["id"]["authority"], "EPSG");
        assert_eq!(members[1]["id"]["code"], 1152);

        assert_eq!(ens["ellipsoid"]["name"], "WGS 84");
    }

    #[test]
    fn prime_meridian_with_unit() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["Tananarive 1925",
                    GEODETICDATUM["Tananarive 1925",
                        ELLIPSOID["International 1924",6378388,297,LENGTHUNIT["metre",1]]],
                    PRIMEM["Paris",2.5969213,ANGLEUNIT["grad",0.015707963267949]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );

        let pm = &j["base_crs"]["datum"]["prime_meridian"];
        assert_eq!(pm["name"], "Paris");
        // Has a non-default unit, so should be {value, unit}
        let lon = &pm["longitude"];
        assert_eq!(lon["value"], 2.5969213);
        assert_eq!(lon["unit"]["type"], "AngularUnit");
        assert_eq!(lon["unit"]["name"], "grad");
    }

    #[test]
    fn prime_meridian_no_unit() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["WGS 84",
                    TRF["WGS 1984",ELLIPSOID["WGS 84",6378137,298.257223563]],
                    PRIMEM["Greenwich",0]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );

        let pm = &j["base_crs"]["datum"]["prime_meridian"];
        assert_eq!(pm["name"], "Greenwich");
        assert_eq!(pm["longitude"], 0.0); // bare number (degrees implied)
    }

    #[test]
    fn ellipsoid_with_unit() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x",
                    DATUM["d",ELLIPSOID["WGS 84",6378137,298.257223563,LENGTHUNIT["metre",1]]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );

        let ell = &j["base_crs"]["datum"]["ellipsoid"];
        let sma = &ell["semi_major_axis"];
        // Has explicit unit, so should be {value, unit}
        assert_eq!(sma["value"], 6378137.0);
        assert_eq!(sma["unit"], "metre"); // shorthand
    }

    #[test]
    fn single_id_vs_multiple_ids() {
        // Single ID → "id"
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2],
                ID["EPSG",32631]]"#,
        );
        assert!(j.get("ids").is_none());
        assert_eq!(j["id"]["authority"], "EPSG");
        assert_eq!(j["id"]["code"], 32631);

        // No ID → neither present
        let j2 = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );
        assert!(j2.get("id").is_none());
        assert!(j2.get("ids").is_none());
    }

    #[test]
    fn identifier_with_text_code_and_version() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2,ID["Authority","Abcd_Ef",7.1]]]"#,
        );

        let id = &j["coordinate_system"]["id"];
        assert_eq!(id["authority"], "Authority");
        assert_eq!(id["code"], "Abcd_Ef");
        assert_eq!(id["version"], 7.1);
    }

    #[test]
    fn identifier_with_uri() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2,ID["EPSG",4400,URI["urn:ogc:def:cs:EPSG::4400"]]]]"#,
        );

        let id = &j["coordinate_system"]["id"];
        assert_eq!(id["uri"], "urn:ogc:def:cs:EPSG::4400");
    }

    #[test]
    fn usage_with_area() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2],
                USAGE[SCOPE["Engineering"],AREA["Netherlands"]]]"#,
        );

        let usages = j["usages"].as_array().unwrap();
        assert_eq!(usages.len(), 1);
        assert_eq!(usages[0]["scope"], "Engineering");
        assert_eq!(usages[0]["area"], "Netherlands");
    }

    #[test]
    fn usage_with_bbox() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2],
                USAGE[SCOPE["Cadastre"],AREA["Finland"],BBOX[60.36,26.5,70.05,27.5]]]"#,
        );

        let bb = &j["usages"][0]["bbox"];
        assert_eq!(bb["south_latitude"], 60.36);
        assert_eq!(bb["west_longitude"], 26.5);
        assert_eq!(bb["north_latitude"], 70.05);
        assert_eq!(bb["east_longitude"], 27.5);
    }

    #[test]
    fn usage_with_vertical_extent() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2],
                USAGE[SCOPE["Offshore"],VERTICALEXTENT[-1000,0,LENGTHUNIT["metre",1]]]]"#,
        );

        let ve = &j["usages"][0]["vertical_extent"];
        assert_eq!(ve["minimum"], -1000.0);
        assert_eq!(ve["maximum"], 0.0);
        assert_eq!(ve["unit"], "metre");
    }

    #[test]
    fn usage_with_temporal_extent() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2],
                USAGE[SCOPE["Survey"],TIMEEXTENT[1976-01,2001-04]]]"#,
        );

        let te = &j["usages"][0]["temporal_extent"];
        assert_eq!(te["start"], "1976-01");
        assert_eq!(te["end"], "2001-04");
    }

    #[test]
    fn remark() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2],
                REMARK["This is a test"]]"#,
        );

        assert_eq!(j["remarks"], "This is a test");
    }

    #[test]
    fn axis_with_meridian_and_range() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2],
                    AXIS["x",clockwise,BEARING[90],AXISMINVALUE[0],AXISMAXVALUE[360],RANGEMEANING[wraparound]],
                    AXIS["y",north,MERIDIAN[90,ANGLEUNIT["degree",0.0174532925199433]]]]"#,
        );

        let ax0 = &j["coordinate_system"]["axis"][0];
        assert!(ax0.get("meridian").is_none()); // no meridian on this axis
        assert_eq!(ax0["minimum_value"], 0.0);
        assert_eq!(ax0["maximum_value"], 360.0);
        assert_eq!(ax0["range_meaning"], "wraparound");

        let ax1 = &j["coordinate_system"]["axis"][1];
        assert_eq!(ax1["meridian"]["longitude"], 90.0);
        assert_eq!(ax1["meridian"]["unit"], "degree");
    }

    #[test]
    fn datum_with_anchor() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x",
                    DATUM["d",
                        ELLIPSOID["e",6378137,298.257],
                        ANCHOR["Station A"]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );

        assert_eq!(j["base_crs"]["datum"]["anchor"], "Station A");
    }

    #[test]
    fn datum_with_anchor_epoch() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x",
                    DATUM["d",
                        ELLIPSOID["e",6378137,298.257],
                        ANCHOREPOCH[2010]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );

        assert_eq!(j["base_crs"]["datum"]["anchor_epoch"], 2010.0);
    }

    #[test]
    fn schema_field_present() {
        let j = parse_to_projjson(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );

        assert!(
            j["$schema"]
                .as_str()
                .unwrap()
                .contains("projjson.schema.json")
        );
    }

    // -----------------------------------------------------------------------
    // PROJJSON round-trip tests: WKT2 → struct → PROJJSON → struct → compare
    // -----------------------------------------------------------------------

    /// Parse WKT2 → struct, emit PROJJSON, parse PROJJSON back, compare.
    /// Note: some fields don't survive the round-trip perfectly (e.g. ORDER,
    /// BEARING, datum keyword), so we compare key semantic fields.
    fn assert_projjson_roundtrip(wkt: &str) {
        let Crs::ProjectedCrs(original) = parse_wkt2(wkt).unwrap() else {
            panic!("expected ProjectedCrs");
        };
        let json_str = serde_json::to_string(&original.to_projjson()).unwrap();
        let reparsed = crate::parse_projjson(&json_str)
            .unwrap_or_else(|e| panic!("Failed to parse PROJJSON:\n{json_str}\nError: {e}"));

        // Compare key fields
        assert_eq!(original.name, reparsed.name);
        assert_eq!(
            original.base_geodetic_crs.name,
            reparsed.base_geodetic_crs.name
        );
        assert_eq!(original.map_projection.name, reparsed.map_projection.name);
        assert_eq!(
            original.map_projection.method.name,
            reparsed.map_projection.method.name
        );
        assert_eq!(
            original.map_projection.parameters.len(),
            reparsed.map_projection.parameters.len()
        );
        assert_eq!(
            original.coordinate_system.cs_type,
            reparsed.coordinate_system.cs_type
        );
        assert_eq!(
            original.coordinate_system.axes.len(),
            reparsed.coordinate_system.axes.len()
        );
        assert_eq!(original.usages.len(), reparsed.usages.len());
        assert_eq!(original.identifiers.len(), reparsed.identifiers.len());
        assert_eq!(original.remark, reparsed.remark);
    }

    #[test]
    fn projjson_roundtrip_minimal() {
        assert_projjson_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );
    }

    #[test]
    fn projjson_roundtrip_full_utm() {
        assert_projjson_roundtrip(
            r#"PROJCRS["WGS 84 / UTM zone 31N",
                BASEGEOGCRS["WGS 84",
                    DATUM["World Geodetic System 1984",
                        ELLIPSOID["WGS 84",6378137,298.257223563]]],
                CONVERSION["UTM zone 31N",
                    METHOD["Transverse Mercator",ID["EPSG",9807]],
                    PARAMETER["Latitude of natural origin",0,ANGLEUNIT["degree",0.0174532925199433],ID["EPSG",8801]],
                    PARAMETER["Longitude of natural origin",3,ANGLEUNIT["degree",0.0174532925199433],ID["EPSG",8802]],
                    PARAMETER["Scale factor",0.9996,SCALEUNIT["unity",1],ID["EPSG",8805]],
                    PARAMETER["False easting",500000,LENGTHUNIT["metre",1],ID["EPSG",8806]],
                    PARAMETER["False northing",0,LENGTHUNIT["metre",1],ID["EPSG",8807]]],
                CS[Cartesian,2],
                    AXIS["easting (E)",east,ORDER[1]],
                    AXIS["northing (N)",north,ORDER[2]],
                    LENGTHUNIT["metre",1],
                ID["EPSG",32631]]"#,
        );
    }

    #[test]
    fn projjson_roundtrip_dynamic() {
        assert_projjson_roundtrip(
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
    fn projjson_roundtrip_ensemble() {
        assert_projjson_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["WGS 84",
                    ENSEMBLE["WGS 84 ensemble",
                        MEMBER["WGS 84 (TRANSIT)"],
                        MEMBER["WGS 84 (G730)",ID["EPSG",1152]],
                        ELLIPSOID["WGS 84",6378137,298.2572236,LENGTHUNIT["metre",1]],
                        ENSEMBLEACCURACY[2]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );
    }

    #[test]
    fn projjson_roundtrip_usage_and_remark() {
        assert_projjson_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["x", DATUM["d", ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2],
                USAGE[SCOPE["Engineering"],AREA["Netherlands"],BBOX[51.43,2.54,55.77,6.40]],
                ID["EPSG",32631],
                REMARK["A test CRS"]]"#,
        );
    }

    #[test]
    fn projjson_roundtrip_prime_meridian() {
        assert_projjson_roundtrip(
            r#"PROJCRS["test",
                BASEGEOGCRS["x",
                    DATUM["d",ELLIPSOID["e",6378137,298.257]],
                    PRIMEM["Paris",2.5969213,ANGLEUNIT["grad",0.015707963267949]]],
                CONVERSION["y", METHOD["m"]],
                CS[Cartesian,2]]"#,
        );
    }

    #[test]
    fn parse_projjson_raw_string() {
        let json = r#"{
            "type": "ProjectedCRS",
            "name": "WGS 84 / UTM zone 31N",
            "base_crs": {
                "type": "GeographicCRS",
                "name": "WGS 84",
                "datum": {
                    "type": "GeodeticReferenceFrame",
                    "name": "World Geodetic System 1984",
                    "ellipsoid": {
                        "name": "WGS 84",
                        "semi_major_axis": 6378137,
                        "inverse_flattening": 298.257223563
                    }
                }
            },
            "conversion": {
                "name": "UTM zone 31N",
                "method": { "name": "Transverse Mercator" }
            },
            "coordinate_system": {
                "subtype": "Cartesian",
                "axis": [
                    { "name": "Easting", "abbreviation": "E", "direction": "east", "unit": "metre" },
                    { "name": "Northing", "abbreviation": "N", "direction": "north", "unit": "metre" }
                ]
            },
            "id": { "authority": "EPSG", "code": 32631 }
        }"#;

        let crs = crate::parse_projjson(json).unwrap();
        assert_eq!(crs.name, "WGS 84 / UTM zone 31N");
        assert_eq!(crs.base_geodetic_crs.name, "WGS 84");
        assert_eq!(crs.map_projection.name, "UTM zone 31N");
        assert_eq!(crs.coordinate_system.axes.len(), 2);
        assert_eq!(crs.coordinate_system.axes[0].name_abbrev, "Easting (E)");
        assert_eq!(crs.coordinate_system.axes[0].direction, "east");
        assert_eq!(crs.identifiers.len(), 1);
        assert_eq!(crs.identifiers[0].authority_name, "EPSG");
    }

    const GRAD_JSON: &str =
        r#"{"type":"AngularUnit","name":"grad","conversion_factor":0.0157079632679489}"#;

    /// Parse PROJJSON of a projected CRS whose base CRS has axes in `axis_unit`
    /// and the prime meridian "Foo" at `longitude`, both written as JSON.
    fn parse_with_prime_meridian(axis_unit: &str, longitude: &str) -> crate::ProjectedCrs {
        crate::parse_projjson(&format!(
            r#"{{
                "type": "ProjectedCRS",
                "name": "test",
                "base_crs": {{
                    "type": "GeographicCRS",
                    "name": "x",
                    "datum": {{
                        "type": "GeodeticReferenceFrame",
                        "name": "d",
                        "ellipsoid": {{
                            "name": "e",
                            "semi_major_axis": 6378137,
                            "inverse_flattening": 298.257
                        }},
                        "prime_meridian": {{ "name": "Foo", "longitude": {longitude} }}
                    }},
                    "coordinate_system": {{
                        "subtype": "ellipsoidal",
                        "axis": [
                            {{ "name": "Geodetic latitude", "abbreviation": "Lat", "direction": "north", "unit": {axis_unit} }},
                            {{ "name": "Geodetic longitude", "abbreviation": "Lon", "direction": "east", "unit": {axis_unit} }}
                        ]
                    }}
                }},
                "conversion": {{ "name": "y", "method": {{ "name": "m" }} }},
                "coordinate_system": {{
                    "subtype": "Cartesian",
                    "axis": [
                        {{ "name": "Easting", "abbreviation": "E", "direction": "east", "unit": "metre" }},
                        {{ "name": "Northing", "abbreviation": "N", "direction": "north", "unit": "metre" }}
                    ]
                }}
            }}"#
        ))
        .unwrap()
    }

    /// The longitude of the prime meridian as `crs` writes it to PROJJSON.
    fn longitude_json(crs: &crate::ProjectedCrs) -> serde_json::Value {
        crs.to_projjson()["base_crs"]["datum"]["prime_meridian"]["longitude"].take()
    }

    /// A bare longitude is in degrees even if the axes of the CRS are not.
    #[test]
    fn parse_projjson_bare_prime_meridian_in_grad_crs() {
        let crs = parse_with_prime_meridian(GRAD_JSON, "10");
        assert_eq!(
            crs,
            parse_with_prime_meridian(GRAD_JSON, r#"{"value":10,"unit":"degree"}"#)
        );
        assert!(
            crs.to_string()
                .contains(r#"PRIMEM["Foo",10,ANGLEUNIT["degree",0.0174532925199433]]"#)
        );
        assert_eq!(
            longitude_json(&crs),
            serde_json::json!({ "value": 10.0, "unit": "degree" })
        );

        // A longitude in grads is left as it is.
        let in_grads = format!(r#"{{"value":10,"unit":{GRAD_JSON}}}"#);
        let crs = parse_with_prime_meridian(GRAD_JSON, &in_grads);
        assert!(
            crs.to_string()
                .contains(r#"PRIMEM["Foo",10,ANGLEUNIT["grad",0.0157079632679489]]"#)
        );
        assert_eq!(longitude_json(&crs)["unit"]["name"], "grad");
    }

    /// No unit is added where the axes are in degrees, nor to zero, which is the
    /// same in any unit.
    #[test]
    fn parse_projjson_bare_prime_meridian_stays_bare() {
        for (axis_unit, longitude) in [(r#""degree""#, 10.0), (GRAD_JSON, 0.0)] {
            let crs = parse_with_prime_meridian(axis_unit, &longitude.to_string());
            assert!(
                crs.to_string()
                    .contains(&format!(r#"PRIMEM["Foo",{longitude}]"#))
            );
            assert_eq!(longitude_json(&crs), longitude);
        }

        // The unit of the axes is not that of a height axis, wherever that is.
        let mut j = parse_with_prime_meridian(r#""degree""#, "10").to_projjson();
        let height = serde_json::json!({
            "name": "Ellipsoidal height", "abbreviation": "h", "direction": "up", "unit": "metre"
        });
        j["base_crs"]["coordinate_system"]["axis"]
            .as_array_mut()
            .unwrap()
            .insert(0, height);
        let crs = crate::parse_projjson(&j.to_string()).unwrap();
        let unit = crs.base_geodetic_crs.ellipsoidal_cs_unit.as_ref().unwrap();
        assert_eq!(unit.name, "degree");
        assert!(crs.to_string().contains(r#"PRIMEM["Foo",10]"#));
    }

    /// A WKT2 `PRIMEM` without a unit is in the angle unit that the CRS gives for
    /// all its axes, which PROJJSON has to name unless it is the degree.
    #[test]
    fn prime_meridian_in_unit_of_crs() {
        let longitude = |mut j: serde_json::Value| {
            let crs = if j["base_crs"].is_null() {
                &mut j
            } else {
                &mut j["base_crs"]
            };
            crs["datum"]["prime_meridian"]["longitude"].take()
        };
        // `unit` is that of the base CRS, with the comma before it, or nothing.
        let projected = |primem: &str, unit: &str| {
            longitude(parse_to_projjson(&format!(
                r#"PROJCRS["test",
                    BASEGEOGCRS["x",
                        DATUM["d",ELLIPSOID["e",6378137,298.257]],
                        {primem}{unit}],
                    CONVERSION["y", METHOD["m"]],
                    CS[Cartesian,2]]"#
            )))
        };
        // `cs` is the coordinate system with its axes and units.
        let geodetic = |keyword: &str, primem: &str, cs: &str| {
            longitude(parse_to_projjson(&format!(
                r#"{keyword}["x",DATUM["d",ELLIPSOID["e",6378137,298.257]],{primem},{cs}]"#
            )))
        };
        let grad = r#",ANGLEUNIT["grad",0.0157079632679489]"#;
        let degree = r#",ANGLEUNIT["degree",0.0174532925199433]"#;
        let foo = r#"PRIMEM["Foo",10]"#;
        let ellipsoidal = |unit: &str| {
            format!(r#"CS[ellipsoidal,2],AXIS["latitude",north],AXIS["longitude",east]{unit}"#)
        };
        let in_grads = serde_json::json!({
            "value": 10.0,
            "unit": { "type": "AngularUnit", "name": "grad", "conversion_factor": 0.0157079632679489 },
        });

        assert_eq!(projected(foo, grad), in_grads);
        assert_eq!(geodetic("GEOGCRS", foo, &ellipsoidal(grad)), in_grads);
        assert_eq!(
            geodetic(
                "GEOGCRS",
                foo,
                &ellipsoidal(r#",UNIT["grad",0.0157079632679489]"#)
            )["unit"]["name"],
            "grad"
        );
        assert_eq!(
            geodetic(
                "GEODCRS",
                foo,
                &format!(
                    r#"CS[spherical,2],AXIS["planetocentric latitude (U)",north],AXIS["planetocentric longitude (V)",east]{grad}"#
                )
            ),
            in_grads
        );

        // In degrees: the CRS is, or it gives no angle unit.
        assert_eq!(projected(foo, degree), 10.0);
        assert_eq!(projected(foo, ""), 10.0);
        assert_eq!(geodetic("GEOGCRS", foo, &ellipsoidal(degree)), 10.0);
        assert_eq!(
            geodetic(
                "GEODCRS",
                foo,
                r#"CS[Cartesian,3],AXIS["(X)",geocentricX],AXIS["(Y)",geocentricY],AXIS["(Z)",geocentricZ],UNIT["metre",1]"#
            ),
            10.0
        );

        // In degrees, as PROJ has it: the unit of each axis is not that of the CRS.
        let on_each_axis = r#"AXIS["latitude",north,ANGLEUNIT["grad",0.0157079632679489]],AXIS["longitude",east,ANGLEUNIT["grad",0.0157079632679489]]"#;
        let height = r#"AXIS["ellipsoidal height (h)",up,LENGTHUNIT["metre",1]]"#;
        for cs in [
            format!("CS[ellipsoidal,2],{on_each_axis}"),
            format!("CS[ellipsoidal,3],{on_each_axis},{height}"),
            format!("CS[ellipsoidal,3],{height},{on_each_axis}"),
        ] {
            assert_eq!(geodetic("GEOGCRS", foo, &cs), 10.0, "{cs}");
        }

        // The meridian says what it is in.
        assert_eq!(
            projected(
                r#"PRIMEM["Foo",10,ANGLEUNIT["degree",0.0174532925199433]]"#,
                grad
            ),
            serde_json::json!({ "value": 10.0, "unit": "degree" })
        );

        // Zero is the same in any unit.
        let greenwich = r#"PRIMEM["Greenwich",0]"#;
        assert_eq!(projected(greenwich, grad), 0.0);
        assert_eq!(geodetic("GEOGCRS", greenwich, &ellipsoidal(grad)), 0.0);
    }
}
