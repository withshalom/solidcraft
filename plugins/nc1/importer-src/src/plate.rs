//! A plate made from an NC1 part: what is drawn, and the SolidCraft design that draws it.
//!
//! The design is the ordinary history a person would make by hand: one sketch `Outline` on XY
//! holding the outline (`AK`), the cut-outs (`IK`) and the holes (`BO`), and one extrude `Plate`
//! of the outline's region by the plate's thickness. The cut-outs and the holes are not picked: they
//! lie inside the outline, so the region the extrude takes has them as holes. The thickness stays
//! editable in the history.
//!
//! Everything here turns values into values; nothing reads a file, so it runs and tests natively.

use serde_json::{Value, json};

use crate::nc1::{Nc1Face, Nc1Num, Nc1Part, Nc1Point};

/// The largest plate thickness taken from a file (mm).
pub const MAX_THICKNESS: f64 = 500.0;
/// The most sketch entities (points, lines, circles) a plate may need.
pub const MAX_ENTITIES: usize = 200_000;
/// A hole must keep this much plate between itself and the outline (mm).
const CLEAR: f64 = 1e-4;
/// Points closer than this (mm) are one point.
const JOIN: f64 = 1e-3;
const BODY: &str = "Plate";
const SKETCH: &str = "Outline";

/// How serious a thing the importer could not carry over is. The words are the host's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Severity {
    /// Carried over in another form.
    Info,
    /// Carried over, but not as exactly as the file said.
    Degraded,
    /// Not carried over.
    Dropped,
}

impl Severity {
    fn word(self) -> &'static str {
        match self {
            Severity::Info => "info",
            Severity::Degraded => "degraded",
            Severity::Dropped => "dropped",
        }
    }
}

/// One thing the file said that the design does not say the same way.
#[derive(Clone, Debug)]
pub struct Loss {
    pub severity: Severity,
    pub title: &'static str,
    pub subject: String,
    pub message: String,
    pub code: &'static str,
}

/// A point of the plate's drawing, in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct P {
    pub x: f64,
    pub y: f64,
}

impl P {
    fn dist(self, o: P) -> f64 {
        (self.x - o.x).hypot(self.y - o.y)
    }
}

/// What will be drawn and extruded, worked out before anything is written.
#[derive(Debug)]
pub struct Plate {
    pub outline: Vec<P>,
    pub cutouts: Vec<Vec<P>>,
    /// Centre and diameter of each round hole drawn.
    pub holes: Vec<(P, f64)>,
    pub thickness: f64,
    pub losses: Vec<Loss>,
}

/// The text of a refusal: the part cannot be a plate.
pub type Refusal = String;

fn positive(n: &Option<Nc1Num>) -> Option<f64> {
    n.as_ref().map(|n| n.value).filter(|v| v.is_finite() && *v > 0.0)
}

fn loss(severity: Severity, title: &'static str, subject: impl Into<String>, message: impl Into<String>, code: &'static str) -> Loss {
    Loss { severity, title, subject: subject.into(), message: message.into(), code }
}

