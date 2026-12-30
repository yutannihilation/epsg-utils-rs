//! Serialization of parsed WKT2 types to PROJJSON (JSON encoding of WKT2:2019).
//!
//! See <https://proj.org/en/stable/specifications/projjson.html> for the specification
//! and <https://proj.org/en/latest/schemas/v0.7/projjson.schema.json> for the schema.

use serde_json::{Map, Value, json};

use super::is_degree;
use crate::crs::*;

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

impl Crs {
    /// Serialize this CRS to a PROJJSON `serde_json::Value`.
    pub fn to_projjson(&self) -> Value {
        match self {
            Crs::ProjectedCrs(crs) => crs.to_projjson(),
            Crs::GeogCrs(crs) => crs.to_projjson(),
            Crs::GeodCrs(crs) => crs.to_projjson(),
            Crs::VertCrs(crs) => crs.to_projjson(),
            Crs::CompoundCrs(crs) => crs.to_projjson(),
        }
    }
}

impl ProjectedCrs {
    /// Serialize this projected CRS to a PROJJSON `serde_json::Value`.
    pub fn to_projjson(&self) -> Value {
        let mut obj = Map::new();
        insert_schema(&mut obj);
        obj.insert("type".into(), json!("ProjectedCRS"));
        obj.insert("name".into(), json!(self.name));
        obj.insert(
            "base_crs".into(),
            base_crs_to_json(&self.base_geodetic_crs, self.coordinate_system.dimension),
        );
        obj.insert(
            "conversion".into(),
            conversion_to_json(&self.map_projection),
        );
        obj.insert(
            "coordinate_system".into(),
            cs_to_json(&self.coordinate_system),
        );

        insert_usages(&mut obj, &self.usages);
        if let Some(ref remark) = self.remark {
            obj.insert("remarks".into(), json!(remark));
        }
        insert_ids(&mut obj, &self.identifiers);

        Value::Object(obj)
    }
}

impl GeogCrs {
    /// Serialize this geographic CRS to a PROJJSON `serde_json::Value`.
    pub fn to_projjson(&self) -> Value {
        let mut obj = Map::new();
        insert_schema(&mut obj);
        obj.insert("type".into(), json!("GeographicCRS"));
        obj.insert("name".into(), json!(self.name));

        match &self.datum {
            Datum::ReferenceFrame(rf) => {
                obj.insert(
                    "datum".into(),
                    datum_to_json(
                        rf,
                        self.dynamic.as_ref(),
                        ellipsoidal_angle_unit(&self.coordinate_system),
                    ),
                );
            }
            Datum::Ensemble(ens) => {
                obj.insert("datum_ensemble".into(), ensemble_to_json(ens));
            }
        }

        if let Some(ref dynamic) = self.dynamic
            && let Some(ref model) = dynamic.deformation_model
        {
            let mut m = Map::new();
            m.insert("name".into(), json!(model.name));
            insert_ids(&mut m, &model.identifiers);
            obj.insert("deformation_models".into(), json!([Value::Object(m)]));
        }

        obj.insert(
            "coordinate_system".into(),
            cs_to_json(&self.coordinate_system),
        );

        insert_usages(&mut obj, &self.usages);
        if let Some(ref remark) = self.remark {
            obj.insert("remarks".into(), json!(remark));
        }
        insert_ids(&mut obj, &self.identifiers);

        Value::Object(obj)
    }
}

impl GeodCrs {
    /// Serialize this geodetic CRS to a PROJJSON `serde_json::Value`.
    pub fn to_projjson(&self) -> Value {
        let mut obj = Map::new();
        insert_schema(&mut obj);
        obj.insert("type".into(), json!("GeodeticCRS"));
        obj.insert("name".into(), json!(self.name));

        match &self.datum {
            Datum::ReferenceFrame(rf) => {
                obj.insert(
                    "datum".into(),
                    datum_to_json(
                        rf,
                        self.dynamic.as_ref(),
                        ellipsoidal_angle_unit(&self.coordinate_system),
                    ),
                );
            }
            Datum::Ensemble(ens) => {
                obj.insert("datum_ensemble".into(), ensemble_to_json(ens));
            }
        }

        if let Some(ref dynamic) = self.dynamic
            && let Some(ref model) = dynamic.deformation_model
        {
            let mut m = Map::new();
            m.insert("name".into(), json!(model.name));
            insert_ids(&mut m, &model.identifiers);
            obj.insert("deformation_models".into(), json!([Value::Object(m)]));
        }

        obj.insert(
            "coordinate_system".into(),
            cs_to_json(&self.coordinate_system),
        );

        insert_usages(&mut obj, &self.usages);
        if let Some(ref remark) = self.remark {
            obj.insert("remarks".into(), json!(remark));
        }
        insert_ids(&mut obj, &self.identifiers);

        Value::Object(obj)
    }
}

