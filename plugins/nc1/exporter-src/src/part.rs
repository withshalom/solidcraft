// Copyright (c) 2026 DraftCraft Engineering Ventures {D.E.V.} and contributors.
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A steel plate design as an NC1 part. Everything here turns the replies of the read-only
//! commands (`document.inspect`, which also carries the design's properties, `sketch.inspect` and
//! `inspect.measure`) into a
//! part; it reads no design itself, so it runs and tests natively on saved replies.
//!
//! What is written: the outline (`AK`), the cut-outs (`IK`) and the round holes (`BO`) on the
//! front face, the thickness and the plate's length and width from the solid, and the header and
//! the kept blocks (markings) the importer stored under `dev.draftcraft.nc1`. Arcs are written as the
//! files write them: the radius on the corner the arc leaves, positive counter-clockwise, an arc of
//! more than half a turn in two; a hole shaped as a slot (two half circles and two lines) is written
//! as a slotted `BO` hole. A design that is not a plate is refused: several bodies, a sketch off the
//! XY plane, a spline or ellipse in a contour.

use serde_json::Value;

use crate::nc1::{Nc1Block, Nc1Contour, Nc1Face, Nc1Header, Nc1Hole, Nc1Num, Nc1Part, Nc1Point};

/// Points closer than this (mm) are one point.
const JOIN: f64 = 1e-6;
/// The most contour points one plate may hold.
const MAX_POINTS: usize = 100_000;
const KEY: &str = "dev.draftcraft.nc1";

/// The id of the first sketch in the design's history: the plate's outline.
pub fn first_sketch(inspect: &Value) -> Option<u64> {
    inspect.get("timeline")?.as_array()?.iter().find(|f| f.get("type").and_then(Value::as_str) == Some("Sketch"))?.get("id")?.as_u64()
}

fn num(value: f64) -> Nc1Num {
    Nc1Num { value, suffix: String::new() }
}

fn pair(v: &Value) -> Option<(f64, f64)> {
    let a = v.as_array()?;
    let (x, y) = (a.first()?.as_f64()?, a.get(1)?.as_f64()?);
    (x.is_finite() && y.is_finite()).then_some((x, y))
}

/// Builds the part, or says why this design is not a plate.
pub fn build(inspect: &Value, sketch: &Value, measure: &Value) -> Result<Nc1Part, String> {
    let (width, height, thickness) = extent(measure)?;
    let plane = sketch.get("plane");
    let unit = |name: &str, want: [f64; 3]| {
        plane
            .and_then(|p| p.get(name))
            .and_then(Value::as_array)
            .is_some_and(|a| a.len() == 3 && a.iter().zip(want).all(|(v, w)| v.as_f64().is_some_and(|v| (v - w).abs() < 1e-9)))
    };
    if !(unit("x_dir", [1.0, 0.0, 0.0]) && unit("y_dir", [0.0, 1.0, 0.0])) {
        return Err("the plate's sketch is not on the XY plane, so its contour cannot be written as an NC1 face".into());
    }
    let curves = sketch.get("curves").and_then(Value::as_array).ok_or("the sketch has no curves")?;
    let curve = |id: &str| curves.iter().find(|c| c.get("id").and_then(Value::as_str) == Some(id));
    // The plate's face is the region with the cut-outs and holes in it: the one with the most holes
    // (a cut-out's inside is a region of its own, and can be bigger than the steel left around it),
    // then the most area.
    let holes = |p: &Value| p.get("holes").and_then(Value::as_array).map_or(0, Vec::len);
    let profile = sketch
        .get("profiles")
        .and_then(Value::as_array)
        .and_then(|p| p.iter().max_by(|a, b| holes(a).cmp(&holes(b)).then(area(a).total_cmp(&area(b)))))
        .ok_or("the sketch closes no region to make a plate from")?;
    let ids =
        |v: &Value| -> Vec<String> { v.as_array().map(|a| a.iter().filter_map(|i| i.as_str().map(str::to_string)).collect()).unwrap_or_default() };
    let outline = edges(&ids(profile.get("curves").unwrap_or(&Value::Null)), &curve, "the outline")?;
    let mut part = Nc1Part::default();
    part.outlines.push(contour(&outline));
    for hole in profile.get("holes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default() {
        let hole = ids(hole);
        match hole.as_slice() {
            [one] if curve(one).and_then(|c| c.get("type")).and_then(Value::as_str) == Some("circle") => {
                let c = curve(one).ok_or("a hole's circle is missing")?;
                let (x, y) = c.get("center_at").and_then(pair).ok_or("a hole has no centre")?;
                let r = c.get("radius").and_then(Value::as_f64).filter(|r| r.is_finite() && *r > 0.0).ok_or("a hole has no radius")?;
                part.holes.push(Nc1Hole { face: Some(Nc1Face::Front), x: num(x), y: num(y), diameter: num(2.0 * r), rest: Vec::new() });
            }
            _ => {
                let loop_ = edges(&hole, &curve, "a cut-out")?;
                match slot(&loop_) {
                    Some(h) => part.holes.push(h),
                    None => part.cutouts.push(contour(&loop_)),
                }
            }
        }
    }
    if part.outlines.iter().chain(&part.cutouts).map(|c| c.points.len()).sum::<usize>() > MAX_POINTS {
        return Err("the plate has too many contour points".into());
    }
    part.header = header(inspect, width, height, thickness);
    if let Some(blocks) = inspect.get("metadata").and_then(|m| m.get(KEY)).and_then(|k| k.get("blocks")).and_then(Value::as_array) {
        for b in blocks {
            let (Some(code), Some(lines)) = (b.get("code").and_then(Value::as_str), b.get("lines").and_then(Value::as_array)) else { continue };
            part.other.push(Nc1Block { code: code.to_string(), lines: lines.iter().filter_map(|l| l.as_str().map(str::to_string)).collect() });
        }
    }
    Ok(part)
}