impl Plate {
    /// Works out the plate. `thickness` is the user's own, which replaces the header's.
    pub fn new(part: &Nc1Part, thickness: Option<f64>) -> Result<Plate, Refusal> {
        let h = &part.header;
        let code = h.code.trim().to_ascii_uppercase();
        if !(code.is_empty() || matches!(code.as_str(), "B" | "BL" | "PL" | "FL")) {
            return Err(format!(
                "this part is a rolled profile (profile `{}`, code `{}`); only plates are built so far",
                h.profile.trim(),
                h.code.trim()
            ));
        }
        let thickness = thickness
            .filter(|t| t.is_finite() && *t > 0.0)
            .or_else(|| positive(&h.web_thickness))
            .or_else(|| positive(&h.flange_thickness))
            .filter(|t| *t <= MAX_THICKNESS)
            .ok_or("the file gives no usable plate thickness (more than 0 and at most 500 mm); set the thickness option")?;
        let mut losses = Vec::new();
        let mut outline = Vec::new();
        if let Some(c) = part.outlines.first() {
            outline = loop_of(&c.points);
            if part.outlines.len() > 1 {
                losses.push(loss(
                    Severity::Dropped,
                    "Outlines that were not used",
                    format!("{} outlines", part.outlines.len()),
                    "The plate is drawn from the first outline (AK block); the others were left out.",
                    "nc1.extra-outline",
                ));
            }
        }
        if outline.is_empty() {
            let (Some(l), Some(w)) = (positive(&h.length), positive(&h.flange_width).or_else(|| positive(&h.height))) else {
                return Err("the file has no outline, and no length and width to make a rectangle from".into());
            };
            losses.push(loss(
                Severity::Degraded,
                "Outline made from the header",
                "outline",
                "The file has no outline (AK block): the plate is the rectangle its length and width give.",
                "nc1.no-outline",
            ));
            outline = vec![P { x: 0.0, y: 0.0 }, P { x: l, y: 0.0 }, P { x: l, y: w }, P { x: 0.0, y: w }];
        }
        if outline.len() < 3 || area(&outline).abs() < 1e-9 {
            return Err("the plate's outline has no area".into());
        }
        let radii = part.outlines.iter().chain(&part.cutouts).flat_map(|c| &c.points).filter(|p| p.radius.as_ref().is_some_and(|r| r.value.abs() > 1e-9)).count();
        if radii > 0 {
            losses.push(loss(
                Severity::Degraded,
                "Rounded corners drawn straight",
                format!("{radii} corner(s)"),
                "Corners that carry a radius were drawn as straight lines between their points.",
                "nc1.corner-radius",
            ));
        }
        let mut cutouts = Vec::new();
        for (n, c) in part.cutouts.iter().enumerate() {
            let l = loop_of(&c.points);
            if l.len() >= 3 && area(&l).abs() > 1e-9 && l.iter().all(|q| inside(&outline, *q, CLEAR)) {
                cutouts.push(l);
            } else {
                losses.push(loss(
                    Severity::Dropped,
                    "Cut-outs that were left out",
                    format!("cut-out {}", n + 1),
                    "A cut-out (IK block) that is not wholly inside the plate, or has no area, was left out.",
                    "nc1.cutout-skipped",
                ));
            }
        }
        let mut holes = Vec::new();
        let (mut flange, mut outside, mut extra) = (0usize, 0usize, 0usize);
        for hole in &part.holes {
            if !matches!(hole.face, None | Some(Nc1Face::Front) | Some(Nc1Face::Behind)) {
                flange += 1;
                continue;
            }
            let (c, d) = (P { x: hole.x.value, y: hole.y.value }, hole.diameter.value);
            if !(d.is_finite() && d > 0.0) || !inside(&outline, c, d / 2.0 + CLEAR) {
                outside += 1;
                continue;
            }
            extra += usize::from(!hole.rest.is_empty());
            holes.push((c, d));
        }
        if flange > 0 {
            losses.push(loss(
                Severity::Dropped,
                "Holes on a flange face",
                format!("{flange} hole(s)"),
                "A plate has no flange faces, so holes marked u or o were left out.",
                "nc1.hole-flange",
            ));
        }
        if outside > 0 {
            losses.push(loss(
                Severity::Dropped,
                "Holes outside the plate",
                format!("{outside} hole(s)"),
                "Holes with no diameter, or not wholly inside the plate, were left out.",
                "nc1.hole-outside",
            ));
        }
        if extra > 0 {
            losses.push(loss(
                Severity::Degraded,
                "Holes cut as plain round holes",
                format!("{extra} hole(s)"),
                "Holes with extra fields (depth, slot size, angle) were cut as round through holes.",
                "nc1.hole-extra",
            ));
        }
        let entities = (outline.len() + cutouts.iter().map(Vec::len).sum::<usize>()).saturating_mul(2).saturating_add(holes.len().saturating_mul(2));
        if entities > MAX_ENTITIES {
            return Err(format!("the plate needs {entities} sketch entities; at most {MAX_ENTITIES} are built"));
        }
        for n in &part.notes {
            losses.push(loss(Severity::Info, "Lines of the file that were skipped", n.clone(), n.clone(), "nc1.note"));
        }
        for b in &part.other {
            let what = match b.code.as_str() {
                "SI" => "Markings (SI) are kept in the design's properties, not drawn on the plate.",
                "PU" | "KO" | "KA" => "Marking and scribing blocks are kept in the design's properties, not drawn on the plate.",
                _ => "This block is kept in the design's properties, as the file wrote it.",
            };
            losses.push(loss(Severity::Info, "Parts of the file kept as text", b.code.clone(), what, "nc1.kept-block"));
        }
        Ok(Plate { outline, cutouts, holes, thickness, losses })
    }