impl VertCrs {
    /// Serialize this vertical CRS to a PROJJSON `serde_json::Value`.
    pub fn to_projjson(&self) -> Value {
        let mut obj = Map::new();
        insert_schema(&mut obj);

        match &self.source {
            VertCrsSource::Datum { dynamic, datum } => {
                obj.insert("type".into(), json!("VerticalCRS"));
                obj.insert("name".into(), json!(self.name));

                match datum {
                    VerticalDatum::ReferenceFrame(rf) => {
                        obj.insert("datum".into(), vertical_datum_to_json(rf, dynamic.as_ref()));
                    }
                    VerticalDatum::Ensemble(ens) => {
                        obj.insert("datum_ensemble".into(), ensemble_to_json(ens));
                    }
                }

                if let Some(dynamic) = dynamic
                    && let Some(ref model) = dynamic.deformation_model
                {
                    let mut m = Map::new();
                    m.insert("name".into(), json!(model.name));
                    insert_ids(&mut m, &model.identifiers);
                    obj.insert("deformation_models".into(), json!([Value::Object(m)]));
                }
            }
            VertCrsSource::Derived {
                base_vert_crs,
                deriving_conversion,
            } => {
                obj.insert("type".into(), json!("DerivedVerticalCRS"));
                obj.insert("name".into(), json!(self.name));
                obj.insert("base_crs".into(), base_vert_crs_to_json(base_vert_crs));
                obj.insert("conversion".into(), conversion_to_json(deriving_conversion));
            }
        }

        obj.insert(
            "coordinate_system".into(),
            cs_to_json(&self.coordinate_system),
        );

        if !self.geoid_models.is_empty() {
            let models: Vec<Value> = self
                .geoid_models
                .iter()
                .map(|gm| {
                    let mut m = Map::new();
                    m.insert("name".into(), json!(gm.name));
                    insert_ids(&mut m, &gm.identifiers);
                    Value::Object(m)
                })
                .collect();
            obj.insert("geoid_models".into(), Value::Array(models));
        }

        insert_usages(&mut obj, &self.usages);
        if let Some(ref remark) = self.remark {
            obj.insert("remarks".into(), json!(remark));
        }
        insert_ids(&mut obj, &self.identifiers);

        Value::Object(obj)
    }
}

impl CompoundCrs {
    /// Serialize this compound CRS to a PROJJSON `serde_json::Value`.
    pub fn to_projjson(&self) -> Value {
        let mut obj = Map::new();
        insert_schema(&mut obj);
        obj.insert("type".into(), json!("CompoundCRS"));
        obj.insert("name".into(), json!(self.name));

        let components: Vec<Value> = self
            .components
            .iter()
            .map(|c| match c {
                SingleCrs::ProjectedCrs(crs) => crs.to_projjson(),
                SingleCrs::GeogCrs(crs) => crs.to_projjson(),
                SingleCrs::GeodCrs(crs) => crs.to_projjson(),
                SingleCrs::VertCrs(crs) => crs.to_projjson(),
                SingleCrs::Other(raw) => json!({ "type": "Unknown", "wkt": raw }),
            })
            .collect();
        obj.insert("components".into(), Value::Array(components));

        insert_usages(&mut obj, &self.usages);
        if let Some(ref remark) = self.remark {
            obj.insert("remarks".into(), json!(remark));
        }
        insert_ids(&mut obj, &self.identifiers);

        Value::Object(obj)
    }
}

fn insert_schema(obj: &mut Map<String, Value>) {
    obj.insert(
        "$schema".into(),
        json!("https://proj.org/schemas/v0.7/projjson.schema.json"),
    );
}