fn area(profile: &Value) -> f64 {
    profile.get("area_mm2").and_then(Value::as_f64).filter(|a| a.is_finite()).unwrap_or(0.0)
}

/// The plate's length, width and thickness from its one body's box.
fn extent(measure: &Value) -> Result<(f64, f64, f64), String> {
    let bodies = measure.get("bodies").and_then(Value::as_array).ok_or("the design has no body")?;
    let [body] = bodies.as_slice() else {
        return Err(format!("the design has {} bodies; a plate is one body", bodies.len()));
    };
    let corner = |k: &str| -> Result<[f64; 3], String> {
        let a = body.get("bbox").and_then(|b| b.get(k)).and_then(Value::as_array).ok_or("the body has no box")?;
        let at = |i: usize| a.get(i).and_then(Value::as_f64).filter(|v| v.is_finite()).ok_or("the body's box is not numbers");
        Ok([at(0)?, at(1)?, at(2)?])
    };
    let (lo, hi) = (corner("min")?, corner("max")?);
    let round = |v: f64| (v * 1e6).round() / 1e6;
    let (l, w, t) = (round(hi[0] - lo[0]), round(hi[1] - lo[1]), round(hi[2] - lo[2]));
    if l > 0.0 && w > 0.0 && t > 0.0 { Ok((l, w, t)) } else { Err("the body has no volume".into()) }
}

/// A corner of a closed loop and the edge leaving it: straight when `r` is 0, else an arc of radius
/// |r| to the next corner, counter-clockwise when `r` is positive, at most half a turn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub p: (f64, f64),
    pub r: f64,
}

/// One curve of a loop: its ends, and for an arc its centre and radius (counter-clockwise from the
/// first end to the second, as the sketch keeps it).
struct Piece {
    a: (f64, f64),
    b: (f64, f64),
    arc: Option<((f64, f64), f64)>,
}

