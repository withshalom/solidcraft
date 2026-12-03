// Copyright (c) 2026 DraftCraft Engineering Ventures {D.E.V.} and contributors.
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Runs the reader and the plate builder over a folder of NC1 files and prints one JSON line per
//! file: what read, what round-tripped, what was built, and the checks against the header.
//! `cargo run --release --example corpus -- <folder>`
use nc1_importer_src::{nc1, plate};
use serde_json::json;

fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("nc1") || x.eq_ignore_ascii_case("nc")) {
            out.push(p);
        }
    }
}

fn main() {
    let Some(root) = std::env::args().nth(1) else { return eprintln!("usage: corpus <folder>") };
    let mut files = Vec::new();
    walk(std::path::Path::new(&root), &mut files);
    files.sort();
    for p in files {
        let name = p.strip_prefix(&root).unwrap_or(&p).to_string_lossy().into_owned();
        let Ok(bytes) = std::fs::read(&p) else { continue };
        let line = match nc1::read_nc1_bytes(&bytes) {
            Err(e) => json!({"file": name, "read": "error", "error": e}),
            Ok(part) => {
                let again = nc1::read_nc1(&nc1::write_nc1(&part));
                let round = match &again {
                    Ok(b) if *b == part => "same".to_string(),
                    Ok(_) => "differs".to_string(),
                    Err(e) => format!("error: {e}"),
                };
                let h = &part.header;
                let v = |n: &Option<nc1::Nc1Num>| n.as_ref().map(|n| n.value);
                let built = plate::Plate::new(&part, None);
                let (build, codes, area, vol, bbox, thick) = match &built {
                    Err(e) => (format!("refused: {e}"), vec![], None, None, None, None),
                    Ok(pl) => {
                        let (w, h) = plate::plate_extent(&pl.outline);
                        let codes: Vec<String> = pl.losses.iter().map(|l| format!("{}:{}", l.code, l.subject)).collect();
                        ("built".to_string(), codes, Some(pl.area()), Some(pl.volume()), Some([w, h]), Some(pl.thickness))
                    }
                };
                json!({
                    "file": name, "read": "ok", "round": round, "notes": part.notes,
                    "code": h.code, "profile": h.profile, "grade": h.steel_grade,
                    "length": v(&h.length), "height": v(&h.height), "flange_width": v(&h.flange_width),
                    "flange_thickness": v(&h.flange_thickness), "web_thickness": v(&h.web_thickness), "radius": v(&h.radius),
                    "rest": h.rest, "outlines": part.outlines.len(), "cutouts": part.cutouts.len(), "holes": part.holes.len(), "built_slots": built.as_ref().map(|p| p.slots.len()).unwrap_or(0), "built_holes": built.as_ref().map(|p| p.holes.len()).unwrap_or(0), "built_cutouts": built.as_ref().map(|p| p.cutouts.len()).unwrap_or(0),
                    "hole_faces": part.holes.iter().map(|x| x.face.map(|f| format!("{f:?}")).unwrap_or_default()).collect::<Vec<_>>(),
                    "hole_rest": part.holes.iter().filter(|x| !x.rest.is_empty()).count(),
                    "other": part.other.iter().map(|b| b.code.clone()).collect::<Vec<_>>(),
                    "outline_faces": part.outlines.iter().map(|c| c.points.first().and_then(|p| p.face).map(|f| format!("{f:?}")).unwrap_or_default()).collect::<Vec<_>>(),
                    "build": build, "losses": codes, "area": area, "volume": vol, "bbox": bbox, "thickness": thick,
                })
            }
        };
        println!("{line}");
    }
}