// ---------------------------------------------------------------------------
// Base CRS
// ---------------------------------------------------------------------------

/// `dimension` is the dimension of the projected CRS, which its base CRS shares.
fn base_crs_to_json(base: &BaseGeodeticCrs, dimension: u8) -> Value {
    let mut obj = Map::new();

    let crs_type = match base.keyword {
        BaseGeodeticCrsKeyword::BaseGeogCrs => "GeographicCRS",
        BaseGeodeticCrsKeyword::BaseGeodCrs => "GeodeticCRS",
    };
    obj.insert("type".into(), json!(crs_type));
    obj.insert("name".into(), json!(base.name));

    match &base.datum {
        Datum::ReferenceFrame(rf) => {
            obj.insert(
                "datum".into(),
                datum_to_json(rf, base.dynamic.as_ref(), base.ellipsoidal_cs_unit.as_ref()),
            );
        }
        Datum::Ensemble(ens) => {
            obj.insert("datum_ensemble".into(), ensemble_to_json(ens));
        }
    }

    // deformation_models live on the CRS in PROJJSON, not inside the datum
    if let Some(ref dynamic) = base.dynamic
        && let Some(ref model) = dynamic.deformation_model
    {
        let mut m = Map::new();
        m.insert("name".into(), json!(model.name));
        insert_ids(&mut m, &model.identifiers);
        obj.insert("deformation_models".into(), json!([Value::Object(m)]));
    }

    obj.insert(
        "coordinate_system".into(),
        base_ellipsoidal_cs_to_json(base, dimension),
    );

    insert_ids(&mut obj, &base.identifiers);

    Value::Object(obj)
}

/// Build the `coordinate_system` of a geodetic base CRS.
///
/// WKT2 leaves the axes of a base CRS implicit, but PROJ rejects a PROJJSON
/// `base_crs` without them. They are latitude, longitude, and, for a 3D CRS,
/// ellipsoidal height, which holds for every base CRS in the EPSG Dataset. A base
/// CRS of another authority may differ, but its WKT2 does not say so.
fn base_ellipsoidal_cs_to_json(base: &BaseGeodeticCrs, dimension: u8) -> Value {
    let angle_unit = match &base.ellipsoidal_cs_unit {
        Some(unit) => unit_to_json(unit),
        None if is_grad_base_crs(base) => json!({
            "type": "AngularUnit",
            "name": "grad",
            "conversion_factor": 0.015707963267949,
            "id": { "authority": "EPSG", "code": 9105 },
        }),
        None => json!("degree"),
    };

    let mut axes = vec![
        json!({
            "name": "Geodetic latitude",
            "abbreviation": "Lat",
            "direction": "north",
            "unit": angle_unit,
        }),
        json!({
            "name": "Geodetic longitude",
            "abbreviation": "Lon",
            "direction": "east",
            "unit": angle_unit,
        }),
    ];
    if dimension == 3 {
        axes.push(json!({
            "name": "Ellipsoidal height",
            "abbreviation": "h",
            "direction": "up",
            "unit": "metre",
        }));
    }

    json!({ "subtype": "ellipsoidal", "axis": axes })
}

/// Whether the base CRS is one that EPSG defines in grads.
///
/// The EPSG WKT2 of a projected CRS omits the unit of its base CRS, so it has to
/// be known from the code. These are all the geographic CRSs in the EPSG Dataset
/// whose unit is not degree; all of them use the Paris meridian.
fn is_grad_base_crs(base: &BaseGeodeticCrs) -> bool {
    const GRAD_CRS_CODES: [f64; 6] = [4807.0, 4810.0, 4811.0, 4816.0, 4821.0, 4901.0];

    base.identifiers.iter().any(|id| {
        id.authority_name == "EPSG"
            && matches!(id.authority_unique_id, AuthorityId::Number(n) if GRAD_CRS_CODES.contains(&n))
    })
}

