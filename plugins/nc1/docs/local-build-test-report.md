# NC1 (DSTV) plugins: local build test report

| | |
| --- | --- |
| Date | 2026-12-03 |
| Plugins | NC1 (DSTV) Importer `nc1-importer` 0.1.0, NC1 (DSTV) Exporter `nc1-exporter` 0.1.0 |
| Released from | [DraftCraft-DEV/nc1-import-plugin](https://github.com/DraftCraft-DEV/nc1-import-plugin) `5999cd9`, [DraftCraft-DEV/nc1-export-plugin](https://github.com/DraftCraft-DEV/nc1-export-plugin) `4f2c0ea` |
| Host app | SolidCraft by Tangency Labs ([tangency-labs/solidcraft](https://github.com/tangency-labs/solidcraft)) |
| Developed in | `withshalom/solidcraft` (fork of SolidCraft), branch `claude/nc1-plugins` (`plugins/nc1`), the record of development |
| Made by | DraftCraft Engineering Ventures {D.E.V.}; MIT OR Apache-2.0 |
| Verdict | **Ready to release.** Every test passed on both the local build and the official release, with no differences. |

This report records how the two plugins were built and tested on a local build of SolidCraft and on
SolidCraft's official release, with the exact packages that will be released as `v0.1.0`.

## 1. Summary

| Test | Host | Result |
| --- | --- | --- |
| Crate tests (reader, plate, design, exporter) | native | importer 38 of 38, exporter 26 of 26 |
| fmt, clippy `-D warnings` (native and wasm32) | native | clean |
| `plugin check` (package folder and release zip) | SolidCraft 0.54.0 local build | no problems, both plugins |
| `plugin test --require-cases` (made-up cases) | 0.54.0 local build, and 0.54.1 release in CI | importer 2 of 2, exporter 3 of 3 |
| Reader over every real file | native | 14,280 of 14,280 read; all write back identically |
| Plate builder over every real file | native | 13,585 plates built; 675 rolled profiles refused by name; 20 header-only files refused |
| Expected volume, 746 sampled real plates | 0.54.0 local build | 746 of 746 pass (exact expected volume) |
| Expected volume, 746 sampled real plates | 0.54.1 official release | 746 of 746 pass (exact expected volume) |
| Round trip, import → export → import, 746 plates | 0.54.0 local build | 746 of 746 identical: volume, holes, slots, cut-outs, thickness, grade, profile, header |
| Round trip, import → export → import, 746 plates | 0.54.1 official release | 746 of 746 identical: volume, holes, slots, cut-outs, thickness, grade, profile, header |
| Plate face area against the drawing's own DXF | native | 191 of 191 within 0.1 %, same loop counts |
| GitHub CI on both plugin repositories | 0.54.1 release CLI | green on the first run |

## 2. How to get a local build

The plugins are not part of SolidCraft. A "local build" is SolidCraft (built from source, or a release)
with the two plugin packages installed. Both ways were tested.

### A. SolidCraft from source, with the plugins (the development record)

```sh
git clone https://github.com/withshalom/solidcraft && cd solidcraft
git switch claude/nc1-plugins
cargo build --release -p solidcraft -p solidcraft-cli      # the app and the CLI, from source

# Build each plugin package (needs the wasm32-unknown-unknown target and wasm-tools).
for k in importer exporter; do
  (cd plugins/nc1/$k-src && mkdir -p wit && cp ../../../crates/craft-plugin/wit/plugin.wit wit/ \
    && cargo build --release --target wasm32-unknown-unknown \
    && wasm-tools component new target/wasm32-unknown-unknown/release/nc1_${k}_src.wasm \
         -o ../nc1-$k/nc1-$k.wasm)
  target/release/solidcraft-cli plugin test plugins/nc1/nc1-$k --require-cases
done
```

Then install each package folder as a `.zip` (`plugin.json` and the `.wasm`) in the app:
**Preferences › Plugins › Install plugin…**. The branch changes nothing outside `plugins/`: the app is
SolidCraft's `main` at `794cb25980` (2 December 2026, version 0.54.0).

### B. Released SolidCraft, with the plugins from their own repositories (what users get)

```sh
git clone https://github.com/DraftCraft-DEV/nc1-import-plugin && cd nc1-import-plugin
scripts/build.sh                                   # target/nc1-importer.zip
solidcraft-cli plugin check target/nc1-importer.zip
solidcraft-cli plugin test nc1-importer --require-cases
```

The same for `nc1-export-plugin`. Install SolidCraft 0.54.0 or later from its releases, then install
both zips. After `v0.1.0` is tagged, the zips come from each repository's release page instead.

## 3. What was tested

### Builds

| Item | Version |
| --- | --- |
| Machine | Linux x86_64, 4 cores (cloud container) |
| Rust | 1.97.0 |
| wasm-tools | 1.264.0 |
| SolidCraft, local build | 0.54.0, built from source at `794cb25980` |
| SolidCraft, official release | 0.54.1, `solidcraft-cli-0.54.1-linux-x86_64.tar.gz` |
| `nc1-importer.zip` (release candidate) | SHA-256 `ec4a9b62b1009b7b69865bf79e474bc27ebfad1b5a423f0d76247936099aaf38` |
| `nc1-exporter.zip` (release candidate) | SHA-256 `61fa01190523f93b6d98523d738265f363ddef7361adefc17f55d3bc23a68050` |

The plugins' interface file (WIT) is the same in SolidCraft 0.54.0, 0.54.1 and `main` on 3 December.

### Test files

- **Real DSTV files: 14,280.** 13,575 from DraftCraft Engineering Ventures and 705 shared by SteelTech
  Ben ([@Steeltech-ben](https://github.com/Steeltech-ben)), with 191 matching DXF drawings. They come
  from several detailing and nesting programs. They are customer work: they are not in any repository,
  and this report names none of them. Only DSTV files were used.
- **The 746-plate sample:** chosen across the corpus to cover each program and each feature (arcs, round
  cut-outs, slots, bevels, punch marks, plates with no outline). Each sample file has an expected volume
  computed by the reader from the file alone.
- **Made-up plates** in each plugin's `tests/` folder (a plain plate; a plate with a rounded corner, a
  round cut-out, a slot and a hole), with volumes computed by hand.

## 4. Results

### 4.1 Reader, over every real file

| Set | Files | Read | Written back identically | Plates built | Rolled profiles refused | Other refused |
| --- | --- | --- | --- | --- | --- | --- |
| D.E.V. | 13,575 | 13,575 | 13,575 | 13,283 | 272 | 20 |
| SteelTech Ben | 705 | 705 | 705 | 302 | 403 | 0 |

Rolled profiles refused, by code: `L` 251, `I` 213, `M` 166, `U` 36, `RU` 8, `T` 1. The 20 other
refusals are plate files with a header only: no outline, and no length and width to draw one from.

Built plates carry 65,059 holes, 4,042 slots and 3,119 cut-outs.

What the import reports say (files with the code, built plates only):

| Code | Meaning | D.E.V. files | Ben's files |
| --- | --- | --- | --- |
| `nc1.kept-block` | markings and other blocks (`SI`, `KO`, `PU`, `KA`) kept as text | 8,685 | 60 |
| `nc1.edge-bevel` | weld preparation cut square | 2,287 (4,721 edges) | 126 (4,258 edges) |
| `nc1.hole-inside` | a hole already cut by a slot or cut-out | 92 (245 holes) | 0 |
| `nc1.no-outline` | plate made from the header's length and width | 61 | 0 |
| `nc1.cutout-skipped` | a cut-out not wholly inside the plate | 25 | 0 |
| `nc1.hole-mark` | punch marks (diameter 0) | 22 (118 marks) | 0 |
| `nc1.hole-extra` | holes with a depth or extra values, cut through | 16 (60 holes) | 0 |
| `nc1.arc-straight` | an arc shorter than its chord, drawn straight | 11 (54 edges) | 0 |
| `nc1.hole-flange` | a hole on a flange face of a plate | 8 | 0 |
| `nc1.extra-outline` | a second outline, left out | 2 | 0 |
| `nc1.hole-outside` | a hole outside the plate | 1 | 0 |

### 4.2 Against the drawings (DXF)

All 191 of Ben's plates that have a DXF drawing were compared with it. The DXFs are in inches, with the
outline on a cutting layer and the holes on their own layers. The face area of every plate matches its
DXF within 0.1 %, with the same number of loops (outline, holes, slots, cut-outs).

### 4.3 On the real SolidCraft host

Each of the 746 sampled plates was imported by SolidCraft with the importer, and the solid's volume was
measured by SolidCraft (`plugin test`, expected volume from the file):

| Host | Passed |
| --- | --- |
| 0.54.0 local build | 746 of 746 pass (exact expected volume) |
| 0.54.1 official release | 746 of 746 pass (exact expected volume) |

### 4.4 Round trip

Each plate was imported, exported with the exporter, and the exported file read again. Compared: volume,
holes, slots, cut-outs, thickness, grade, profile, code, order, and the header sizes and other fields.

| Host | Result |
| --- | --- |
| 0.54.0 local build | 746 of 746 identical: volume, holes, slots, cut-outs, thickness, grade, profile, header |
| 0.54.1 official release | 746 of 746 identical: volume, holes, slots, cut-outs, thickness, grade, profile, header |

## 5. Problems found and fixed during this QC

| Problem (found with real files) | Effect before | Fix |
| --- | --- | --- |
| The header was split on spaces | profiles such as `PL1 1/2` and empty fields moved every later field | one field to a line; a blank line is an empty field |
| Arcs were ignored | 3,027 plates lost corner radii; 2,234 round cut-outs were dropped | arcs read and drawn; round cut-outs from two half circles |
| Thickness taken from one field | wrong thickness where a program wrote width and thickness the other way | smallest header size no wider than the outline |
| A plate with no outline used the flange width | 6.35 mm strips instead of plates | width = the larger of `height` and flange width |
| Depth 0 counted as an extra value | false `hole-extra` reports | depth 0 is a through hole |
| Punch marks counted as holes outside | false `hole-outside` reports | own code, `nc1.hole-mark` |
| Slot run not turned by its angle | 61 slots fell outside their plates | run turned counter-clockwise by the angle (1 left, a real one) |
| A slot plus a hole at its middle | volume counted twice | `nc1.hole-inside`: already cut |
| Half-circle chords 0.01 mm over the diameter | cut-outs refused | 0.02 mm slack, radius from the chord |
| Exporter picked the largest region | it exported a cut-out as the plate | the region with the most holes, then area |
| Exporter wrote the width as flange width | header changed on export | flange fields are the thickness |
| Header sizes rewritten from the solid | 4 rounded plates changed size by up to 0.7 mm | exact arc extents; the file's own sizes kept while unchanged |
| Quantity written as `2.0` | some machines expect a whole number | written as `2` |

## 6. Known limits (reported, never silent)

- Rolled profiles (beams, channels, angles, tubes) are refused with their profile name. They are the next
  step, in SteelCraft first.
- Weld preparation (bevels) is cut square (`nc1.edge-bevel`).
- Markings (`SI`), punch marks (`PU`, `KO`) and bends (`KA`) are kept as text and written back, not
  drawn.
- The exporter writes one plate on the front face; a design of several bodies is refused.

## 7. Reproducing these results

- Crate tests and the corpus run: `cargo test`, and `cargo run --release --example corpus -- <folder>` in
  the importer, which prints one JSON line per file.
- Host checks: `solidcraft-cli plugin test <package> --require-cases` with one test case per file
  (`{"entry":"open","file":"x.nc1","expect":{"model":{"total":{"volume_mm3":V}}}}`), at most 256 cases per
  run.
- Round trip: `solidcraft-cli run` with `plugin.install`, then `file.import` and `file.export` per file,
  run with a fresh `HOME` so the plugins install cleanly; then the corpus run over the exported files.

The real files are not in this repository; anyone with their own DSTV files can run the same checks.
