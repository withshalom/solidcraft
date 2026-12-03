use super::*;
use crate::nc1::read_nc1;

fn part(text: &str) -> Nc1Part {
    read_nc1(text).expect("reads")
}

const HEAD: &str = "ST\n a\n b\n c\n d\n e\n 1\n f\n B\n 100.0\n100.0\n100.0\n5.0\n5.0\n0.0\n";

#[test]
fn a_hole_touching_the_edge_is_left_out_and_reported() {
    let p = part(&format!("{HEAD}BO\n v 0.0 50.0 10.0\n v 50.0 50.0 10.0\nAK\n v 0 0\n v 100 0\n v 100 100\n v 0 100\nEN\n"));
    let plate = Plate::new(&p, None).expect("plate");
    assert_eq!(plate.holes.len(), 1);
    assert!(plate.losses.iter().any(|l| l.code == "nc1.hole-outside"));
}

#[test]
fn flange_holes_are_dropped_from_a_plate() {
    let p = part(&format!("{HEAD}BO\n o 50.0 50.0 10.0\nAK\n v 0 0\n v 100 0\n v 100 100\n v 0 100\nEN\n"));
    let plate = Plate::new(&p, None).expect("plate");
    assert!(plate.holes.is_empty());
    assert!(plate.losses.iter().any(|l| l.code == "nc1.hole-flange"));
}

#[test]
fn rounded_corners_are_reported_as_drawn_straight() {
    let p = part(&format!("{HEAD}AK\n v 0 0 5.0\n v 100 0\n v 100 100\n v 0 100\nEN\n"));
    let plate = Plate::new(&p, None).expect("plate");
    assert!(plate.losses.iter().any(|l| l.code == "nc1.corner-radius" && l.severity == Severity::Degraded));
}

#[test]
fn the_volume_is_the_face_times_the_thickness() {
    let p = part(&format!("{HEAD}BO\n v 50.0 50.0 20.0\nAK\n v 0 0\n v 100 0\n v 100 100\n v 0 100\nEN\n"));
    let plate = Plate::new(&p, None).expect("plate");
    let expected = (10_000.0 - std::f64::consts::PI * 100.0) * 5.0;
    assert!((plate.volume() - expected).abs() < 1e-6);
}

#[test]
fn a_cutout_outside_the_plate_is_dropped() {
    let p = part(&format!("{HEAD}AK\n v 0 0\n v 100 0\n v 100 100\n v 0 100\nIK\n v 90 90\n v 120 90\n v 120 120\n v 90 120\nEN\n"));
    let plate = Plate::new(&p, None).expect("plate");
    assert!(plate.cutouts.is_empty());
    assert!(plate.losses.iter().any(|l| l.code == "nc1.cutout-skipped"));
}

#[test]
fn a_thickness_is_required_from_somewhere() {
    let p = part("ST\n a\n b\n c\n d\n e\n 1\n f\n B\n 100.0\n100.0\n100.0\n0.0\n0.0\n0.0\nAK\n v 0 0\n v 10 0\n v 10 10\nEN\n");
    assert!(Plate::new(&p, None).is_err());
    assert!(Plate::new(&p, Some(4.0)).is_ok());
}
