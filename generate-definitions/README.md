# generate-definitions

Generates the files that `epsg-utils` embeds from the EPSG Dataset:

- `src/definitions/epsg.bin`: the CRS definitions, from the WKT files
- `src/datum_shifts/datum_shifts.bin`: the transformations to WGS 84, from the
  PostgreSQL scripts, because the WKT files do not have their areas

## Update to a new version of the EPSG Dataset

Run all commands from the root of the repository.

1. Download the **WKT** and the **PostgreSQL** files of the new version from
   <https://epsg.org/download-dataset.html> (this needs a login). Unpack them to
   `data-raw`, which git ignores:

   ```
   data-raw/EPSG-v13_113-WKT/EPSG-CRS-*.wkt
   data-raw/EPSG-v13_113-PostgreSQL/*.sql
   ```

2. Change the version in `WKT_DIR` and `SQL_DIR` in
   `generate-definitions/src/main.rs`. Both must be the same version.

3. Generate the embedded files:

   ```sh
   cargo run -p generate-definitions --release
   ```

4. Generate `src/wkt1/esri_alias_data.rs`, which takes the names of datums,
   ellipsoids, and units from the new definitions:

   ```sh
   cargo run -p generate-definitions --release --bin esri_aliases
   cargo fmt --all
   ```

5. Run the tests. Some compare with values of the dataset, so check whether a
   failure is a change that EPSG made, and update the test if it is.

   ```sh
   cargo test --workspace
   ```

6. Update the version and the number of definitions in `README.md` and
   `src/lib.rs`, and add the new version to `CHANGELOG.md`.