    /// The area of the plate's face in mm²: the outline less the cut-outs and the holes.
    pub fn area(&self) -> f64 {
        let cut: f64 = self.cutouts.iter().map(|c| area(c).abs()).sum();
        let holes: f64 = self.holes.iter().map(|(_, d)| std::f64::consts::PI * d * d / 4.0).sum();
        area(&self.outline).abs() - cut - holes
    }

    /// The volume the design should measure, in mm³ (holes inside cut-outs are not told apart).
    pub fn volume(&self) -> f64 {
        self.area() * self.thickness
    }

    /// The SolidCraft design file as JSON.
    pub fn design(&self, part: &Nc1Part, name: &str) -> Value {
        let mut points = vec![json!({"fixed": true, "id": "origin", "pos": [0.0, 0.0]})];
        let mut curves = Vec::new();
        let (mut lines, mut circles) = (0u64, 0u64);
        let mut outline_ids = Vec::new();
        let loops = std::iter::once((&self.outline, true)).chain(self.cutouts.iter().map(|c| (c, false)));
        for (poly, is_outline) in loops {
            let first = points.len();
            for q in poly {
                let id = format!("p{}", points.len());
                points.push(json!({"fixed": false, "id": id, "pos": [q.x, q.y]}));
            }
            for i in 0..poly.len() {
                lines += 1;
                let id = format!("l{lines}");
                let (a, b) = (first + i, first + (i + 1) % poly.len());
                curves.push(json!({"a": a, "b": b, "construction": false, "id": id, "type": "line"}));
                if is_outline {
                    outline_ids.push(id);
                }
            }
        }
        for (c, d) in &self.holes {
            circles += 1;
            let center = points.len();
            points.push(json!({"fixed": false, "id": format!("c{circles}.center"), "pos": [c.x, c.y]}));
            curves.push(json!({"c": center, "construction": false, "id": format!("c{circles}"), "r": d / 2.0, "type": "circle"}));
        }
        let counters = json!({"c": circles, "k": 0, "l": lines, "p": points.len() - 1 - self.holes.len()});
        let properties = properties(part);
        let mut design = json!({
            "format": "solidcraft/57", "name": name, "units": "mm", "params": [],
            "features": [
                {"id": 1, "name": SKETCH, "suppressed": false, "type": "sketch", "plane": {"name": "XY", "type": "origin"},
                    "sketch": {"points": points, "curves": curves, "constraints": [], "counters": counters}},
                {"id": 2, "name": BODY, "suppressed": false, "type": "extrude", "body_names": [BODY], "sketch": 1,
                    "extent": {"convention": "total_distance", "direction": "positive", "distance": format!("{}", self.thickness)},
                    "operation": "new_body", "profiles": {"type": "curves", "loops": [outline_ids]}}
            ],
            "next_id": 3, "reserved_body_names": [BODY], "next_component_color_index": 0
        });
        if let (Some(o), false) = (design.as_object_mut(), properties.is_empty()) {
            o.insert("metadata".into(), Value::Object(properties));
        }
        design
    }
}

/// The part's identity as design properties: the well-known keys SolidCraft reads (project, part
/// number, material, description) and, under our own key, everything the header said.
fn properties(part: &Nc1Part) -> serde_json::Map<String, Value> {
    let h = &part.header;
    let mut m = serde_json::Map::new();
    for (key, value) in [("project", &h.order), ("part_number", &h.piece), ("material", &h.steel_grade), ("description", &h.profile)] {
        if !value.trim().is_empty() {
            m.insert(key.into(), Value::String(value.trim().to_string()));
        }
    }
    let num = |n: &Option<Nc1Num>| n.as_ref().map_or(Value::Null, |n| json!(n.value));
    let blocks: Vec<Value> = part.other.iter().map(|b| json!({"code": b.code, "lines": b.lines})).collect();
    m.insert(
        "dev.draftcraft.nc1".into(),
        json!({
            "order": h.order, "drawing": h.drawing, "phase": h.phase, "piece": h.piece, "grade": h.steel_grade,
            "quantity": num(&h.quantity), "profile": h.profile, "code": h.code, "length": num(&h.length),
            "height": num(&h.height), "flange_width": num(&h.flange_width), "flange_thickness": num(&h.flange_thickness),
            "web_thickness": num(&h.web_thickness), "radius": num(&h.radius), "rest": h.rest, "blocks": blocks,
        }),
    );
    m
}

