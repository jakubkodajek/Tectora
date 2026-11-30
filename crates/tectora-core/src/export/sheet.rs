//! The plan sheet: the roof seen from above with its line lengths, face
//! areas and pitches, a legend and the line totals at the foot.

use super::*;

/// A4 landscape in PostScript points.
pub(super) const PAGE_W: f64 = 841.89;
pub(super) const PAGE_H: f64 = 595.28;
pub(super) const MARGIN: f64 = 28.0;

/// Line colours of the light theme (`app/src/app.css`, `--line-*`).
pub(super) fn kind_color(kind: LineKind) -> &'static str {
    match kind {
        LineKind::Eave => "#2f6fd6",
        LineKind::Verge => "#c47f17",
        LineKind::Ridge => "#d6402f",
        LineKind::Hip => "#2c9a5b",
        LineKind::Valley => "#8a46c9",
        LineKind::Pult => "#c2417a",
        LineKind::Knick => "#1f9aa8",
        LineKind::Gorge => "#6b4fd8",
        _ => "#8b5a3c",
    }
}

/// A line of the plan sheet: from, to, colour, dashed, length.
pub(super) type DrawnLine = ([f64; 3], [f64; 3], &'static str, bool, f64);

/// The line kind of a DACAD line code, for its colour.
pub(super) fn code_kind(code: &str) -> Option<LineKind> {
    match code {
        "T" => Some(LineKind::Eave),
        "F" => Some(LineKind::Ridge),
        "G" => Some(LineKind::Hip),
        "K" => Some(LineKind::Valley),
        "OL" | "OR" | "OS" | "O" => Some(LineKind::Verge),
        "P" => Some(LineKind::Pult),
        "c" => Some(LineKind::Knick),
        "S" => Some(LineKind::Gorge),
        // Wall abutments: drawn in the abutment colour, so their codes in
        // the foot carry it too.
        "W" => Some(LineKind::Abutment),
        "WV" => Some(LineKind::AbutmentFront),
        "WH" => Some(LineKind::AbutmentBack),
        "WS" => Some(LineKind::AbutmentSide),
        _ => None,
    }
}

pub(super) const INK: &str = "#1d1d1f";
pub(super) const MUTED: &str = "#5c5b5a";
pub(super) const BRAND: &str = "#a8362c";

/// One element of the drawing, in page points with y down.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Line {
        a: [f64; 2],
        b: [f64; 2],
        color: &'static str,
        width: f64,
        dashed: bool,
    },
    Text {
        at: [f64; 2],
        /// Degrees, counter-clockwise on the page.
        angle: f64,
        size: f64,
        color: &'static str,
        bold: bool,
        /// Horizontal anchor: 0 start, 0.5 middle, 1 end.
        anchor: f64,
        text: String,
    },
}

/// What the plan sheet says besides the drawing.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SheetInfo {
    pub stamp: String,
    pub decimals: usize,
}

/// The plan sheet: the roof seen from above with every line's length and
/// every face's area and pitch, the job in the head and the totals at the
/// foot. Page coordinates (A4 landscape, points).
pub fn plan_sheet(project: &Project, info: &SheetInfo) -> Vec<Shape> {
    plan_sheet_named(project, info, &BTreeMap::new())
}

/// [`plan_sheet`] with a legend of the line codes at the foot: `names` maps
/// a code (T, F, OL, WV, …) to its name in the user's language, given by
/// the caller (the app's translations; review UX-013). Codes without a
/// name are left out of the legend; no names, no legend.
pub fn plan_sheet_named(
    project: &Project,
    info: &SheetInfo,
    names: &BTreeMap<String, String>,
) -> Vec<Shape> {
    plan_sheet_named_of(
        project,
        &crate::calc::generate_project(project),
        info,
        names,
    )
}