fn base_vert_crs_to_json(base: &BaseVertCrs) -> Value {
    let mut obj = Map::new();
    obj.insert("type".into(), json!("VerticalCRS"));
    obj.insert("name".into(), json!(base.name));

    match &base.datum {
        VerticalDatum::ReferenceFrame(rf) => {
            obj.insert(
                "datum".into(),
                vertical_datum_to_json(rf, base.dynamic.as_ref()),
            );
        }
        VerticalDatum::Ensemble(ens) => {
            obj.insert("datum_ensemble".into(), ensemble_to_json(ens));
        }
    }

    if let Some(ref dynamic) = base.dynamic
        && let Some(ref model) = dynamic.deformation_model
    {
        let mut m = Map::new();
        m.insert("name".into(), json!(model.name));
        insert_ids(&mut m, &model.identifiers);
        obj.insert("deformation_models".into(), json!([Value::Object(m)]));
    }

    // WKT2 leaves the axis implicit, but PROJ rejects a PROJJSON base_crs without
    // it. This is how PROJ reads a BASEVERTCRS, even if EPSG defines the base CRS
    // in another unit.
    obj.insert(
        "coordinate_system".into(),
        json!({
            "subtype": "vertical",
            "axis": [{
                "name": "Gravity-related height",
                "abbreviation": "H",
                "direction": "up",
                "unit": "metre",
            }],
        }),
    );

    insert_ids(&mut obj, &base.identifiers);

    Value::Object(obj)
}

// ---------------------------------------------------------------------------
// Datum
// ---------------------------------------------------------------------------

/// `angle_unit` is the unit of the ellipsoidal axes of the CRS, if it has any.
fn datum_to_json(
    rf: &GeodeticReferenceFrame,
    dynamic: Option<&DynamicCrs>,
    angle_unit: Option<&Unit>,
) -> Value {
    let mut obj = Map::new();

    if let Some(dyn_crs) = dynamic {
        obj.insert("type".into(), json!("DynamicGeodeticReferenceFrame"));
        obj.insert(
            "frame_reference_epoch".into(),
            json!(dyn_crs.frame_reference_epoch),
        );
    } else {
        obj.insert("type".into(), json!("GeodeticReferenceFrame"));
    }

    obj.insert("name".into(), json!(rf.name));

    if let Some(ref anchor) = rf.anchor {
        obj.insert("anchor".into(), json!(anchor));
    }
    if let Some(epoch) = rf.anchor_epoch {
        obj.insert("anchor_epoch".into(), json!(epoch));
    }

    obj.insert("ellipsoid".into(), ellipsoid_to_json(&rf.ellipsoid));

    if let Some(ref pm) = rf.prime_meridian {
        obj.insert(
            "prime_meridian".into(),
            prime_meridian_to_json(pm, angle_unit),
        );
    }

    insert_ids(&mut obj, &rf.identifiers);

    Value::Object(obj)
}

fn vertical_datum_to_json(rf: &VerticalReferenceFrame, dynamic: Option<&DynamicCrs>) -> Value {
    let mut obj = Map::new();

    if let Some(dyn_crs) = dynamic {
        obj.insert("type".into(), json!("DynamicVerticalReferenceFrame"));
        obj.insert(
            "frame_reference_epoch".into(),
            json!(dyn_crs.frame_reference_epoch),
        );
    } else {
        obj.insert("type".into(), json!("VerticalReferenceFrame"));
    }

    obj.insert("name".into(), json!(rf.name));

    if let Some(ref anchor) = rf.anchor {
        obj.insert("anchor".into(), json!(anchor));
    }
    if let Some(epoch) = rf.anchor_epoch {
        obj.insert("anchor_epoch".into(), json!(epoch));
    }

    insert_ids(&mut obj, &rf.identifiers);

    Value::Object(obj)
}

fn ensemble_to_json(ens: &DatumEnsemble) -> Value {
    let mut obj = Map::new();
    obj.insert("type".into(), json!("DatumEnsemble"));
    obj.insert("name".into(), json!(ens.name));

    let members: Vec<Value> = ens
        .members
        .iter()
        .map(|m| {
            let mut mobj = Map::new();
            mobj.insert("name".into(), json!(m.name));
            insert_ids(&mut mobj, &m.identifiers);
            Value::Object(mobj)
        })
        .collect();
    obj.insert("members".into(), Value::Array(members));

    if let Some(ref ellipsoid) = ens.ellipsoid {
        obj.insert("ellipsoid".into(), ellipsoid_to_json(ellipsoid));
    }

    // PROJJSON schema says accuracy is a string
    obj.insert("accuracy".into(), json!(ens.accuracy.to_string()));

    insert_ids(&mut obj, &ens.identifiers);

    Value::Object(obj)
}

