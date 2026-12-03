// Copyright (c) 2026 DraftCraft Engineering Ventures {D.E.V.} and contributors.
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde_json::{Value, json};

use crate::{nc1, part};

fn data(name: &str) -> Value {
    let text = match name {
        "inspect" => include_str!("../tests-data/inspect.json"),
        "sketch" => include_str!("../tests-data/sketch.json"),
        _ => include_str!("../tests-data/measure.json"),
    };
    serde_json::from_str(text).expect("saved reply is JSON")
}

#[test]
fn the_plate_is_found_and_written() {
    assert_eq!(part::first_sketch(&data("inspect")), Some(1));
    let p = part::build(&data("inspect"), &data("sketch"), &data("measure")).expect("a plate");
    assert_eq!(p.outlines.len(), 1);
    assert_eq!(p.outlines[0].points.len(), 5, "four corners and the closing point");
    assert_eq!(p.cutouts.len(), 1);
    assert_eq!(p.holes.len(), 2);
    assert_eq!(p.holes[0].diameter.value, 22.0);
    let h = &p.header;
    assert_eq!((h.piece.as_str(), h.steel_grade.as_str(), h.order.as_str(), h.drawing.as_str()), ("B-7", "S355JR", "1001", "D-12"));
    assert_eq!((h.length.as_ref().map(|n| n.value), h.web_thickness.as_ref().map(|n| n.value)), (Some(400.0), Some(10.0)));
    assert_eq!(p.other.len(), 1, "the SI marking is written back");
}

#[test]
fn what_is_written_reads_back_as_the_same_plate() {
    let p = part::build(&data("inspect"), &data("sketch"), &data("measure")).expect("a plate");
    let text = nc1::write_nc1(&p);
    let q = nc1::read_nc1(&text).expect("reads");
    assert_eq!(q.holes.len(), 2);
    assert_eq!(q.cutouts.len(), 1);
    assert_eq!(q.outlines[0].points.len(), p.outlines[0].points.len());
    assert_eq!(q.header.piece, "B-7");
    assert_eq!(q.other[0].code, "SI");
}

#[test]
fn a_sketch_off_the_xy_plane_is_refused() {
    let mut s = data("sketch");
    s["plane"]["x_dir"] = json!([0.0, 1.0, 0.0]);
    let err = part::build(&data("inspect"), &s, &data("measure")).expect_err("refused");
    assert!(err.contains("XY plane"), "{err}");
}

#[test]
fn a_spline_in_the_outline_is_refused_by_name() {
    let mut s = data("sketch");
    s["curves"][0]["type"] = json!("spline");
    let err = part::build(&data("inspect"), &s, &data("measure")).expect_err("refused");
    assert!(err.contains("spline") && err.contains("l1"), "{err}");
}

/// A sketch reply in `sketch.inspect`'s shape: a 100 x 100 plate whose corner at (100, 0) is
/// rounded (radius 10, the arc counter-clockwise from (90, 0) to (100, 10)), with a slot of width
/// 20 from (50, 40) to (50, 60) and a round cut-out of two half circles.
fn rounded() -> Value {
    let line = |id: &str, a: [f64; 2], b: [f64; 2]| json!({"id": id, "type": "line", "start_at": a, "end_at": b});
    let arc = |id: &str, c: [f64; 2], a: [f64; 2], b: [f64; 2], r: f64| json!({"id": id, "type": "arc", "center_at": c, "start_at": a, "end_at": b, "radius": r});
    json!({
        "plane": {"x_dir": [1.0, 0.0, 0.0], "y_dir": [0.0, 1.0, 0.0]},
        "curves": [
            line("l1", [0.0, 0.0], [90.0, 0.0]), arc("a1", [90.0, 10.0], [90.0, 0.0], [100.0, 10.0], 10.0),
            line("l2", [100.0, 10.0], [100.0, 100.0]), line("l3", [100.0, 100.0], [0.0, 100.0]), line("l4", [0.0, 100.0], [0.0, 0.0]),
            // The slot: right side, top cap, left side, bottom cap.
            line("l5", [60.0, 40.0], [60.0, 60.0]), arc("a2", [50.0, 60.0], [60.0, 60.0], [40.0, 60.0], 10.0),
            line("l6", [40.0, 60.0], [40.0, 40.0]), arc("a3", [50.0, 40.0], [40.0, 40.0], [60.0, 40.0], 10.0),
            // A round cut-out as two half circles, one of them stored the other way round.
            arc("a4", [20.0, 80.0], [25.0, 80.0], [15.0, 80.0], 5.0), arc("a5", [20.0, 80.0], [15.0, 80.0], [25.0, 80.0], 5.0),
        ],
        "profiles": [{"area_mm2": 9000.0, "curves": ["l1", "a1", "l2", "l3", "l4"], "holes": [["l5", "a2", "l6", "a3"], ["a4", "a5"]]}],
    })
}