/// [`plan_sheet_named`] of roofs already calculated.
pub fn plan_sheet_named_of(
    project: &Project,
    geos: &[RoofGeometry],
    info: &SheetInfo,
    names: &BTreeMap<String, String>,
) -> Vec<Shape> {
    let d = info.decimals.min(6);
    let mut shapes = Vec::new();

    // Head: job name, customer and address, date on the right.
    let mut head = project.name.trim().to_string();
    if !project.job.number.trim().is_empty() {
        head = format!("{} · {head}", project.job.number.trim());
    }
    shapes.push(Shape::Text {
        at: [MARGIN, MARGIN + 12.0],
        angle: 0.0,
        size: 14.0,
        color: INK,
        bold: true,
        anchor: 0.0,
        text: head,
    });
    let sub: Vec<&str> = [project.job.customer.trim(), project.job.address.trim()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
    if !sub.is_empty() {
        shapes.push(Shape::Text {
            at: [MARGIN, MARGIN + 27.0],
            angle: 0.0,
            size: 9.0,
            color: MUTED,
            bold: false,
            anchor: 0.0,
            text: sub.join(", "),
        });
    }
    shapes.push(Shape::Text {
        at: [PAGE_W - MARGIN, MARGIN + 12.0],
        angle: 0.0,
        size: 9.0,
        color: MUTED,
        bold: false,
        anchor: 1.0,
        text: info.stamp.clone(),
    });
    shapes.push(Shape::Line {
        a: [MARGIN, MARGIN + 34.0],
        b: [PAGE_W - MARGIN, MARGIN + 34.0],
        color: MUTED,
        width: 0.5,
        dashed: false,
    });

    // Fit the plan into the box between head and foot.
    let mut pts: Vec<[f64; 2]> = Vec::new();
    for g in geos {
        pts.extend(
            g.faces
                .iter()
                .flat_map(|f| f.polygon.iter().map(|p| [p[0], p[1]])),
        );
        pts.extend(
            g.lines
                .iter()
                .flat_map(|l| [[l.a[0], l.a[1]], [l.b[0], l.b[1]]]),
        );
    }
    for part in &project.parts {
        pts.extend(part.edges.iter().map(|e| [e.start.x, e.start.y]));
    }
    for c in project.chimneys.iter().chain(&project.roof_openings) {
        pts.extend(c.corners.iter().map(|p| [p.x, p.y]));
    }
    for w in &project.windows {
        let o = crate::openings::window_outline(geos, w);
        pts.extend(o.iter().map(|p| [p.x, p.y]));
    }
    for f in &project.manual_faces {
        pts.extend(f.points.iter().map(|p| [p.x, p.y]));
    }
    for l in &project.manual_lines {
        pts.extend([[l.a[0], l.a[1]], [l.b[0], l.b[1]]]);
    }
    // The foot grows by a row for every FOOT_PER_ROW line codes, so no
    // total is ever left out of the sheet (UX-002).
    let codes: Vec<(String, f64)> = crate::quantities::dacad_line_totals(project)
        .into_iter()
        .filter(|(_, v)| v.abs() > 1e-9)
        .collect();
    let foot_extra = foot_rows(codes.len()).saturating_sub(1) as f64 * FOOT_ROW_H;
    let legend = legend_rows(&codes, names);
    // The legend's rows start under the totals; the foot grows with them.
    let legend_y = 18.0 + foot_rows(codes.len()) as f64 * FOOT_ROW_H;
    let legend_end = legend_y + legend.len().saturating_sub(1) as f64 * LEGEND_ROW_H + 8.0;
    let foot_h = (46.0 + foot_extra).max(if legend.is_empty() { 0.0 } else { legend_end });
    let (bx0, by0, bx1, by1) = (
        MARGIN + 20.0,
        MARGIN + 60.0,
        PAGE_W - MARGIN - 20.0,
        PAGE_H - MARGIN - foot_h - 20.0,
    );
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in pts.iter().filter(|p| p[0].is_finite() && p[1].is_finite()) {
        x0 = x0.min(p[0]);
        y0 = y0.min(p[1]);
        x1 = x1.max(p[0]);
        y1 = y1.max(p[1]);
    }
    if x0 > x1 {
        (x0, y0, x1, y1) = (0.0, 0.0, 1.0, 1.0);
    }
    let scale = ((bx1 - bx0) / (x1 - x0).max(1e-6)).min((by1 - by0) / (y1 - y0).max(1e-6));
    let ox = bx0 + ((bx1 - bx0) - (x1 - x0) * scale) / 2.0;
    let oy = by0 + ((by1 - by0) - (y1 - y0) * scale) / 2.0;
    let map = |x: f64, y: f64| [ox + (x - x0) * scale, oy + (y1 - y) * scale];

    // Walls: thin dashed grey.
    for part in &project.parts {
        let n = part.edges.len();
        for i in 0..n {
            let (a, b) = (part.edges[i].start, part.edges[(i + 1) % n].start);
            shapes.push(Shape::Line {
                a: map(a.x, a.y),
                b: map(b.x, b.y),
                color: MUTED,
                width: 0.5,
                dashed: true,
            });
        }
    }
    let outline = |shapes: &mut Vec<Shape>, pts: &[[f64; 2]], color, width, dashed| {
        for i in 0..pts.len() {
            shapes.push(Shape::Line {
                a: pts[i],
                b: pts[(i + 1) % pts.len()],
                color,
                width,
                dashed,
            });
        }
    };

    // What every face loses, as DACAD's plan shows it: the face with its
    // area before the cut-outs drawn on the sheet, and each window, chimney
    // and roof opening with the area it takes off ("-0,92m²", DACAD runs
    // P3a and P3c). Deductions without an outline of their own (the roof
    // under a dormer, a joined roof) stay in the face's area, so the face
    // labels less the cut-out labels add up to the total at the foot.
    let n_cutouts = cutouts(project).len();
    let mut cutout_area = vec![0.0; n_cutouts];
    let mut face_shown: Vec<Vec<f64>> = Vec::with_capacity(geos.len());
    for g in geos {
        let mut shown = Vec::with_capacity(g.faces.len());
        for (fi, f) in g.faces.iter().enumerate() {
            let in_windows: f64 = g
                .window_cuts
                .iter()
                .filter(|w| w.face == fi)
                .map(|w| w.width * w.height)
                .sum();
            let mut a = f.area + in_windows;
            for c in cut_rows(project, f, f.deducted - in_windows) {
                if let Some(slot) = c.item.and_then(|i| cutout_area.get_mut(i)) {
                    *slot += c.area;
                    a += c.area;
                }
            }
            shown.push(a);
        }
        face_shown.push(shown);
    }

    // Every label is placed after all lines are drawn, so that no label
    // lands on a line, an outline or another label (see `Obstacles`).
    // Cut-out labels: (outline on the page, colour, text).
    let mut cut_labels: Vec<(Vec<[f64; 2]>, &'static str, String)> = Vec::new();
    // Cut-out outlines on the page: no face label goes inside one.
    let mut cut_boxes: Vec<[f64; 4]> = Vec::new();

    // Chimneys, roof openings and tower shafts.
    for (i, corners) in cutouts(project).iter().enumerate() {
        if corners.len() < 3 {
            continue;
        }
        let pts: Vec<[f64; 2]> = corners.iter().map(|p| map(p.x, p.y)).collect();
        outline(&mut shapes, &pts, MUTED, 0.8, false);
        cut_boxes.push(bbox(&pts));
        if let Some(a) = cutout_area.get(i).filter(|a| **a > 1e-9) {
            cut_labels.push((pts, INK, format!("-{}m²", num(*a, d))));
        }
    }

    // Roof windows: the outline the editor draws, and the area they take
    // off their face. A window on no face takes nothing off.
    for w in &project.windows {
        let o = crate::openings::window_outline(geos, w);
        let pts: Vec<[f64; 2]> = o.iter().map(|p| map(p.x, p.y)).collect();
        outline(&mut shapes, &pts, BRAND, 0.8, false);
        cut_boxes.push(bbox(&pts));
        if crate::openings::window_face(geos, w).is_some() {
            cut_labels.push((pts, BRAND, format!("-{}m²", num(w.width * w.height, d))));
        }
    }

    // Dormer footprints, dashed: the dormer's own faces and lines are
    // drawn with the roof.
    for fp in geos.iter().flat_map(|g| &g.footprints) {
        let pts: Vec<[f64; 2]> = fp.iter().map(|p| map(p.x, p.y)).collect();
        outline(&mut shapes, &pts, MUTED, 0.6, true);
    }

    // Face labels: (face on the page, area, pitch). Hand-drawn faces first.
    let mut face_labels: Vec<(Vec<[f64; 2]>, String, String)> = Vec::new();
    for f in project.manual_faces.iter().filter(|f| f.pitch_counts()) {
        let pts: Vec<[f64; 2]> = f.points.iter().map(|p| map(p.x, p.y)).collect();
        outline(&mut shapes, &pts, INK, 0.8, false);
        face_labels.push((
            pts,
            format!("{}m²", num(f.area(), d)),
            format!("{}°", num(f.pitch_deg, 2)),
        ));
    }
    // Towers: the outline of every tier from above, and a label for each
    // roof tier (its ring between its bottom and top outline) and for the
    // flat top, with its own area and pitch: a turret's tiers differ by
    // 20° and more (audit r2 UX-006). The labels add up to the tower's
    // roof area; a rectangle's tier of two pitches names both.
    for r in crate::tower::results(project).into_iter().flatten() {
        let page =
            |ring: &[[f64; 3]]| -> Vec<[f64; 2]> { ring.iter().map(|p| map(p[0], p[1])).collect() };
        for t in &r.tiers {
            for ring in [t.rings.first(), t.rings.last()].into_iter().flatten() {
                let pts = page(ring);
                if pts.len() >= 3 {
                    outline(&mut shapes, &pts, INK, 0.6, false);
                }
            }
        }
        for l in r.lines.iter().filter(|l| l.code == "G") {
            let pts: Vec<[f64; 2]> = l.points.iter().map(|p| map(p[0], p[1])).collect();
            for w in pts.windows(2) {
                shapes.push(Shape::Line {
                    a: w[0],
                    b: w[1],
                    color: INK,
                    width: 0.6,
                    dashed: false,
                });
            }
        }
        let slope = |p: f64| p.min(180.0 - p);
        for t in r
            .tiers
            .iter()
            .filter(|t| t.kind == crate::tower::TierKind::Roof)
        {
            let (Some(bottom), Some(top)) = (t.rings.first(), t.rings.last()) else {
                continue;
            };
            let (outer, inner) = (page(bottom), page(top));
            if outer.len() < 3 {
                continue;
            }
            // The ring from above: the outer outline and the inner one
            // backwards, which the even-odd test of `free_spot` takes as
            // the band between them.
            let band: Vec<[f64; 2]> = outer.iter().chain(inner.iter().rev()).copied().collect();
            let pitch = match t.depth_sides {
                Some(d) => format!(
                    "{}° / {}°",
                    num(slope(t.pitch_deg), 2),
                    num(slope(d.pitch_deg), 2)
                ),
                None => format!("{}°", num(slope(t.pitch_deg), 2)),
            };
            face_labels.push((band, format!("{}m²", num(t.area, d)), pitch));
        }
        if let Some(cap) = &r.cap {
            let pts = page(&cap.ring);
            if pts.len() >= 3 {
                face_labels.push((pts, format!("{}m²", num(cap.area, d)), "0°".to_string()));
            }
        }
    }
    for (g, shown) in geos.iter().zip(&face_shown) {
        for (f, a) in g.faces.iter().zip(shown) {
            face_labels.push((
                f.polygon.iter().map(|p| map(p[0], p[1])).collect(),
                format!("{}m²", num(*a, d)),
                format!("{}°", num(f.pitch_deg, 2)),
            ));
        }
    }

    // Roof lines, then the hand-drawn lines (dashed where they do not
    // count, e.g. dimension lines).
    let label = (7.5_f64).min((scale * 0.45).max(5.0));
    // (from, to, colour, dashed, length)
    let mut drawn: Vec<DrawnLine> = Vec::new();
    for g in geos {
        for l in &g.lines {
            drawn.push((l.a, l.b, kind_color(l.kind), false, l.length()));
        }
    }
    for l in &project.manual_lines {
        let color = code_kind(&l.code).map_or(MUTED, kind_color);
        drawn.push((l.a, l.b, color, !l.counted(), l.length()));
    }
    // Line labels: (from, to, colour, text) on the page.
    let mut line_labels: Vec<([f64; 2], [f64; 2], &'static str, String)> = Vec::new();
    for (la, lb, color, dashed, length) in drawn {
        let (a, b) = (map(la[0], la[1]), map(lb[0], lb[1]));
        shapes.push(Shape::Line {
            a,
            b,
            color,
            width: if dashed { 0.8 } else { 1.4 },
            dashed,
        });
        if (b[0] - a[0]).hypot(b[1] - a[1]) >= 18.0 {
            line_labels.push((a, b, color, format!("{}m", num(length, d))));
        }
    }

    let mut obstacles = Obstacles::of(&shapes);

    // Cut-out areas: in the cut-out, or as near to it as is free.
    for (poly, color, text) in cut_labels {
        let Some(c) = centroid(&poly) else { continue };
        let at_label = |at: [f64; 2]| Shape::Text {
            at: [at[0], at[1] + 2.5],
            angle: 0.0,
            size: 7.0,
            color,
            bold: false,
            anchor: 0.5,
            text: text.clone(),
        };
        let b = bbox(&poly);
        let near = [
            [b[0] - 30.0, b[1] - 30.0],
            [b[2] + 30.0, b[1] - 30.0],
            [b[2] + 30.0, b[3] + 30.0],
            [b[0] - 30.0, b[3] + 30.0],
        ];
        let at = free_spot(&near, c, |at| obstacles.free(&[at_label(at)])).unwrap_or(c);
        obstacles.put(&mut shapes, at_label(at));
    }

    // From here on the inside of a window, chimney or roof opening is
    // never free: a short side of a chimney gets its length outside the
    // chimney, not across its outline.
    for b in &cut_boxes {
        obstacles.add_quad(box_quad(*b));
    }

    // Line lengths: upright along the line, just off it, at the middle or,
    // where that is taken, further along it or on its other side.
    for (a, b, color, text) in line_labels {
        let mut ang = -(b[1] - a[1]).atan2(b[0] - a[0]).to_degrees();
        if ang > 90.0 {
            ang -= 180.0;
        } else if ang <= -90.0 {
            ang += 180.0;
        }
        let r = ang.to_radians();
        // The text's up direction on the page.
        let (nx, ny) = (-r.sin(), -r.cos());
        let mut best: Option<(usize, Shape)> = None;
        'search: for t in [0.5, 0.42, 0.58, 0.34, 0.66, 0.26, 0.74, 0.18, 0.82] {
            // Above the line the baseline is 2.5 pt off it; below, the
            // top of the text is.
            for off in [2.5, -(label * 0.8 + 2.5)] {
                let s = Shape::Text {
                    at: [
                        a[0] + (b[0] - a[0]) * t + nx * off,
                        a[1] + (b[1] - a[1]) * t + ny * off,
                    ],
                    angle: ang,
                    size: label,
                    color,
                    bold: false,
                    anchor: 0.5,
                    text: text.clone(),
                };
                let cost = obstacles.cost(&s);
                if best.as_ref().is_none_or(|(c, _)| cost < *c) {
                    best = Some((cost, s));
                }
                if cost == 0 {
                    break 'search;
                }
            }
        }
        // A length that would cover another label is left out rather than
        // made unreadable (UX-011, a chimney's 0,6 m flashing under its
        // area); the totals at the foot still count the line.
        if let Some((cost, s)) = best
            && cost < TEXT_COST
        {
            obstacles.put(&mut shapes, s);
        }
    }

    // Faces: area and pitch, at the middle of the face or, where a window,
    // chimney, line or another label is in the way, at the free spot
    // nearest to it inside the face. Inside a window or chimney is never
    // free, however large it is (the boxes are obstacles since the line
    // lengths).
    for (poly, area_text, pitch_text) in face_labels {
        let Some(c) = centroid(&poly) else { continue };
        let rows = |at: [f64; 2]| {
            [
                Shape::Text {
                    at: [at[0], at[1] - 1.0],
                    angle: 0.0,
                    size: 8.5,
                    color: INK,
                    bold: false,
                    anchor: 0.5,
                    text: area_text.clone(),
                },
                Shape::Text {
                    at: [at[0], at[1] + 10.0],
                    angle: 0.0,
                    size: 9.5,
                    color: BRAND,
                    bold: true,
                    anchor: 0.5,
                    text: pitch_text.clone(),
                },
            ]
        };
        let at = match free_spot(&poly, c, |at| obstacles.free(&rows(at))) {
            Some(at) => at,
            // A face too small for its label (a dormer cheek): the label
            // goes beside it with a thin leader to the face (UX-011).
            None => {
                let b = bbox(&poly);
                let near = box_quad([b[0] - 60.0, b[1] - 60.0, b[2] + 60.0, b[3] + 60.0]);
                match free_spot(&near, c, |at| obstacles.free(&rows(at))) {
                    Some(at) => {
                        let quads: Vec<[f64; 2]> =
                            rows(at).iter().filter_map(text_quad).flatten().collect();
                        let lb = bbox(&quads);
                        let from = [c[0].clamp(lb[0], lb[2]), c[1].clamp(lb[1], lb[3])];
                        if (from[0] - c[0]).hypot(from[1] - c[1]) > 1.0 {
                            obstacles.add_segment([from, c]);
                            shapes.push(Shape::Line {
                                a: from,
                                b: c,
                                color: MUTED,
                                width: 0.4,
                                dashed: false,
                            });
                        }
                        at
                    }
                    None => c,
                }
            }
        };
        for s in rows(at) {
            obstacles.put(&mut shapes, s);
        }
    }
    // Foot: total area and line totals by code.
    let fy = PAGE_H - MARGIN - foot_h;
    shapes.push(Shape::Line {
        a: [MARGIN, fy],
        b: [PAGE_W - MARGIN, fy],
        color: MUTED,
        width: 0.5,
        dashed: false,
    });
    let q = crate::report::calc(project);
    let total = q["totals"]["roof_area"].as_f64().unwrap_or(0.0);
    shapes.push(Shape::Text {
        at: [MARGIN, fy + 18.0],
        angle: 0.0,
        size: 11.0,
        color: INK,
        bold: true,
        anchor: 0.0,
        text: format!("A = {} m²", num(total, d)),
    });
    for (i, (code, v)) in codes.iter().enumerate() {
        let kind = code_kind(code);
        let x = MARGIN + 150.0 + (i % FOOT_PER_ROW) as f64 * FOOT_COL_W;
        let y = fy + 18.0 + (i / FOOT_PER_ROW) as f64 * FOOT_ROW_H;
        shapes.push(Shape::Text {
            at: [x, y],
            angle: 0.0,
            size: 9.0,
            color: kind.map_or(MUTED, kind_color),
            bold: true,
            anchor: 0.0,
            text: code.clone(),
        });
        // A gap after the code, also after a wide one ("WH", "OR").
        let gap = (text_width(&ansi(code), 9.0, true) + 3.0).max(16.0);
        shapes.push(Shape::Text {
            at: [x + gap, y],
            angle: 0.0,
            size: 9.0,
            color: INK,
            bold: false,
            anchor: 0.0,
            text: format!("{} m", num(*v, d)),
        });
    }
    shapes.push(Shape::Text {
        at: [MARGIN, fy + 36.0 + foot_extra],
        angle: 0.0,
        size: 7.0,
        color: MUTED,
        bold: false,
        anchor: 0.0,
        text: format!("1 : {}", scale_label(scale)),
    });
    for (i, row) in legend.into_iter().enumerate() {
        shapes.push(Shape::Text {
            at: [MARGIN + 150.0, fy + legend_y + i as f64 * LEGEND_ROW_H],
            angle: 0.0,
            size: LEGEND_SIZE,
            color: MUTED,
            bold: false,
            anchor: 0.0,
            text: row,
        });
    }
    shapes
}

/// Size and row height of the legend at the foot, pt.
pub(super) const LEGEND_SIZE: f64 = 7.0;
pub(super) const LEGEND_ROW_H: f64 = 9.0;

/// The legend "T Okapy · F Hřebeny · …" of the codes on the sheet, wrapped
/// to the width of the foot beside the area. Names from the caller are
/// untrusted: control characters are dropped and a name is cut at 60
/// characters; at most 64 codes are named.
pub(super) fn legend_rows(
    codes: &[(String, f64)],
    names: &BTreeMap<String, String>,
) -> Vec<String> {
    let width = PAGE_W - 2.0 * MARGIN - 150.0;
    let mut rows: Vec<String> = Vec::new();
    for (code, _) in codes.iter().take(64) {
        let Some(name) = names.get(code) else {
            continue;
        };
        let name: String = name.chars().filter(|c| !c.is_control()).take(60).collect();
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let item = format!("{code} {name}");
        match rows.last_mut() {
            Some(last)
                if text_width(&ansi(&format!("{last} · {item}")), LEGEND_SIZE, false) <= width =>
            {
                // SVG collapses runs of spaces: a middle dot keeps the items apart.
                last.push_str(" · ");
                last.push_str(&item);
            }
            _ => rows.push(item),
        }
    }
    rows
}

/// Width of one line total in the sheet's foot, height of a foot row, pt,
/// and how many totals fit in a row beside the area.
pub(super) const FOOT_COL_W: f64 = 92.0;
pub(super) const FOOT_ROW_H: f64 = 13.0;
pub(super) const FOOT_PER_ROW: usize = 7;

/// Rows the foot needs for `n` line totals (at least one).
pub(super) fn foot_rows(n: usize) -> usize {
    n.div_ceil(FOOT_PER_ROW).max(1)
}

/// The drawing scale, 1 : n, rounded (1 m = `scale` points; 1 pt = 25.4/72 mm).
pub(super) fn scale_label(scale: f64) -> String {
    let n = 1000.0 / (scale * 25.4 / 72.0);
    format!("{}", (n / 5.0).round().max(1.0) * 5.0)
}

pub(super) fn centroid(poly: &[[f64; 2]]) -> Option<[f64; 2]> {
    let n = poly.len();
    if n < 3 {
        return None;
    }
    let (mut a, mut cx, mut cy) = (0.0, 0.0, 0.0);
    for i in 0..n {
        let (p, q) = (poly[i], poly[(i + 1) % n]);
        let cr = p[0] * q[1] - q[0] * p[1];
        a += cr;
        cx += (p[0] + q[0]) * cr;
        cy += (p[1] + q[1]) * cr;
    }
    if a.abs() < 1e-9 {
        let m = poly
            .iter()
            .fold([0.0, 0.0], |s, p| [s[0] + p[0], s[1] + p[1]]);
        return Some([m[0] / n as f64, m[1] / n as f64]);
    }
    Some([cx / (3.0 * a), cy / (3.0 * a)])
}

/// The bounding box `[x0, y0, x1, y1]` of some points.
pub(super) fn bbox(pts: &[[f64; 2]]) -> [f64; 4] {
    pts.iter()
        .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| {
            [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ]
        })
}