// ---------------------------------------------------------------------------
// Ellipsoid & Prime Meridian
// ---------------------------------------------------------------------------

fn ellipsoid_to_json(e: &Ellipsoid) -> Value {
    let mut obj = Map::new();
    obj.insert("name".into(), json!(e.name));
    obj.insert(
        "semi_major_axis".into(),
        value_with_optional_unit(e.semi_major_axis, e.unit.as_ref()),
    );
    obj.insert("inverse_flattening".into(), json!(e.inverse_flattening));
    insert_ids(&mut obj, &e.identifiers);
    Value::Object(obj)
}

/// A `PrimeMeridian` without a unit is in `angle_unit`, the unit of the
/// ellipsoidal axes of its CRS, or in degrees if there are none. PROJJSON gives
/// a bare longitude in degrees whatever the axes, so any other unit is named,
/// except for zero, which is the same in any unit.
fn prime_meridian_to_json(pm: &PrimeMeridian, angle_unit: Option<&Unit>) -> Value {
    let unit = pm
        .unit
        .as_ref()
        .or(angle_unit.filter(|unit| pm.irm_longitude != 0.0 && !is_degree(unit)));

    let mut obj = Map::new();
    obj.insert("name".into(), json!(pm.name));
    obj.insert(
        "longitude".into(),
        value_with_optional_unit(pm.irm_longitude, unit),
    );
    insert_ids(&mut obj, &pm.identifiers);
    Value::Object(obj)
}

/// If the unit is present and not the default for the context, emit `{"value": n, "unit": ...}`.
/// Otherwise emit just the number.
fn value_with_optional_unit(value: f64, unit: Option<&Unit>) -> Value {
    match unit {
        Some(u) => {
            json!({
                "value": value,
                "unit": unit_to_json(u),
            })
        }
        None => json!(value),
    }
}

// ---------------------------------------------------------------------------
// Map Projection (Conversion)
// ---------------------------------------------------------------------------

fn conversion_to_json(mp: &MapProjection) -> Value {
    let mut obj = Map::new();
    obj.insert("name".into(), json!(mp.name));
    obj.insert("method".into(), method_to_json(&mp.method));

    if !mp.parameters.is_empty() {
        let params: Vec<Value> = mp.parameters.iter().map(parameter_to_json).collect();
        obj.insert("parameters".into(), Value::Array(params));
    }

    insert_ids(&mut obj, &mp.identifiers);
    Value::Object(obj)
}

fn method_to_json(m: &MapProjectionMethod) -> Value {
    let mut obj = Map::new();
    obj.insert("name".into(), json!(m.name));
    insert_ids(&mut obj, &m.identifiers);
    Value::Object(obj)
}

fn parameter_to_json(p: &MapProjectionParameter) -> Value {
    let mut obj = Map::new();
    obj.insert("name".into(), json!(p.name));
    obj.insert("value".into(), json!(p.value));
    let unit = match &p.unit {
        Some(unit) => unit_to_json(unit),
        None => json!(implied_parameter_unit(&p.name)),
    };
    obj.insert("unit".into(), unit);
    insert_ids(&mut obj, &p.identifiers);
    Value::Object(obj)
}

/// The unit of a parameter whose WKT2 `PARAMETER` does not give one.
///
/// WKT2:2019 (clause 9.3.4) implies degree, metre, or unity, whatever the units of
/// the base CRS and the coordinate system are, but PROJ rejects PROJJSON without an
/// explicit unit. The kind of parameter is recognised by the same words in its name
/// as in PROJ, plus "zone width", an angle that PROJ misses.
fn implied_parameter_unit(name: &str) -> &'static str {
    const ANGLE_WORDS: [&str; 9] = [
        "latitude",
        "longitude",
        "meridian",
        "parallel",
        "azimuth",
        "angle",
        "heading",
        "rotation",
        "zone width",
    ];
    const LENGTH_WORDS: [&str; 3] = ["easting", "northing", "height"];

    let name = name.to_ascii_lowercase();
    let contains_any = |words: &[&str]| words.iter().any(|word| name.contains(word));

    // Scale comes first because of "Scale factor on pseudo standard parallel".
    if contains_any(&["scale", "scaling factor"]) {
        "unity"
    } else if contains_any(&ANGLE_WORDS) {
        "degree"
    } else if contains_any(&LENGTH_WORDS) {
        "metre"
    } else {
        "unity"
    }
}

