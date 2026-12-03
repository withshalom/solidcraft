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
    let err = part::build(&data("inspect"), &s, &data("measure")).err().expect("refused");
    assert!(err.contains("XY plane"), "{err}");
}

#[test]
fn an_arc_in_the_outline_is_refused_by_name() {
    let mut s = data("sketch");
    s["curves"][0]["type"] = json!("arc");
    let err = part::build(&data("inspect"), &s, &data("measure")).err().expect("refused");
    assert!(err.contains("arc") && err.contains("l1"), "{err}");
}

#[test]
fn several_bodies_are_refused() {
    let mut m = data("measure");
    let body = m["bodies"][0].clone();
    m["bodies"].as_array_mut().expect("bodies").push(body);
    let err = part::build(&data("inspect"), &data("sketch"), &m).err().expect("refused");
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
    for bad in [json!(null), json!({}), json!({"curves": 3, "profiles": "x", "plane": 1}), json!({"bodies": [{"bbox": {"min": [0, 0], "max": [1]}}]})] {
        let _ = part::build(&bad, &bad, &bad);
        let _ = part::first_sketch(&bad);
    }
}
