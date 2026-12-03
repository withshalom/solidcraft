# NC1 (DSTV) plugins for SolidCraft

Two plugins that let SolidCraft open and write DSTV NC files (`.nc1`, `.nc`), the steel
detailing exchange format for one plate or rolled profile with its holes, contours and markings.
They are plugins, not part of the app: they use only the public plugin interface (`formats@0.2`),
so they install like any other.

| Plugin | Kind | Folder | State |
| --- | --- | --- | --- |
| NC1 Importer | importer | `nc1-importer/` (package), `importer-src/` (crate) | built, tested |
| NC1 Exporter | exporter | `nc1-exporter/` (package), `exporter-src/` (crate) | built, tested |

The latest test report is [`docs/local-build-test-report.md`](docs/local-build-test-report.md).

`shared/nc1.rs` is the reader and writer both crates compile in (`#[path]`), with its own tests.
Written from the published format description; no other reader was consulted.

## What the importer makes

File › Open of a `.nc1` or `.nc` file opens a **new design** holding the plate:

- one sketch `Outline` on XY: the outline (`AK`) and the cut-outs (`IK`) with their **arcs**, the
  round holes and the **slots** (`BO`);
- one extrude `Plate` of the outline's region by the plate's thickness (or the **Thickness** option).
  The cut-outs, holes and slots lie inside the outline, so they are holes in the region. The
  thickness stays editable in the history;
- the header as design properties: `project` (order), `part_number` (piece mark), `material`
  (steel grade), `description` (profile), and everything the header and the markings said under
  `dev.draftcraft.nc1`, so nothing in the file is lost and the exporter can write it back.

### How the file is read

These rules come from the published format description, checked against some 14,000 real plate
files written by several detailing and nesting programs (the files themselves are not part of this
repository):

- **Header:** one field to a line, in the standard's order. A field may hold spaces (`PL1 1/2`,
  `10 GA`, a job name), and a blank line is an empty field: both keep the fields after them in place.
- **Thickness:** programs put a plate's width and thickness in different header fields (most write
  the width as `height` and the thickness in the flange and web fields; some the other way round).
  A plate is no thicker than its outline is wide, so the thickness is the smallest of `height`,
  flange width, flange thickness and web thickness that is not wider than the outline.
- **Arcs:** the third value of an `AK`/`IK` line is the radius of the arc from that corner to the
  next: positive counter-clockwise, negative clockwise, the shorter way round. A round cut-out is
  written as two half circles. Chords up to 0.02 mm longer than the diameter (rounding in the file)
  are accepted.
- **Holes:** `BO` lines give x, y, diameter and depth (0 or none: through). Diameter 0 is a punch
  mark, not a hole.
- **Slots:** a depth with the suffix `l` makes a slot: the next values are its run (dx, dy) and an
  angle that turns the run counter-clockwise. The slot runs from the hole's centre by the run, as
  wide as the diameter. Programs often also write a hole of the same diameter in the slot: it is
  already cut, and the report says so.

What the design does not say the way the file did is in the **import report**:

| Code | Severity | Meaning |
| --- | --- | --- |
| `nc1.no-outline` | degraded | no `AK` block: the plate is the header's length x width |
| `nc1.hole-extra` | degraded | holes with a depth or other extra values are cut as through holes |
| `nc1.arc-straight` | degraded | an arc whose corners are further apart than its diameter is drawn straight |
| `nc1.edge-bevel` | dropped | edges with weld preparation (values after the radius) are cut square |
| `nc1.hole-flange` | dropped | holes on a flange face (`u`, `o`) have no place on a plate |
| `nc1.hole-outside` | dropped | holes not wholly inside the plate |
| `nc1.hole-mark` | dropped | punch marks (diameter 0) |
| `nc1.cutout-skipped` | dropped | a cut-out not wholly inside the plate, or with no area |
| `nc1.extra-outline` | dropped | more than one outline: the first is drawn |
| `nc1.hole-inside` | info | a hole wholly inside a slot or cut-out, or the same hole twice: already cut |
| `nc1.kept-block` | info | `SI` and other blocks, kept as text in the properties |
| `nc1.note` | info | lines of the file that were skipped |

A rolled profile (beam, channel, angle, tube: code other than `B`, `BL`, `PL`, `FL`) is refused
with its profile name, never drawn wrong.

## What the exporter writes

File › Export › **DSTV NC (NC1)** writes the open design as a `.nc1` file, when the design is a
plate the way the importer makes it. It reads the design only through three read-only commands
(`document.inspect`, `sketch.inspect`, `inspect.measure`) and has no file access at all.

- the region of the sketch with the most holes, then the most area: its outline as `AK`, its
  cut-outs as `IK`, its round holes and slots as `BO`, all on the front face (`v`);
- arcs as the files write them: the radius on the corner the arc leaves, negative when the contour
  walks it clockwise, an arc of more than half a turn written as two;
- a hole shaped as a slot (two lines and two half circles) as a slotted `BO` hole;
- length, width and thickness from the solid as it is now, so an edited plate exports as edited.
  When the solid is still the size the importer built, the file's own header values are written
  back unchanged;
- the header and the kept blocks (`SI` markings and the like) the importer stored under
  `dev.draftcraft.nc1`; for a design that did not come from NC1, the part number, material,
  project and description properties, profile `PL<thickness>*<width>` and code `B`.

It refuses, with the reason, a design that is not one plate: more than one body, no sketch, a sketch
off the XY plane, or a spline or ellipse in a contour.

### Round trip

Importing the exported file again gives the same plate. Checked on the real host with 746 real
plates (a sample across the programs and shapes in the corpus: arcs, round cut-outs, slots, bevels,
plates with no outline), each imported, exported and imported again: all 746 have the same volume,
holes, slots, cut-outs, thickness, grade, profile and header sizes. The plugins' own test cases
(`nc1-importer/tests`, `nc1-exporter/tests`) are made-up plates, not copies of any file.

The real files were shared for testing by SteelTech Ben ([@Steeltech-ben](https://github.com/Steeltech-ben))
of the SteelCraft team at DraftCraft Engineering Ventures, and by DraftCraft Engineering Ventures; they
are customer work and stay private.

## Build and test

Needs Rust with the `wasm32-unknown-unknown` target and `wasm-tools`.

```sh
cd plugins/nc1/importer-src
mkdir -p wit && cp ../../../crates/craft-plugin/wit/plugin.wit wit/
cargo test                                            # the reader, the plate, the design (native)
cargo build --release --target wasm32-unknown-unknown
wasm-tools component new target/wasm32-unknown-unknown/release/nc1_importer_src.wasm \
    -o ../nc1-importer/nc1-importer.wasm
solidcraft-cli plugin check ../nc1-importer
solidcraft-cli plugin test ../nc1-importer --require-cases   # builds the plate and measures its volume
```

The exporter builds the same way from `exporter-src` into `nc1-exporter/nc1-exporter.wasm`; its
crate tests read saved replies of the three commands from `exporter-src/tests-data/`.

To check the reader and the plate builder against a folder of your own files (nothing is written):
`cargo run --release --example corpus -- <folder>` in `importer-src` prints one JSON line per file
(read, round trip, plate built, losses, area, volume, thickness, holes, slots, cut-outs).

To export from the command line, install a package (a `.zip` of `plugin.json` and the `.wasm`) and
run `file.export` with `format` set to `nc1-exporter.write`; to import, `file.import` with
`nc1-importer.open`.

The built `.wasm` files are not committed.