#[test]
fn arcs_are_written_with_their_signed_radius_and_a_slot_as_a_slotted_hole() {
    let p = part::build(&data("inspect"), &rounded(), &data("measure")).expect("a plate");
    let pts = &p.outlines[0].points;
    let r: Vec<f64> = pts.iter().map(|q| q.radius.as_ref().map_or(0.0, |n| n.value)).collect();
    assert_eq!(r, vec![0.0, 10.0, 0.0, 0.0, 0.0, 0.0], "the arc's radius on the corner it leaves, counter-clockwise positive");
    assert_eq!((pts[1].x.value, pts[1].y.value), (90.0, 0.0));
    assert_eq!(p.holes.len(), 1);
    let h = &p.holes[0];
    assert_eq!((h.x.value, h.y.value, h.diameter.value), (50.0, 40.0, 20.0));
    assert_eq!(h.rest.iter().map(|n| (n.value, n.suffix.as_str())).collect::<Vec<_>>(), vec![(0.0, "l"), (0.0, ""), (20.0, ""), (0.0, "")]);
    assert_eq!(p.cutouts.len(), 1);
    let c: Vec<f64> = p.cutouts[0].points.iter().map(|q| q.radius.as_ref().map_or(0.0, |n| n.value)).collect();
    assert_eq!(c, vec![5.0, 5.0, 0.0], "two half circles, the second walked as it is stored");
    // The plate's thickness goes in the flange width, as detailing programs write it.
    assert_eq!(p.header.flange_width.as_ref().map(|n| n.value), Some(10.0));
}

#[test]
fn several_bodies_are_refused() {
    let mut m = data("measure");
    let body = m["bodies"][0].clone();
    m["bodies"].as_array_mut().expect("bodies").push(body);
    let err = part::build(&data("inspect"), &data("sketch"), &m).expect_err("refused");
    assert!(err.contains("2 bodies"), "{err}");
}

#[test]
fn a_design_without_importer_properties_still_gets_a_header() {
    let m = json!({"metadata": {"part_number": "X1", "material": "S235"}});
    let p = part::build(&m, &data("sketch"), &data("measure")).expect("a plate");
    assert_eq!((p.header.piece.as_str(), p.header.steel_grade.as_str(), p.header.code.as_str()), ("X1", "S235", "B"));
    assert_eq!(p.header.profile, "PL10*200");
}

#[test]
fn hostile_replies_do_not_panic() {
    for bad in [json!(null), json!({}), json!({"curves": 3, "profiles": "x", "plane": 1}), json!({"bodies": [{"bbox": {"min": [0, 0], "max": [1]}}]})]
    {
        let _ = part::build(&bad, &bad, &bad);
        let _ = part::first_sketch(&bad);
    }
}

/// A plate with a cut-out bigger than the steel around it: the sketch's regions are the plate (with
/// the cut-out as its hole) and the cut-out's inside, which has more area. The plate is the one with
/// the hole.
#[test]
fn the_plate_is_the_region_with_the_holes_not_the_biggest() {
    let line = |id: &str, a: [f64; 2], b: [f64; 2]| json!({"id": id, "type": "line", "start_at": a, "end_at": b});
    let s = json!({
        "plane": {"x_dir": [1.0, 0.0, 0.0], "y_dir": [0.0, 1.0, 0.0]},
        "curves": [
            line("l1", [0.0, 0.0], [100.0, 0.0]), line("l2", [100.0, 0.0], [100.0, 100.0]), line("l3", [100.0, 100.0], [0.0, 100.0]), line("l4", [0.0, 100.0], [0.0, 0.0]),
            line("l5", [10.0, 10.0], [90.0, 10.0]), line("l6", [90.0, 10.0], [90.0, 90.0]), line("l7", [90.0, 90.0], [10.0, 90.0]), line("l8", [10.0, 90.0], [10.0, 10.0]),
        ],
        "profiles": [
            {"area_mm2": 6400.0, "curves": ["l5", "l6", "l7", "l8"], "holes": []},
            {"area_mm2": 3600.0, "curves": ["l1", "l2", "l3", "l4"], "holes": [["l5", "l6", "l7", "l8"]]},
        ],
    });
    let p = part::build(&data("inspect"), &s, &data("measure")).expect("a plate");
    assert_eq!(p.outlines[0].points[1].x.value, 100.0, "the outline is the plate's edge");
    assert_eq!(p.cutouts.len(), 1);
}

/// While the plate has the size it was opened with, the header's own sizes are written back as the
/// file had them (here a file that put the width in the flange width); once edited, the solid's.
#[test]
fn an_unedited_plate_keeps_the_header_sizes_of_its_file() {
    let mut i = data("inspect");
    let kept = &mut i["metadata"]["dev.draftcraft.nc1"];
    kept["built"] = json!([400.0, 200.0, 10.0]);
    kept["flange_width"] = json!(200.0);
    kept["height"] = json!(10.0);
    let p = part::build(&i, &data("sketch"), &data("measure")).expect("a plate");
    let v = |n: &Option<nc1::Nc1Num>| n.as_ref().map(|n| n.value);
    assert_eq!((v(&p.header.height), v(&p.header.flange_width)), (Some(10.0), Some(200.0)));
    i["metadata"]["dev.draftcraft.nc1"]["built"] = json!([400.0, 250.0, 10.0]);
    let p = part::build(&i, &data("sketch"), &data("measure")).expect("a plate");
    assert_eq!((v(&p.header.height), v(&p.header.flange_width)), (Some(200.0), Some(10.0)));
}