/// A closed loop of lines and arcs as corners in loop order, or why it is not one.
fn edges<'a>(ids: &[String], curve: &dyn Fn(&str) -> Option<&'a Value>, what: &str) -> Result<Vec<Edge>, String> {
    let mut pieces = Vec::new();
    for id in ids {
        let c = curve(id).ok_or_else(|| format!("{what} uses a curve the sketch does not have"))?;
        let ends = c.get("start_at").and_then(pair).zip(c.get("end_at").and_then(pair));
        match c.get("type").and_then(Value::as_str) {
            Some("line") => {
                let (a, b) = ends.ok_or_else(|| format!("{what} has a line with no ends"))?;
                pieces.push(Piece { a, b, arc: None });
            }
            Some("arc") => {
                let (a, b) = ends.ok_or_else(|| format!("{what} has an arc with no ends"))?;
                let centre = c.get("center_at").and_then(pair).ok_or_else(|| format!("{what} has an arc with no centre"))?;
                let r = c
                    .get("radius")
                    .and_then(Value::as_f64)
                    .filter(|r| r.is_finite() && *r > 0.0)
                    .ok_or_else(|| format!("{what} has an arc with no radius"))?;
                pieces.push(Piece { a, b, arc: Some((centre, r)) });
            }
            other => return Err(format!("{what} has a {} (curve {id}); only lines and arcs are written", other.unwrap_or("curve"))),
        }
    }
    let near = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).hypot(p.1 - q.1) <= JOIN;
    if pieces.is_empty() {
        return Err(format!("{what} has no curves"));
    }
    // Walk the loop: each piece in turn, forwards or backwards, from where the last one ended.
    let first = pieces.remove(0);
    let start = first.a;
    let mut walked = vec![(first, true)];
    while !pieces.is_empty() {
        let end = walked.last().map(|(p, fwd)| if *fwd { p.b } else { p.a }).ok_or("empty loop")?;
        let next = pieces.iter().position(|l| near(l.a, end) || near(l.b, end)).ok_or_else(|| format!("{what} is not one closed loop"))?;
        let l = pieces.remove(next);
        let fwd = near(l.a, end);
        walked.push((l, fwd));
    }
    let end = walked.last().map(|(p, fwd)| if *fwd { p.b } else { p.a }).ok_or("empty loop")?;
    if !near(start, end) && !(walked.len() == 1 && walked.first().is_some_and(|(p, _)| p.arc.is_some())) {
        return Err(format!("{what} is not closed"));
    }
    let mut out = Vec::new();
    for (p, fwd) in walked {
        let (from, to) = if fwd { (p.a, p.b) } else { (p.b, p.a) };
        match p.arc {
            None => out.push(Edge { p: from, r: 0.0 }),
            Some((c, r)) => {
                // Counter-clockwise sweep from the arc's start to its end; walked backwards it is
                // clockwise, so the radius is written negative.
                let ang = |q: (f64, f64)| (q.1 - c.1).atan2(q.0 - c.0);
                let tau = std::f64::consts::TAU;
                let mut sweep = (ang(p.b) - ang(p.a)).rem_euclid(tau);
                if sweep < 1e-12 {
                    sweep = tau;
                }
                let signed = if fwd { r } else { -r };
                if sweep > std::f64::consts::PI + 1e-9 {
                    // More than half a turn: the file's arcs go the short way, so split it.
                    let mid_angle = ang(p.a) + sweep / 2.0;
                    let mid = (c.0 + r * mid_angle.cos(), c.1 + r * mid_angle.sin());
                    out.push(Edge { p: from, r: signed });
                    out.push(Edge { p: mid, r: signed });
                } else {
                    out.push(Edge { p: from, r: signed });
                }
                let _ = to;
            }
        }
    }
    Ok(out)
}