/// The loss report the host shows: its summary and one item per thing that was not kept as written.
pub fn report(plate: &Plate, part: &Nc1Part) -> Value {
    let h = &part.header;
    let what = if h.piece.trim().is_empty() { "plate".to_string() } else { format!("plate {}", h.piece.trim()) };
    let summary = format!(
        "A {} x {} x {} mm {what}: {} hole(s), {} cut-out(s)",
        fmt(plate_extent(&plate.outline).0),
        fmt(plate_extent(&plate.outline).1),
        fmt(plate.thickness),
        plate.holes.len(),
        plate.cutouts.len()
    );
    let items: Vec<Value> = plate
        .losses
        .iter()
        .map(|l| json!({"severity": l.severity.word(), "title": l.title, "subject": l.subject, "message": l.message, "code": l.code}))
        .collect();
    json!({"summary": summary, "items": items, "details": {
        "thickness_mm": plate.thickness, "area_mm2": plate.area(), "expected_volume_mm3": plate.volume(),
        "holes": plate.holes.len(), "cutouts": plate.cutouts.len(), "outline_points": plate.outline.len(),
    }})
}

fn fmt(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    format!("{r}")
}

/// The width and height of the outline's bounding box.
fn plate_extent(outline: &[P]) -> (f64, f64) {
    let (mut lo, mut hi) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    for p in outline {
        lo = (lo.0.min(p.x), lo.1.min(p.y));
        hi = (hi.0.max(p.x), hi.1.max(p.y));
    }
    if lo.0 > hi.0 { (0.0, 0.0) } else { (hi.0 - lo.0, hi.1 - lo.1) }
}

/// A contour's corners as a closed loop: the repeated closing point and repeated points dropped.
fn loop_of(points: &[Nc1Point]) -> Vec<P> {
    let mut out: Vec<P> = Vec::new();
    for p in points {
        let q = P { x: p.x.value, y: p.y.value };
        if out.last().is_none_or(|l| l.dist(q) > JOIN) {
            out.push(q);
        }
    }
    while out.len() > 1 && out.first().zip(out.last()).is_some_and(|(a, b)| a.dist(*b) <= JOIN) {
        out.pop();
    }
    out
}

/// A polygon's signed area (counter-clockwise is positive).
pub fn area(poly: &[P]) -> f64 {
    let n = poly.len();
    (0..n).filter_map(|i| Some((poly.get(i)?, poly.get((i + 1) % n)?))).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f64>() / 2.0
}

/// Is the point inside the polygon, at least `clear` from its edges?
fn inside(poly: &[P], q: P, clear: f64) -> bool {
    let n = poly.len();
    let mut crossings = false;
    for i in 0..n {
        let (Some(a), Some(b)) = (poly.get(i), poly.get((i + 1) % n)) else { return false };
        if segment_distance(q, *a, *b) < clear {
            return false;
        }
        if (a.y > q.y) != (b.y > q.y) && q.x < (b.x - a.x) * (q.y - a.y) / (b.y - a.y) + a.x {
            crossings = !crossings;
        }
    }
    crossings
}

fn segment_distance(p: P, a: P, b: P) -> f64 {
    let (abx, aby) = (b.x - a.x, b.y - a.y);
    let len2 = abx * abx + aby * aby;
    let t = if len2 <= 0.0 { 0.0 } else { (((p.x - a.x) * abx + (p.y - a.y) * aby) / len2).clamp(0.0, 1.0) };
    p.dist(P { x: a.x + abx * t, y: a.y + aby * t })
}

#[cfg(test)]
mod tests;