// ---------------------------------------------------------------------------
// Coordinate System
// ---------------------------------------------------------------------------

/// The unit of the latitude and longitude axes of an ellipsoidal coordinate
/// system, which is also that of a prime meridian that gives none.
fn ellipsoidal_angle_unit(cs: &CoordinateSystem) -> Option<&Unit> {
    if cs.cs_type != CsType::Ellipsoidal {
        return None;
    }
    cs.axes
        .first()
        .and_then(|axis| axis.unit.as_ref())
        .or(cs.cs_unit.as_ref())
}

fn cs_to_json(cs: &CoordinateSystem) -> Value {
    let mut obj = Map::new();
    obj.insert("subtype".into(), json!(cs.cs_type.to_string()));

    let axes: Vec<Value> = cs
        .axes
        .iter()
        .map(|a| axis_to_json(a, cs.cs_unit.as_ref()))
        .collect();
    obj.insert("axis".into(), Value::Array(axes));

    insert_ids(&mut obj, &cs.identifiers);
    Value::Object(obj)
}

fn axis_to_json(axis: &Axis, cs_unit: Option<&Unit>) -> Value {
    let mut obj = Map::new();

    let (name, abbreviation) = split_axis_name_abbrev(&axis.name_abbrev);
    obj.insert("name".into(), json!(name));
    obj.insert("abbreviation".into(), json!(abbreviation));
    obj.insert("direction".into(), json!(axis.direction));

    // Unit: prefer axis-level unit, fall back to CS-level unit
    let effective_unit = axis.unit.as_ref().or(cs_unit);
    if let Some(unit) = effective_unit {
        obj.insert("unit".into(), unit_to_json(unit));
    }

    if let Some(ref meridian) = axis.meridian {
        obj.insert("meridian".into(), meridian_to_json(meridian));
    }

    if let Some(min) = axis.axis_min_value {
        obj.insert("minimum_value".into(), json!(min));
    }
    if let Some(max) = axis.axis_max_value {
        obj.insert("maximum_value".into(), json!(max));
    }
    if let Some(rm) = axis.range_meaning {
        obj.insert(
            "range_meaning".into(),
            json!(match rm {
                RangeMeaning::Exact => "exact",
                RangeMeaning::Wraparound => "wraparound",
            }),
        );
    }

    insert_ids(&mut obj, &axis.identifiers);
    Value::Object(obj)
}

fn meridian_to_json(m: &Meridian) -> Value {
    json!({
        "longitude": m.value,
        "unit": unit_to_json(&m.unit),
    })
}

/// Split "easting (E)" into ("easting", "E").
/// If no parenthesized abbreviation, use the full string as name and empty abbreviation.
fn split_axis_name_abbrev(name_abbrev: &str) -> (&str, &str) {
    if let Some(paren_start) = name_abbrev.rfind('(')
        && let Some(paren_end) = name_abbrev[paren_start..].find(')')
    {
        let name = name_abbrev[..paren_start].trim();
        let abbrev = &name_abbrev[paren_start + 1..paren_start + paren_end];
        return (name, abbrev);
    }
    (name_abbrev, "")
}

// ---------------------------------------------------------------------------
// Unit
// ---------------------------------------------------------------------------