/// A hole loop shaped as a slot (a line, a half circle, a line, a half circle of the same radius) as
/// a slotted `BO` hole: the centre of one end, the width, then `0l` (through, slotted), the run along
/// x and y to the other end, and angle 0. The end written first is the one the run goes up from.
fn slot(loop_: &[Edge]) -> Option<Nc1Hole> {
    let [e0, e1, e2, e3] = loop_ else { return None };
    let corners = [e0, e1, e2, e3];
    let arcs: Vec<usize> = (0..4).filter(|&i| corners[i].r != 0.0).collect();
    let [i, j] = arcs.as_slice() else { return None };
    if (j - i) != 2 || (corners[*i].r - corners[*j].r).abs() > 1e-9 {
        return None;
    }
    let r = corners[*i].r.abs();
    let centre = |k: usize| {
        let (a, b) = (corners[k].p, corners[(k + 1) % 4].p);
        let chord = (b.0 - a.0).hypot(b.1 - a.1);
        ((chord - 2.0 * r).abs() < 1e-6).then_some(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0))
    };
    let (mut c1, mut c2) = (centre(*i)?, centre(*j)?);
    if (c2.0 - c1.0) < -1e-9 || ((c2.0 - c1.0).abs() <= 1e-9 && c2.1 < c1.1) {
        std::mem::swap(&mut c1, &mut c2);
    }
    // The run as it is, with angle 0: the reader turns the run by the angle.
    let (dx, dy) = (c2.0 - c1.0, c2.1 - c1.1);
    let angle = 0.0;
    Some(Nc1Hole {
        face: Some(Nc1Face::Front),
        x: num(c1.0),
        y: num(c1.1),
        diameter: num(2.0 * r),
        rest: vec![Nc1Num { value: 0.0, suffix: "l".into() }, num(dx), num(dy), num(angle)],
    })
}

/// A contour as the file writes it: its corners in order with each arc's signed radius, the first
/// repeated to close it.
fn contour(corners: &[Edge]) -> Nc1Contour {
    let point = |e: &Edge| Nc1Point { face: Some(Nc1Face::Front), x: num(e.p.0), y: num(e.p.1), radius: Some(num(e.r)), rest: Vec::new() };
    let mut points: Vec<Nc1Point> = corners.iter().map(point).collect();
    if let Some(first) = corners.first() {
        points.push(Nc1Point { radius: Some(num(0.0)), ..point(first) });
    }
    Nc1Contour { points }
}

/// The header: what the importer kept of the file's, else what the design's properties say; the
/// length, width and thickness always come from the solid as it is now.
fn header(inspect: &Value, length: f64, width: f64, thickness: f64) -> Nc1Header {
    let m = inspect.get("metadata");
    let kept = m.and_then(|m| m.get(KEY));
    let text = |kept_key: &str, plain_key: &str| -> String {
        kept.and_then(|k| k.get(kept_key))
            .and_then(Value::as_str)
            .or_else(|| m.and_then(|m| m.get(plain_key)).and_then(Value::as_str))
            .unwrap_or_default()
            .to_string()
    };
    let n = |key: &str| kept.and_then(|k| k.get(key)).and_then(Value::as_f64).filter(|v| v.is_finite()).map(num);
    // While the plate has the size it was opened with, the file's own sizes are written back as they
    // were (programs differ in which field holds the width and which the thickness); once it is
    // edited, the sizes are the solid's, as most programs write a plate.
    let built = kept.and_then(|k| k.get("built")).and_then(Value::as_array).filter(|a| a.len() == 3);
    let unchanged =
        built.is_some_and(|a| a.iter().zip([length, width, thickness]).all(|(v, now)| v.as_f64().is_some_and(|v| (v - now).abs() <= 1e-4)));
    let size = |key: &str, now: f64| if unchanged { n(key).or_else(|| Some(num(now))) } else { Some(num(now)) };
    let mut h = Nc1Header {
        order: text("order", "project"),
        drawing: text("drawing", ""),
        phase: text("phase", ""),
        piece: text("piece", "part_number"),
        steel_grade: text("grade", "material"),
        quantity: n("quantity").or_else(|| Some(num(1.0))),
        profile: text("profile", "description"),
        code: text("code", ""),
        length: size("length", length),
        height: size("height", width),
        // Detailing programs write a plate's thickness here, not its width.
        flange_width: size("flange_width", thickness),
        flange_thickness: size("flange_thickness", thickness),
        web_thickness: size("web_thickness", thickness),
        radius: n("radius").or_else(|| Some(num(0.0))),
        rest: kept
            .and_then(|k| k.get("rest"))
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect())
            .unwrap_or_default(),
    };
    if h.code.is_empty() {
        h.code = "B".into();
    }
    if h.profile.is_empty() {
        h.profile = format!("PL{}*{}", fmt(thickness), fmt(width));
    }
    h
}

fn fmt(v: f64) -> String {
    format!("{v}")
}
