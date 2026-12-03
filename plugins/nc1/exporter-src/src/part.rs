//! A steel plate design as an NC1 part. Everything here turns the replies of the read-only
//! commands (`document.inspect`, which also carries the design's properties, `sketch.inspect` and
//! `inspect.measure`) into a
//! part; it reads no design itself, so it runs and tests natively on saved replies.
//!
//! What is written: the outline (`AK`), the cut-outs (`IK`) and the round holes (`BO`) on the
//! front face, the thickness and the plate's length and width from the solid, and the header and
//! the kept blocks (markings) the importer stored under `dev.draftcraft.nc1`. A design that is not
//! a plate is refused: several bodies, a sketch off the XY plane, an arc or spline in a contour.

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
    // The region with the most area is the plate's face; its holes are the cut-outs and the holes.
    let profile = sketch
        .get("profiles")
        .and_then(Value::as_array)
        .and_then(|p| p.iter().max_by(|a, b| area(a).total_cmp(&area(b))))
        .ok_or("the sketch closes no region to make a plate from")?;
    let ids = |v: &Value| -> Vec<String> { v.as_array().map(|a| a.iter().filter_map(|i| i.as_str().map(str::to_string)).collect()).unwrap_or_default() };
    let outline = polygon(&ids(profile.get("curves").unwrap_or(&Value::Null)), &curve, "the outline")?;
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
            _ => part.cutouts.push(contour(&polygon(&hole, &curve, "a cut-out")?)),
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

/// A closed loop of straight lines as corners in loop order, or why it is not one.
fn polygon<'a>(ids: &[String], curve: &dyn Fn(&str) -> Option<&'a Value>, what: &str) -> Result<Vec<(f64, f64)>, String> {
    let mut lines = Vec::new();
    for id in ids {
        let c = curve(id).ok_or_else(|| format!("{what} uses a curve the sketch does not have"))?;
        if c.get("type").and_then(Value::as_str) != Some("line") {
            return Err(format!("{what} has a {} (curve {id}); only straight lines are written so far", c.get("type").and_then(Value::as_str).unwrap_or("curve")));
        }
        let (a, b) = (c.get("start_at").and_then(pair), c.get("end_at").and_then(pair));
        lines.push(a.zip(b).ok_or_else(|| format!("{what} has a line with no ends"))?);
    }
    let near = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).hypot(p.1 - q.1) <= JOIN;
    let Some(first) = lines.first().copied() else { return Err(format!("{what} has no lines")) };
    let mut out = vec![first.0, first.1];
    let mut left: Vec<(f64, f64, f64, f64)> = lines.iter().skip(1).map(|l| (l.0.0, l.0.1, l.1.0, l.1.1)).collect();
    while !left.is_empty() {
        let end = *out.last().ok_or("empty loop")?;
        let next = left.iter().position(|l| near((l.0, l.1), end) || near((l.2, l.3), end)).ok_or_else(|| format!("{what} is not one closed loop"))?;
        let l = left.remove(next);
        out.push(if near((l.0, l.1), end) { (l.2, l.3) } else { (l.0, l.1) });
    }
    if !near(*out.first().ok_or("empty loop")?, *out.last().ok_or("empty loop")?) {
        return Err(format!("{what} is not closed"));
    }
    out.pop();
    Ok(out)
}

/// A contour as the file writes it: its corners in order, the first repeated to close it.
fn contour(corners: &[(f64, f64)]) -> Nc1Contour {
    let point = |(x, y): (f64, f64)| Nc1Point { face: Some(Nc1Face::Front), x: num(x), y: num(y), radius: None, rest: Vec::new() };
    let mut points: Vec<Nc1Point> = corners.iter().copied().map(point).collect();
    if let Some(first) = corners.first() {
        points.push(point(*first));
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
    let mut h = Nc1Header {
        order: text("order", "project"),
        drawing: text("drawing", ""),
        phase: text("phase", ""),
        piece: text("piece", "part_number"),
        steel_grade: text("grade", "material"),
        quantity: n("quantity").or_else(|| Some(num(1.0))),
        profile: text("profile", "description"),
        code: text("code", ""),
        length: Some(num(length)),
        height: Some(num(width)),
        flange_width: Some(num(width)),
        flange_thickness: Some(num(thickness)),
        web_thickness: Some(num(thickness)),
        radius: n("radius").or_else(|| Some(num(0.0))),
        rest: kept.and_then(|k| k.get("rest")).and_then(Value::as_array).map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect()).unwrap_or_default(),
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