fn unit_to_json(unit: &Unit) -> Value {
    // Use shorthand for well-known units
    match (unit.name.as_str(), unit.conversion_factor) {
        ("metre", Some(1.0)) => return json!("metre"),
        ("degree", Some(f)) if (f - 0.0174532925199433).abs() < 1e-15 => {
            return json!("degree");
        }
        ("unity", Some(1.0)) => return json!("unity"),
        _ => {}
    }

    let mut obj = Map::new();
    let type_str = match unit.keyword {
        UnitKeyword::AngleUnit => "AngularUnit",
        UnitKeyword::LengthUnit => "LinearUnit",
        UnitKeyword::ScaleUnit => "ScaleUnit",
        UnitKeyword::TimeUnit => "TimeUnit",
        UnitKeyword::ParametricUnit => "ParametricUnit",
        UnitKeyword::Unit => "Unit",
    };
    obj.insert("type".into(), json!(type_str));
    obj.insert("name".into(), json!(unit.name));
    if let Some(factor) = unit.conversion_factor {
        obj.insert("conversion_factor".into(), json!(factor));
    }
    insert_ids(&mut obj, &unit.identifiers);
    Value::Object(obj)
}

// ---------------------------------------------------------------------------
// Identifier
// ---------------------------------------------------------------------------

fn id_to_json(id: &Identifier) -> Value {
    let mut obj = Map::new();
    obj.insert("authority".into(), json!(id.authority_name));
    match &id.authority_unique_id {
        AuthorityId::Number(n) => {
            // Emit as integer if it's a whole number
            if *n == (*n as i64) as f64 {
                obj.insert("code".into(), json!(*n as i64));
            } else {
                obj.insert("code".into(), json!(n));
            }
        }
        AuthorityId::Text(s) => {
            obj.insert("code".into(), json!(s));
        }
    }
    if let Some(ref version) = id.version {
        match version {
            AuthorityId::Number(n) => obj.insert("version".into(), json!(n)),
            AuthorityId::Text(s) => obj.insert("version".into(), json!(s)),
        };
    }
    if let Some(ref citation) = id.citation {
        obj.insert("authority_citation".into(), json!(citation));
    }
    if let Some(ref uri) = id.uri {
        obj.insert("uri".into(), json!(uri));
    }
    Value::Object(obj)
}

/// Insert `id` (single) or `ids` (multiple) into a JSON object map.
fn insert_ids(obj: &mut Map<String, Value>, identifiers: &[Identifier]) {
    match identifiers.len() {
        0 => {}
        1 => {
            obj.insert("id".into(), id_to_json(&identifiers[0]));
        }
        _ => {
            let ids: Vec<Value> = identifiers.iter().map(id_to_json).collect();
            obj.insert("ids".into(), Value::Array(ids));
        }
    }
}

// ---------------------------------------------------------------------------
// Usage & Extent
// ---------------------------------------------------------------------------

fn insert_usages(obj: &mut Map<String, Value>, usages: &[Usage]) {
    if usages.is_empty() {
        return;
    }

    // Use the structured `usages` array form
    let arr: Vec<Value> = usages.iter().map(usage_to_json).collect();
    obj.insert("usages".into(), Value::Array(arr));
}

fn usage_to_json(u: &Usage) -> Value {
    let mut obj = Map::new();
    obj.insert("scope".into(), json!(u.scope));
    if let Some(ref area) = u.area {
        obj.insert("area".into(), json!(area));
    }
    if let Some(ref bbox) = u.bbox {
        obj.insert("bbox".into(), bbox_to_json(bbox));
    }
    if let Some(ref ve) = u.vertical_extent {
        obj.insert("vertical_extent".into(), vertical_extent_to_json(ve));
    }
    if let Some(ref te) = u.temporal_extent {
        obj.insert("temporal_extent".into(), temporal_extent_to_json(te));
    }
    Value::Object(obj)
}

fn bbox_to_json(bbox: &BBox) -> Value {
    json!({
        "south_latitude": bbox.lower_left_latitude,
        "west_longitude": bbox.lower_left_longitude,
        "north_latitude": bbox.upper_right_latitude,
        "east_longitude": bbox.upper_right_longitude,
    })
}

fn vertical_extent_to_json(ve: &VerticalExtent) -> Value {
    let mut obj = Map::new();
    obj.insert("minimum".into(), json!(ve.minimum_height));
    obj.insert("maximum".into(), json!(ve.maximum_height));
    if let Some(ref unit) = ve.unit {
        obj.insert("unit".into(), unit_to_json(unit));
    }
    Value::Object(obj)
}

fn temporal_extent_to_json(te: &TemporalExtent) -> Value {
    json!({
        "start": te.start,
        "end": te.end,
    })
}
