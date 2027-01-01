//! What the comparisons with PROJ share: a small safe wrapper of PROJ, and the
//! same operations with proj4rs. See `README.md`.
//!
//! The `proj` crate is not used because it only transforms two dimensions, and does
//! not normalize the axis order of a single operation.

use std::ffi::CString;
use std::ptr::{null, null_mut};

use epsg_utils::{Crs, epsg_to_wkt2, parse_wkt2};
use proj_sys::*;
use proj4rs::adaptors::transform_vertex_2d;

/// A point as x, y. Longitude and latitude are in degrees.
pub type Point = (f64, f64);

/// A PROJ context.
pub struct Proj(*mut PJ_CONTEXT);

impl Proj {
    pub fn new() -> Self {
        // SAFETY: the context is valid until it is dropped.
        unsafe {
            let context = proj_context_create();
            assert!(!context.is_null());
            proj_log_level(context, PJ_LOG_LEVEL_PJ_LOG_NONE);
            proj_context_set_enable_network(context, 0);
            Self(context)
        }
    }

    /// Anything that PROJ reads, such as `EPSG:4326`, WKT, or the URN of a
    /// coordinate operation. `None` if PROJ does not know it.
    pub fn create(&self, definition: &str) -> Option<Object<'_>> {
        let definition = CString::new(definition).unwrap();
        // SAFETY: both pointers are valid, and PROJ copies the string.
        self.object(unsafe { proj_create(self.0, definition.as_ptr()) })
    }

    /// The CRS of an EPSG code. `None` if PROJ does not know it, which `create()`
    /// is very slow to find out.
    pub fn epsg_crs(&self, code: i32) -> Option<Object<'_>> {
        let code = CString::new(code.to_string()).unwrap();
        // SAFETY: the strings are valid, and the options may be null.
        self.object(unsafe {
            proj_create_from_database(
                self.0,
                c"EPSG".as_ptr(),
                code.as_ptr(),
                PJ_CATEGORY_PJ_CATEGORY_CRS,
                0,
                null(),
            )
        })
    }

    /// The transformation that PROJ chooses for each point.
    pub fn transformation(&self, source: &str, target: &str) -> Option<Object<'_>> {
        let (source, target) = (self.create(source)?, self.create(target)?);
        // SAFETY: all objects are of this context. The area and the options may be
        // null.
        let object = self.object(unsafe {
            proj_create_crs_to_crs_from_pj(self.0, source.pj, target.pj, null_mut(), null())
        })?;
        object.normalized()
    }

    /// A single transformation of the EPSG Dataset.
    pub fn epsg_operation(&self, code: i32) -> Option<Object<'_>> {
        self.create(&format!("urn:ogc:def:coordinateOperation:EPSG::{code}"))?
            .normalized()
    }

    fn object(&self, pj: *mut PJ) -> Option<Object<'_>> {
        (!pj.is_null()).then_some(Object { proj: self, pj })
    }
}

impl Default for Proj {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Proj {
    fn drop(&mut self) {
        // SAFETY: the objects borrow the context, so none is left.
        unsafe { proj_context_destroy(self.0) };
    }
}

/// A CRS or a transformation.
pub struct Object<'a> {
    proj: &'a Proj,
    pj: *mut PJ,
}

