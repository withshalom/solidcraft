# NC1 (DSTV) plugins for SolidCraft

Two plugins that let SolidCraft open and write DSTV NC files (`.nc1`, `.nc`), the steel
detailing exchange format for one plate or rolled profile with its holes, contours and markings.
They are plugins, not part of the app: they use only the public plugin interface (`formats@0.2`),
so they install like any other.

| Plugin | Kind | Folder | State |
| --- | --- | --- | --- |
| NC1 Importer | importer | `nc1-importer/` (package), `importer-src/` (crate) | built, tested |
| NC1 Exporter | exporter | `exporter/`, `exporter-src/` | next |

`shared/nc1.rs` is the reader and writer both crates compile in (`#[path]`), with its own tests.
Written from the published format description; no other reader was consulted.

## What the importer makes

File › Open of a `.nc1` or `.nc` file opens a **new design** holding the plate:

- one sketch `Outline` on XY: the outline (`AK`), the cut-outs (`IK`) and the holes (`BO`, round);
- one extrude `Plate` of the outline's region by the plate's thickness (web thickness from the
  header, else flange thickness; or the **Thickness** option). The cut-outs and holes lie inside
  the outline, so they are holes in the region. The thickness stays editable in the history;
- the header as design properties: `project` (order), `part_number` (piece mark), `material`
  (steel grade), `description` (profile), and everything the header and the markings said under
  `dev.draftcraft.nc1`, so nothing in the file is lost and the exporter can write it back.

What the design does not say the way the file did is in the **import report**:

| Code | Severity | Meaning |
| --- | --- | --- |
| `nc1.corner-radius` | degraded | corners with a radius are drawn straight |
| `nc1.hole-extra` | degraded | holes with depth/slot fields are cut as round through holes |
| `nc1.no-outline` | degraded | no `AK` block: the plate is the header's length x width |
| `nc1.hole-flange` | dropped | holes on a flange face (`u`, `o`) have no place on a plate |
| `nc1.hole-outside` | dropped | holes with no diameter or not wholly inside the plate |
| `nc1.cutout-skipped` | dropped | a cut-out not wholly inside the plate |
| `nc1.extra-outline` | dropped | more than one outline: the first is drawn |
| `nc1.kept-block` | info | `SI` and other blocks, kept as text in the properties |

A rolled profile (beam, channel, angle, tube: code other than `B`, `BL`, `PL`, `FL`) is refused
with its profile name, never drawn wrong.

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

The built `.wasm` is not committed.
