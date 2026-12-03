// Copyright (c) 2026 DraftCraft Engineering Ventures {D.E.V.} and contributors.
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;

const SAMPLE: &str = include_str!("../../nc1-importer/tests/plate.nc1");

fn design(text: &str, options: &Options) -> serde_json::Value {
    let done = convert(text.as_bytes(), "plate.nc1", options).expect("converts");
    serde_json::from_str(&done.design).expect("the design is JSON")
}

#[test]
fn a_plate_becomes_a_sketch_and_an_extrude() {
    let d = design(SAMPLE, &Options::default());
    assert_eq!(d["format"], "solidcraft/57");
    assert_eq!(d["name"], "B-7");
    assert_eq!(d["units"], "mm");
    let f = d["features"].as_array().expect("features");
    assert_eq!(f.len(), 2);
    assert_eq!(f[0]["type"], "sketch");
    assert_eq!(f[1]["type"], "extrude");
    assert_eq!(f[1]["extent"]["distance"], "10");
    assert_eq!(f[1]["operation"], "new_body");
    // 4 outline lines + 4 cut-out lines + 2 holes.
    assert_eq!(f[0]["sketch"]["curves"].as_array().map(Vec::len), Some(10));
    // The extrude takes the outline's region only; the cut-out and the holes lie inside it.
    assert_eq!(f[1]["profiles"]["loops"].as_array().map(|l| l[0].as_array().map(Vec::len)), Some(Some(4)));
}

#[test]
fn the_header_is_kept_as_properties() {
    let d = design(SAMPLE, &Options::default());
    let m = &d["metadata"];
    assert_eq!(m["part_number"], "B-7");
    assert_eq!(m["material"], "S355JR");
    assert_eq!(m["project"], "1001");
    assert_eq!(m["dev.draftcraft.nc1"]["drawing"], "D-12");
    assert_eq!(m["dev.draftcraft.nc1"]["blocks"][0]["code"], "SI");
}

#[test]
fn the_report_says_what_was_kept_and_what_was_not() {
    let done = convert(SAMPLE.as_bytes(), "plate.nc1", &Options::default()).expect("converts");
    let r: serde_json::Value = serde_json::from_str(&done.report).expect("report is JSON");
    assert_eq!(r["summary"], "A 400 x 200 x 10 mm plate B-7: 2 hole(s), 1 cut-out(s)");
    let items = r["items"].as_array().expect("items");
    assert!(items.iter().any(|i| i["code"] == "nc1.kept-block" && i["subject"] == "SI"));
    let volume = r["details"]["expected_volume_mm3"].as_f64().expect("volume");
    assert!((volume - 712397.3457783127).abs() < 1e-3, "{volume}");
}

#[test]
fn the_thickness_option_replaces_the_headers() {
    let d = design(SAMPLE, &Options::parse(r#"{"thickness": 12.5}"#).expect("options"));
    assert_eq!(d["features"][1]["extent"]["distance"], "12.5");
    assert!(Options::parse(r#"{"thickness": -1}"#).is_err());
    assert!(Options::parse(r#"{"thickness": 1e9}"#).is_err());
    assert!(Options::parse("").is_ok());
}

#[test]
fn a_rolled_profile_is_refused_with_its_name() {
    let beam = "ST\n a\n b\n c\n d\n e\n 1\n HEA200\n I\n 1000.0\n190.0\n200.0\n10.0\n6.5\n18.0\nEN\n";
    let err = convert(beam.as_bytes(), "beam.nc1", &Options::default()).err().expect("refused");
    assert!(err.contains("HEA200") && err.contains("only plates"), "{err}");
}

#[test]
fn hostile_files_do_not_panic() {
    for text in
        ["", "ST", "ST\nEN\n", "ST\n a\nAK\n v 1e999 1 2\nEN\n", "ST\n a\n b\n c\n d\n e\n 1\n f\n B\n 1e308\n1e308\n1e308\n1e308\n1e308\nEN\n"]
    {
        let _ = convert(text.as_bytes(), "x.nc1", &Options::default());
    }
    let _ = convert(&[0xff, 0xfe, 0x00, b'S', b'T'], "x.nc1", &Options::default());
}

#[test]
fn a_file_with_no_outline_uses_the_headers_rectangle_and_says_so() {
    let text = "ST\n a\n b\n c\n d\n e\n 1\n f\n B\n 300.0\n100.0\n100.0\n8.0\n8.0\n0.0\nEN\n";
    let done = convert(text.as_bytes(), "p.nc1", &Options::default()).expect("converts");
    let r: serde_json::Value = serde_json::from_str(&done.report).expect("report");
    assert!(r["items"].as_array().expect("items").iter().any(|i| i["code"] == "nc1.no-outline"));
}