impl<'a> Object<'a> {
    /// The same with x, y (longitude, latitude) for input and output, whatever
    /// order the CRSs define.
    fn normalized(self) -> Option<Object<'a>> {
        // SAFETY: the object is valid, and the result is a new one.
        (self.proj).object(unsafe { proj_normalize_for_visualization(self.proj.0, self.pj) })
    }

    /// Transform a point with the height 0. `None` if PROJ cannot.
    pub fn forward(&self, (x, y): Point) -> Option<Point> {
        let [x, y, _] = self.transform(PJ_DIRECTION_PJ_FWD, [x, y, 0.0])?;
        Some((x, y))
    }

    /// The same in the other direction.
    pub fn inverse(&self, (x, y): Point) -> Option<Point> {
        let [x, y, _] = self.transform(PJ_DIRECTION_PJ_INV, [x, y, 0.0])?;
        Some((x, y))
    }

    /// The same as `forward()` in three dimensions, for geocentric CRSs.
    pub fn forward_3d(&self, point: [f64; 3]) -> Option<[f64; 3]> {
        self.transform(PJ_DIRECTION_PJ_FWD, point)
    }

    fn transform(&self, direction: PJ_DIRECTION, [x, y, z]: [f64; 3]) -> Option<[f64; 3]> {
        // SAFETY: the object is valid, and PROJ writes all of the union.
        let result = unsafe {
            // Infinity stands for no time.
            let coord = proj_coord(x, y, z, f64::INFINITY);
            proj_trans(self.pj, direction, coord).xyz
        };
        let result = [result.x, result.y, result.z];
        result.iter().all(|v| v.is_finite()).then_some(result)
    }

    /// Where a CRS is used.
    pub fn area(&self) -> Option<Area> {
        let (mut west, mut south, mut east, mut north) = (0.0, 0.0, 0.0, 0.0);
        // SAFETY: the object is valid. The name may be null.
        let found = unsafe {
            proj_get_area_of_use(
                self.proj.0,
                self.pj,
                &mut west,
                &mut south,
                &mut east,
                &mut north,
                null_mut(),
            )
        };
        // -1000 stands for unknown.
        (found != 0 && west != -1000.0).then_some(Area {
            west,
            south,
            east,
            north,
        })
    }
}

impl Drop for Object<'_> {
    fn drop(&mut self) {
        // SAFETY: nothing else has the pointer.
        unsafe { proj_destroy(self.pj) };
    }
}

/// A bounding box in degrees. It crosses the antimeridian if west > east.
#[derive(Clone, Copy, Debug)]
pub struct Area {
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
}

impl Area {
    /// The center, and a point in each quarter. The center alone could hide a
    /// wrong sign, because it is often near to the origin of a projection.
    pub fn points(self) -> [Point; 5] {
        let mut width = self.east - self.west;
        if width < 0.0 {
            width += 360.0;
        }
        let height = self.north - self.south;
        [
            (0.5, 0.5),
            (0.25, 0.25),
            (0.25, 0.75),
            (0.75, 0.25),
            (0.75, 0.75),
        ]
        .map(|(x, y)| {
            let longitude = self.west + width * x;
            let longitude = if longitude > 180.0 {
                longitude - 360.0
            } else {
                longitude
            };
            (longitude, self.south + height * y)
        })
    }
}

/// Transform a point between two PROJ strings with proj4rs, in degrees like PROJ.
pub fn proj4rs_transform(
    source: &str,
    target: &str,
    (x, y): Point,
) -> Result<Point, proj4rs::errors::Error> {
    let source = proj4rs::Proj::from_proj_string(source)?;
    let target = proj4rs::Proj::from_proj_string(target)?;
    let point = if source.is_latlong() {
        (x.to_radians(), y.to_radians())
    } else {
        (x, y)
    };
    let (x, y) = transform_vertex_2d(&source, &target, point)?;
    Ok(if target.is_latlong() {
        (x.to_degrees(), y.to_degrees())
    } else {
        (x, y)
    })
}

/// The distance of two projected points, in their unit.
pub fn distance(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// The distance of two near points in metres, given in degrees.
pub fn distance_on_earth(a: Point, b: Point) -> f64 {
    const DEGREE: f64 = 111_320.0;
    // -180 and 180 are the same.
    let longitude = (a.0 - b.0 + 540.0).rem_euclid(360.0) - 180.0;
    (longitude * a.1.to_radians().cos()).hypot(a.1 - b.1) * DEGREE
}

/// The definition of an EPSG code that this crate has.
pub fn epsg(code: i32) -> Crs {
    parse_wkt2(&epsg_to_wkt2(code).unwrap()).unwrap()
}

/// Every EPSG code that this crate has, with its definition.
pub fn all_epsg() -> impl Iterator<Item = (i32, Crs)> {
    // All codes of the dataset are in this range.
    (1024..=32767).filter_map(|code| {
        let wkt = epsg_to_wkt2(code).ok()?;
        Some((code, parse_wkt2(&wkt).unwrap()))
    })
}
