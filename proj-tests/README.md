# proj-tests

Reprojects points with epsg-utils + [proj4rs](https://crates.io/crates/proj4rs),
and compares the coordinates with the ones of PROJ:

- `tests/reprojection.rs`: between two CRSs, with the datum shift that PROJ
  chooses, for a selection of CRSs
- `tests/datum_shifts.rs`: to WGS 84, with every shift of `shifts_to_wgs84()`
- `tests/projections.rs`: to every projected CRS, without a datum shift

Run them from the root of the repository:

```sh
cargo test -p proj-tests
```

They are in their own crate because they build PROJ from source, which takes a
few minutes the first time. This needs CMake, a C++ compiler, and the `sqlite3`
command. `cargo test` without `-p` or `--workspace` does not run them.

PROJ runs without its grid files, and does not access the network. Its database
can be based on another version of the EPSG Dataset than this crate. What it does
not know is skipped, and each test checks that it has compared enough.
