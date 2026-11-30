//! Exports of a finished roof for the offer: the plan drawing with line
//! lengths, face areas and pitches (SVG and PDF), and the text list the
//! user pastes into the price sheet.
//!
//! The text list reproduces DACAD's "Liste" (Data > Listen, DACAD.exe
//! FUN_00d0ac30, string table 1750-1782) as TERRAN's DACAD build writes it
//! for the price sheet: Slovak section heads, line and material names with
//! their numeric prefixes (`6 Odkvap -`, `Škridla - `). TERRAN's price sheet
//! looks up exactly these words, so they are the export payload and stay as
//! they are in every UI language.
//!
//! The layout is byte for byte the list TERRAN's DACAD wrote for a real job
//! (2026-11-08, test `the_list_is_terrans_dacad_list`): a head line, then
//! the roof windows when there are any (`STREŠNÉ OKNÁ`), the faces with
//! their rafter length and their deductions (`STREŠNÉ PLOCHY`), the wall
//! and material totals (`PLOCHY`, `Stena : 1` first) and the line totals
//! (`LÍNIE`). Values are checked against lists DACAD wrote under Wine for
//! a 10 × 8 m hip roof (2026-11-08) and for the same roof with a window
//! and a chimney (runs P3a and P3c, 2026-11-10).
//!
//! The sheet (`__VYPOCTY_<date> CZ.xls`, sheet DATA, pasted at DH69) reads
//! face areas only from rows 73-115, i.e. the first 41 faces; DACAD's list
//! has the same limit. Not verified against DACAD: how it numbers dormer
//! faces (here `Z<parts + 1>.nn`, one number for all dormers) and the wall
//! area of several joined roofs.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::Project;
use crate::roof::{LineKind, RoofGeometry};

/// 60 dashes: DACAD's separator line (DACAD.exe 0x00eae7d4).
const DASHES: &str = "------------------------------------------------------------";

/// How the list is written.
#[derive(Debug, Clone, PartialEq)]
pub struct ListOptions {
    /// First word of the head line (DACAD writes the file path there).
    pub title: String,
    /// Date and time as DACAD writes it, `dd.mm.yyyy hh:mm`.
    pub stamp: String,
    /// Decimals of lengths and areas (DACAD's precision setting; TERRAN
    /// uses millimetres, angles always have two).
    pub decimals: usize,
}

impl ListOptions {
    pub fn new(title: impl Into<String>, stamp: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            stamp: stamp.into(),
            decimals: 3,
        }
    }
}

/// Group name of a line code in TERRAN's DACAD (string table 1542-1559).
fn line_group(code: &str) -> &'static str {
    match code {
        "T" => "6 Odkvap -",
        "F" => "1 Hrebeň -",
        "G" => "2 Nárožie -",
        "K" => "3 Úžlabie -",
        "P" => "7 Pult -",
        "OL" => "4 Krajné ľavé -",
        "OR" => "5 Krajné pravé -",
        "OS" => "94 Krajné šikmo -",
        "WV" => "91 Predné napojenie -",
        "WH" => "93 Zadné napojenie -",
        "WS" => "92 Bočné napojenie -",
        "c" => "Zlom -",
        "v" => "Vertikálne -",
        "h" => "Horizontálne -",
        "S" => "Schlucht -",
        "z" => "Deliaca línia -",
        "n" => "žiadne -",
        _ => "Nedefinované -",
    }
}

/// Material group name in TERRAN's DACAD (strings 1600-1605), or the
/// project's own name for the material.
fn material_group(project: &Project, m: u8) -> String {
    let own = project
        .material_names
        .get(usize::from(m.max(1) - 1))
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());
    if let Some(n) = own {
        return n.to_string();
    }
    match m {
        0 => "žiadny Materiál",
        1 => "Škridla - ",
        2 => "Plech - ",
        3 => "Kameň",
        4 => "Bridlica",
        5 => "Solarpanel",
        _ => return format!("Material {m}"),
    }
    .to_string()
}

/// A number with a decimal comma, as DACAD prints it under a German locale.
pub fn num(v: f64, decimals: usize) -> String {
    let s = format!("{:.*}", decimals, v);
    let s = if s
        .trim_start_matches('-')
        .chars()
        .all(|c| c == '0' || c == '.')
    {
        s.trim_start_matches('-').to_string()
    } else {
        s
    };
    s.replace('.', ",")
}

/// "m²" as DACAD shows it on TERRAN's computers: DACAD writes the ANSI
/// byte 0xB2, which a Central European Windows (code page 1250) shows as
/// "˛". TERRAN's price sheet searches for this glyph.
const M2: &str = "m\u{2db}";

/// A length or area as DACAD's list takes it: from the SOL, where the core
/// printed it with `%10.5f`, read back as a float. The totals are sums of
/// these (5 hips of 6.4627008 m give 32,313 m in TERRAN's list, not the
/// 32,314 m of the exact sum).
fn sol_value(v: f64) -> f64 {
    if !v.is_finite() || v.abs() > 1e9 {
        return v;
    }
    f64::from(crate::coresol::num::requantize(v as f32))
}

struct ListLine {
    code: String,
    length: f64,
}

struct ListFace {
    name: String,
    pitch: f64,
    area: f64,
    rafter: Option<f64>,
    material: u8,
    /// Everything but windows cut out of the face, one negative entry per
    /// chimney or opening with its length up the slope (see [`cut_rows`]).
    holes: Vec<Cut>,
    /// The roof windows on the face (width, height), one negative entry
    /// each.
    windows: Vec<(f64, f64)>,
}

impl ListFace {
    /// The face's area less everything cut out of it.
    fn net(&self) -> f64 {
        self.area
            - self.holes.iter().map(|h| h.area).sum::<f64>()
            - self.windows.iter().map(|(w, h)| w * h).sum::<f64>()
    }
}

/// The deductions of a face other than windows, `total` m² in all: one
/// row per chimney and roof opening with its area and its length up the
/// slope, as DACAD lists the holes of a face (`Z1.01:1 35,00° -0,78m²
/// Dĺžka krokvy=0,98m`, DACAD run P3a). Where those do not make up the
/// total (a dormer, a joined roof), one row without a length.
fn cut_rows(project: &Project, face: &crate::roof::RoofFace, total: f64) -> Vec<Cut> {
    if total <= 1e-9 {
        return Vec::new();
    }
    let rows = object_cuts(project, face);
    let sum: f64 = rows.iter().map(|r| r.area).sum();
    // The core's areas are float32 printed with five decimals.
    if rows.is_empty() || (sum - total).abs() > 5e-4 {
        return vec![Cut {
            item: None,
            area: total,
            rise: None,
        }];
    }
    rows
}

/// What each chimney, roof opening and tower shaft ([`cutouts`]) cuts out
/// of `face`, m² on the slope, by the plan they share.
fn object_cuts(project: &Project, face: &crate::roof::RoofFace) -> Vec<Cut> {
    use geo::{Area, BooleanOps, MultiPolygon};
    let outline = MultiPolygon::new(vec![crate::union::to_geo(&crate::openings::plan(face))]);
    let (up, tan) = crate::openings::slope(face);
    let sec = (1.0 + tan * tan).sqrt();
    let mut rows = Vec::new();
    for (item, corners) in cutouts(project).into_iter().enumerate() {
        if corners.len() < 3 {
            continue;
        }
        let cut = outline.intersection(&MultiPolygon::new(vec![crate::union::to_geo(&corners)]));
        let a = cut.unsigned_area();
        if a < 1e-9 {
            continue;
        }
        let (lo, hi) = cut
            .0
            .iter()
            .flat_map(|p| p.exterior().points())
            .map(|q| q.x() * up.x + q.y() * up.y)
            .fold((f64::MAX, f64::MIN), |(lo, hi), t| (lo.min(t), hi.max(t)));
        let rise = (face.pitch_deg > 0.01 && hi > lo).then_some((hi - lo) * sec);
        rows.push(Cut {
            item: Some(item),
            area: a * sec,
            rise,
        });
    }
    rows
}

/// What each chimney, roof opening and tower shaft takes off the roof `geo`
/// of one building, m² on the slope over all its faces, as `(kind, index,
/// area)` with `kind` `chimney`, `hole` or `tower` and `index` in that
/// kind's list (audit r23 UX-2207: the breakdown names each row by its
/// object). `None` when the sum does not match what the calculation
/// deducted for chimneys and openings (`openings` of kind chimney and
/// hole) within 1 cm² per object, so no row is named wrongly.
pub fn part_cutouts(
    project: &Project,
    geo: &crate::roof::RoofGeometry,
) -> Option<Vec<(&'static str, usize, f64)>> {
    let n_ch = project.chimneys.len();
    let n_op = project.roof_openings.len();
    let mut by: std::collections::BTreeMap<usize, f64> = Default::default();
    for f in &geo.faces {
        if f.polygon.len() < 3 {
            continue;
        }
        for row in object_cuts(project, f) {
            if let Some(i) = row.item {
                *by.entry(i).or_default() += row.area;
            }
        }
    }
    let want: f64 = (geo.openings.iter())
        .filter(|o| {
            matches!(
                o.kind,
                crate::roof::OpeningKind::Chimney | crate::roof::OpeningKind::Hole
            )
        })
        .map(|o| o.area)
        .sum();
    let sum: f64 = by.values().sum();
    if by.is_empty() || !sum.is_finite() || (sum - want).abs() > 1e-4 * by.len() as f64 + 5e-4 {
        return None;
    }
    Some(
        by.into_iter()
            .map(|(i, a)| {
                if i < n_ch {
                    ("chimney", i, a)
                } else if i < n_ch + n_op {
                    ("hole", i - n_ch, a)
                } else {
                    ("tower", i - n_ch - n_op, a)
                }
            })
            .collect(),
    )
}

/// The outlines a face's deduction rows are matched with: the chimneys,
/// the roof openings, then the shaft of every tower that calculates (cut
/// out like a chimney, `openings::with_tower_shafts`).
fn cutouts(project: &Project) -> Vec<Vec<crate::geom::Point2>> {
    project
        .chimneys
        .iter()
        .chain(&project.roof_openings)
        .map(|c| c.corners.clone())
        .chain(project.towers.iter().map(|t| {
            if t.problems().is_empty() {
                t.footprint()
            } else {
                Vec::new()
            }
        }))
        .collect()
}

/// What each chimney and roof opening of `project` takes off the
/// calculated roofs `geos` (the project's own calculation), m² on the
/// slope, summed over every face it cuts: the rows the list export gives
/// it (audit r22 MATH-2103: a chimney on the ridge loses area on two
/// faces of different pitch). In the order chimneys, then roof openings;
/// `None` for one that cuts no face, or a face whose deductions could not
/// be told apart per object.
pub fn cutout_deductions(
    project: &Project,
    geos: &[crate::roof::RoofGeometry],
) -> Vec<Option<f64>> {
    use geo::{Area, BooleanOps, MultiPolygon};
    let n = project.chimneys.len() + project.roof_openings.len();
    let mut out: Vec<Option<f64>> = vec![None; n];
    let mut unknown = vec![false; n];
    let shapes = cutouts(project);
    for geo in geos {
        for (fi, f) in geo.faces.iter().enumerate() {
            let in_windows: f64 = (geo.window_cuts.iter())
                .filter(|w| w.face == fi)
                .map(|w| w.width * w.height)
                .sum();
            for row in cut_rows(project, f, f.deducted - in_windows) {
                match row.item {
                    Some(i) if i < n => *out[i].get_or_insert(0.0) += row.area,
                    Some(_) => {}
                    None => {
                        // One row for the whole face: every object cutting
                        // it has no figure of its own.
                        let outline = MultiPolygon::new(vec![crate::union::to_geo(
                            &crate::openings::plan(f),
                        )]);
                        for (i, c) in shapes.iter().enumerate().take(n) {
                            if c.len() >= 3
                                && outline
                                    .intersection(&MultiPolygon::new(vec![crate::union::to_geo(c)]))
                                    .unsigned_area()
                                    > 1e-9
                            {
                                unknown[i] = true;
                            }
                        }
                    }
                }
            }
        }
    }
    out.into_iter()
        .zip(unknown)
        .map(|(a, u)| if u { None } else { a.filter(|a| a.is_finite()) })
        .collect()
}

/// One row of [`cut_rows`].
struct Cut {
    /// Index in [`cutouts`] (chimneys, roof openings, tower shafts);
    /// `None` for the rest of the face's deductions in one row.
    item: Option<usize>,
    area: f64,
    /// Length up the slope.
    rise: Option<f64>,
}

struct Collected {
    lines: Vec<ListLine>,
    /// Faces per part (index = part), then the dormer and hand-drawn faces.
    faces: Vec<Vec<ListFace>>,
    other_faces: Vec<ListFace>,
    minus: BTreeMap<String, f64>,
}

fn collect(project: &Project, geos: &[RoofGeometry]) -> Collected {
    let mut lines = Vec::new();
    let mut minus: BTreeMap<String, f64> = BTreeMap::new();
    let mut faces = Vec::new();
    let mut dormer_faces = Vec::new();
    let dormer_roof = geos.len() + 1;
    let mut wall_offset = 0usize;
    for (pi, geo) in geos.iter().enumerate() {
        for l in &geo.lines {
            lines.push(ListLine {
                code: l.dacad_code().to_string(),
                length: sol_value(l.length()),
            });
        }
        for (code, len) in &geo.minus_lines {
            *minus.entry(code.clone()).or_default() += len;
        }
        let n_walls = project.parts.get(pi).map_or(0, |p| p.edges.len());
        let mut part_faces = Vec::new();
        for (fi, f) in geo.faces.iter().enumerate() {
            let zs = f.polygon.iter().map(|p| p[2]);
            let (lo, hi) = zs.fold((f64::MAX, f64::MIN), |(lo, hi), z| (lo.min(z), hi.max(z)));
            let s = f.pitch_deg.to_radians().sin();
            let rafter = (f.pitch_deg > 0.01 && s > 1e-9 && hi >= lo).then(|| (hi - lo) / s);
            let windows: Vec<(f64, f64)> = geo
                .window_cuts
                .iter()
                .filter(|w| w.face == fi)
                .map(|w| (w.width, w.height))
                .collect();
            let in_windows: f64 = windows.iter().map(|(w, h)| w * h).sum();
            let mut face = ListFace {
                name: String::new(),
                pitch: f.pitch_deg,
                area: sol_value(f.area + f.deducted),
                rafter,
                material: f.material,
                holes: cut_rows(project, f, f.deducted - in_windows),
                windows,
            };
            // Dormer faces belong to no wall of the part (edge usize::MAX).
            if f.edge < n_walls {
                face.name = format!("Z{}.{:02}", pi + 1, wall_offset + f.edge + 1);
                part_faces.push(face);
            } else {
                face.name = format!("Z{dormer_roof}.{:02}", dormer_faces.len() + 1);
                dormer_faces.push(face);
            }
        }
        for c in &geo.clad_faces {
            part_faces.push(ListFace {
                name: format!("Z{}.{:02}", pi + 1, wall_offset + c.edge.min(n_walls) + 1),
                pitch: 90.0,
                area: c.area,
                rafter: None,
                material: c.material,
                holes: Vec::new(),
                windows: Vec::new(),
            });
        }
        faces.push(part_faces);
        wall_offset += n_walls;
    }
    for l in project.manual_lines.iter().filter(|l| l.counted()) {
        lines.push(ListLine {
            code: l.code.clone(),
            length: sol_value(l.length()),
        });
    }
    let manual = project
        .manual_faces
        .iter()
        .enumerate()
        .filter(|(_, f)| f.pitch_counts())
        .map(|(i, f)| ListFace {
            name: format!("Z0.{:02}", i + 1),
            pitch: f.pitch_deg,
            area: f.area(),
            rafter: None,
            material: crate::model::DEFAULT_MATERIAL,
            holes: Vec::new(),
            windows: Vec::new(),
        });
    dormer_faces.extend(manual);
    let results = crate::tower::results(project);
    let roofs = tower_list_roofs(project, geos, &results);
    // Towers: each roof tier (and a flat top) is a face of its own roof,
    // numbered after the dormers' (`Z<n>.<tier>`), with its lines. A row
    // carries the tier's number from 1 as the tower dialog and the
    // results' steps count them (lantern tiers are wall, no row; the flat
    // top is the number after the last tier), so `Z2.03` is "Pás 3" (audit
    // r2 UX-006). A rectangle's sides along its depth, of their own pitch
    // (audit MATH-006), are a second row of the tier's number, as the list
    // gives every face of one wall the wall's number.
    for (r, roof_no) in results
        .iter()
        .zip(roofs)
        .filter_map(|(r, n)| Some((r.as_ref()?, n?)))
    {
        for t in r
            .tiers
            .iter()
            .filter(|t| t.kind == crate::tower::TierKind::Roof)
        {
            let own = t.area - t.depth_sides.map_or(0.0, |d| d.area);
            let rows = std::iter::once((t.pitch_deg, own))
                .chain(t.depth_sides.map(|d| (d.pitch_deg, d.area)));
            for (pitch, area) in rows {
                dormer_faces.push(ListFace {
                    name: tower_row_name(roof_no, t.index),
                    // A tier leaning outward (over 90°, under a cornice) is
                    // listed with its slope from the horizontal.
                    pitch: pitch.min(180.0 - pitch),
                    area,
                    rafter: None,
                    material: t.material,
                    holes: Vec::new(),
                    windows: Vec::new(),
                });
            }
        }
        if let Some(cap) = &r.cap {
            dormer_faces.push(ListFace {
                name: tower_row_name(roof_no, r.tiers.len()),
                pitch: 0.0,
                area: cap.area,
                rafter: None,
                material: cap.material,
                holes: Vec::new(),
                windows: Vec::new(),
            });
        }
        for l in &r.lines {
            lines.push(ListLine {
                code: l.code.to_string(),
                length: l.length,
            });
        }
    }
    Collected {
        lines,
        faces,
        other_faces: dormer_faces,
        minus,
    }
}

/// The roof number each tower's rows carry in the list (`Z<n>.<tier>`),
/// in the order of `results` (`tower::results` of the project): after the
/// buildings' roofs and the dormers' and hand-drawn faces' roof when
/// there is one; `None` for a tower without a roof. What the breakdown
/// names the tiers by (audit r3 UX-008).
pub fn tower_list_roofs(
    project: &Project,
    geos: &[RoofGeometry],
    results: &[Option<crate::tower::TowerResult>],
) -> Vec<Option<usize>> {
    let others = geos.iter().enumerate().any(|(pi, g)| {
        let n = project.parts.get(pi).map_or(0, |p| p.edges.len());
        g.faces.iter().any(|f| f.edge >= n)
    }) || project.manual_faces.iter().any(|f| f.pitch_counts());
    let mut no = geos.len() + usize::from(others);
    results
        .iter()
        .map(|r| {
            r.as_ref().map(|_| {
                no += 1;
                no
            })
        })
        .collect()
}

/// The list's name of the row of tier `tier` (from 0; the tier count for
/// the flat top) of the tower listed as roof `roof`.
pub fn tower_row_name(roof: usize, tier: usize) -> String {
    format!("Z{roof}.{:02}", tier + 1)
}

fn section(out: &mut String, head: &str) {
    out.push_str("\n\n");
    out.push_str(DASHES);
    out.push('\n');
    out.push_str(head);
    out.push('\n');
    out.push_str(DASHES);
    out.push('\n');
}

/// The text list for the price sheet (DACAD's "Liste", see the module docs).
/// Lines end with `\n`; a pasted list fills one spreadsheet row per line.
pub fn dacad_list(project: &Project, opts: &ListOptions) -> String {
    dacad_list_of(project, &crate::openings::generate_project(project), opts)
}

/// [`dacad_list`] of roofs already calculated
/// (`openings::generate_project(project)`).
pub fn dacad_list_of(project: &Project, geos: &[RoofGeometry], opts: &ListOptions) -> String {
    let d = opts.decimals.min(6);
    let len = |v: f64| format!("{}m", num(v, d));
    let area = |v: f64| format!("{}{M2}", num(v, d));
    let deg = |v: f64| format!("{}°", num(v, 2));
    let c = collect(project, geos);

    // Head: path, padded to 60 characters, then date and time.
    let title: String = opts.title.chars().filter(|ch| !ch.is_control()).collect();
    let pad = 60usize
        .saturating_sub(title.chars().count() + opts.stamp.chars().count())
        .max(1);
    let mut out = format!("{title}{}{}", " ".repeat(pad), opts.stamp);
    let rafter = |r: Option<f64>| {
        r.map(|r| format!(" Dĺžka krokvy={}", len(sol_value(r))))
            .unwrap_or_default()
    };

    // Roof windows, named after their face and numbered within it
    // (`Fenster1.01/1`), before the faces as in DACAD's list (FUN_00d0ac30,
    // strings 1774-1775; DACAD run P3a, 2026-11-10). Tectora keeps no window
    // material, which is DACAD's default ("žiadny Materiál", string 1600).
    let faces = || c.faces.iter().flatten().chain(&c.other_faces);
    if faces().any(|f| !f.windows.is_empty()) {
        section(&mut out, "STREŠNÉ OKNÁ");
        for f in faces() {
            let face = f.name.strip_prefix('Z').unwrap_or(&f.name);
            for (k, (w, h)) in f.windows.iter().enumerate() {
                let _ = writeln!(
                    out,
                    " Fenster{face}/{}   Breite = {}   Höhe = {}   Material = žiadny Materiál",
                    k + 1,
                    len(*w),
                    len(*h)
                );
            }
        }
    }

    // Faces with their rafter length. Each face is followed by its
    // deductions, numbered within the face: chimneys and openings as
    // `Z1.01:1`, then every window as `Z1.01/2` with the face's rafter
    // length (DACAD runs P3a, P3c).
    section(&mut out, "STREŠNÉ PLOCHY");
    for f in faces() {
        let _ = writeln!(
            out,
            "{} {} {}{}",
            f.name,
            deg(f.pitch),
            area(f.area),
            rafter(f.rafter)
        );
        let mut k = 0;
        for h in &f.holes {
            k += 1;
            let _ = writeln!(
                out,
                "{}:{k} {} {}{}",
                f.name,
                deg(f.pitch),
                area(-h.area),
                rafter(h.rise)
            );
        }
        for (w, h) in &f.windows {
            k += 1;
            let _ = writeln!(
                out,
                "{}/{k} {} {}{}",
                f.name,
                deg(f.pitch),
                area(-(w * h)),
                rafter(f.rafter)
            );
        }
    }
    if project.parts.len() > 1 {
        for (i, fs) in c.faces.iter().enumerate() {
            let s: f64 = fs.iter().map(ListFace::net).sum();
            let _ = writeln!(out, "   Dach-Nummer {}: normal: S={}", i + 1, area(s));
        }
    }
    out.push_str(DASHES);
    out.push('\n');

    // The wall area, then the area per material. DACAD adds a "-Norm" group
    // only when a measuring norm is set (Konfigurácia > Norma); out of the
    // box it is "(0) none" and the list has no such row (DACAD runs P3a,
    // P3c, 2026-11-10). A gross "-Norm" row would also be the last
    // "Škridla" row the price sheet's lookup finds.
    section(&mut out, "PLOCHY");
    if let Some(w) = crate::openings::wall_area(project).filter(|w| *w > 1e-9) {
        let _ = writeln!(out, "Stena : 1 {}", area(w));
    }
    let mut by_material: BTreeMap<u8, f64> = BTreeMap::new();
    // Material 0 is DACAD's "no material" (string 1600): its faces stay
    // in the roof area and out of the material rows, the list's rule
    // before audit MATH-007; whether DACAD's list does the same is open
    // (`docs/core-verification.md`, audit-core-r1 MATH-005).
    for f in c.faces.iter().flatten().chain(&c.other_faces) {
        if f.material > 0 {
            *by_material.entry(f.material).or_default() += f.net();
        }
    }
    for (m, total) in &by_material {
        let name = material_group(project, *m);
        let _ = writeln!(out, "{name} {}", area(*total));
    }

    // Line totals, sorted by group name like DACAD's group list.
    section(&mut out, "LÍNIE");
    let mut groups: BTreeMap<&'static str, (String, f64)> = BTreeMap::new();
    for l in &c.lines {
        if l.code == "n" || l.code == "z" {
            continue;
        }
        let g = groups
            .entry(line_group(&l.code))
            .or_insert_with(|| (l.code.clone(), 0.0));
        g.1 += l.length;
    }
    for (name, (code, total)) in &groups {
        let total = total - c.minus.get(code).copied().unwrap_or(0.0);
        let _ = writeln!(out, "{name} {}", len(total));
    }
    out
}

/// What the price-sheet list says, as numbers, for the Export dialog to show
/// in the user's language (review UX-003): the list text itself stays in the
/// price sheet's words and is what the copy button copies. Same rows and the
/// same values as [`dacad_list`] (test `the_summary_has_the_lists_rows`).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ListSummary {
    /// Decimals of lengths and areas in the list.
    pub decimals: usize,
    pub windows: Vec<SummaryWindow>,
    pub faces: Vec<SummaryFace>,
    /// Wall area (`Stena : 1`), m².
    pub wall_area: Option<f64>,
    pub materials: Vec<SummaryMaterial>,
    /// Line totals, one per group of the list, in the list's order.
    pub lines: Vec<SummaryLine>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct SummaryWindow {
    /// The face's number in the list without the `Z` (`1.03`).
    pub face: String,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct SummaryFace {
    /// The face's number in the list without the `Z` (`1.01`).
    pub name: String,
    pub pitch: f64,
    /// Area before deductions, as the face's row of the list.
    pub area: f64,
    /// Everything the face's deduction rows take off, m² (positive).
    pub deducted: f64,
    pub rafter: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct SummaryMaterial {
    pub material: u8,
    pub area: f64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct SummaryLine {
    /// The line code of the group (T, F, G, K, OL, OR, OS, P, c, S, WV, WH,
    /// WS, …).
    pub code: String,
    pub length: f64,
}

/// The rows of [`dacad_list`] as numbers (see [`ListSummary`]).
pub fn list_summary(project: &Project, opts: &ListOptions) -> ListSummary {
    list_summary_of(project, &crate::openings::generate_project(project), opts)
}

/// [`list_summary`] of roofs already calculated.
pub fn list_summary_of(
    project: &Project,
    geos: &[RoofGeometry],
    opts: &ListOptions,
) -> ListSummary {
    let c = collect(project, geos);
    let faces = || c.faces.iter().flatten().chain(&c.other_faces);
    let bare = |n: &str| n.strip_prefix('Z').unwrap_or(n).to_string();
    let windows = faces()
        .flat_map(|f| {
            f.windows.iter().map(|(w, h)| SummaryWindow {
                face: bare(&f.name),
                width: *w,
                height: *h,
            })
        })
        .collect();
    let face_rows = faces()
        .map(|f| SummaryFace {
            name: bare(&f.name),
            pitch: f.pitch,
            area: f.area,
            deducted: f.holes.iter().map(|h| h.area).sum::<f64>()
                + f.windows.iter().map(|(w, h)| w * h).sum::<f64>(),
            rafter: f.rafter.map(sol_value),
        })
        .collect();
    let mut by_material: BTreeMap<u8, f64> = BTreeMap::new();
    // Material 0 stays out of the material rows, as in `dacad_list`.
    for f in faces() {
        if f.material > 0 {
            *by_material.entry(f.material).or_default() += f.net();
        }
    }
    let mut groups: BTreeMap<&'static str, (String, f64)> = BTreeMap::new();
    for l in &c.lines {
        if l.code == "n" || l.code == "z" {
            continue;
        }
        let g = groups
            .entry(line_group(&l.code))
            .or_insert_with(|| (l.code.clone(), 0.0));
        g.1 += l.length;
    }
    ListSummary {
        decimals: opts.decimals.min(6),
        windows,
        faces: face_rows,
        wall_area: crate::openings::wall_area(project).filter(|w| *w > 1e-9),
        materials: by_material
            .into_iter()
            .map(|(material, area)| SummaryMaterial { material, area })
            .collect(),
        lines: groups
            .into_values()
            .map(|(code, total)| SummaryLine {
                length: total - c.minus.get(&code).copied().unwrap_or(0.0),
                code,
            })
            .collect(),
    }
}

/// The summary of the list, checked like [`checked`] (for the Export dialog).
pub fn checked_summary(project: &Project, opts: &ListOptions) -> Result<ListSummary, String> {
    project.check_limits()?;
    Ok(crate::work::calculate(|| list_summary(project, opts))?)
}

/// The text list alone, checked like [`checked`], without drawing the
/// sheet (MCP `export_list`; audit HUNTC-001).
pub fn checked_list(project: &Project, opts: &ListOptions) -> Result<String, String> {
    project.check_limits()?;
    Ok(crate::work::calculate(|| dacad_list(project, opts))?)
}

/// [`checked_list`] with the list's summary (the tables the Export dialog
/// shows beside the text), from one calculation of the roofs.
pub fn checked_list_with_summary(
    project: &Project,
    opts: &ListOptions,
) -> Result<(String, ListSummary), String> {
    project.check_limits()?;
    Ok(crate::work::calculate(|| {
        let geos = crate::openings::generate_project(project);
        (
            dacad_list_of(project, &geos, opts),
            list_summary_of(project, &geos, opts),
        )
    })?)
}

/// What the Export dialog shows: the list, the sheet (SVG) and the list's
/// summary, from one calculation of the roofs.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Preview {
    pub list: String,
    pub svg: String,
    pub summary: ListSummary,
}

/// [`Preview`] of a project whose input was checked; bounded and guarded
/// like every calculation ([`crate::work::calculate`]).
pub fn preview(
    project: &Project,
    opts: &ListOptions,
    names: &BTreeMap<String, String>,
) -> Result<Preview, crate::work::Refusal> {
    crate::work::calculate(|| {
        let geos = crate::openings::generate_project(project);
        let info = SheetInfo {
            stamp: opts.stamp.clone(),
            decimals: opts.decimals,
        };
        Preview {
            list: dacad_list_of(project, &geos, opts),
            svg: sheet_svg(&plan_sheet_named_of(project, &geos, &info, names)),
            summary: list_summary_of(project, &geos, opts),
        }
    })
}

/// `dd.mm.yyyy hh:mm` of a Unix time in milliseconds, in UTC (for callers
/// without the user's clock, e.g. the MCP server; the app passes local time).
pub fn utc_stamp(ms: u64) -> String {
    let secs = ms / 1000;
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    // Civil date from days since 1970-01-01 (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{day:02}.{month:02}.{year:04} {:02}:{:02}",
        rem / 3600,
        rem % 3600 / 60
    )
}

// ---------------------------------------------------------------------------
// Plan drawing

/// A4 landscape in PostScript points.
const PAGE_W: f64 = 841.89;
const PAGE_H: f64 = 595.28;
const MARGIN: f64 = 28.0;

/// Line colours of the light theme (`app/src/app.css`, `--line-*`).
fn kind_color(kind: LineKind) -> &'static str {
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
type DrawnLine = ([f64; 3], [f64; 3], &'static str, bool, f64);

/// The line kind of a DACAD line code, for its colour.
fn code_kind(code: &str) -> Option<LineKind> {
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

const INK: &str = "#1d1d1f";
const MUTED: &str = "#5c5b5a";
const BRAND: &str = "#a8362c";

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
        &crate::openings::generate_project(project),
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
const LEGEND_SIZE: f64 = 7.0;
const LEGEND_ROW_H: f64 = 9.0;

/// The legend "T Okapy · F Hřebeny · …" of the codes on the sheet, wrapped
/// to the width of the foot beside the area. Names from the caller are
/// untrusted: control characters are dropped and a name is cut at 60
/// characters; at most 64 codes are named.
fn legend_rows(codes: &[(String, f64)], names: &BTreeMap<String, String>) -> Vec<String> {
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
const FOOT_COL_W: f64 = 92.0;
const FOOT_ROW_H: f64 = 13.0;
const FOOT_PER_ROW: usize = 7;

/// Rows the foot needs for `n` line totals (at least one).
fn foot_rows(n: usize) -> usize {
    n.div_ceil(FOOT_PER_ROW).max(1)
}

/// The drawing scale, 1 : n, rounded (1 m = `scale` points; 1 pt = 25.4/72 mm).
fn scale_label(scale: f64) -> String {
    let n = 1000.0 / (scale * 25.4 / 72.0);
    format!("{}", (n / 5.0).round().max(1.0) * 5.0)
}

fn centroid(poly: &[[f64; 2]]) -> Option<[f64; 2]> {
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

/// A text in the PDF's encoding, as it is written and measured. A symbol
/// the fonts lack is spelt out (`≥` as `>=`, `№` as `No.`) and a letter
/// they lack is written without its marks (`ș` as `s`, `ŵ` as `w`), so
/// only what has no such form (CJK, emoji) becomes "?" (audit 2026-11-21
/// HUNTIO-007).
fn ansi(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        let b = win_ansi(c);
        if b != b'?' || c == '?' {
            out.push(b);
        } else if let Some(s) = spelt(c) {
            out.extend(s.chars().map(win_ansi));
        } else if let Some(base) = crate::nfc::base_letter(c) {
            out.push(win_ansi(base));
        } else {
            out.push(b'?');
        }
    }
    out
}

/// The spelling of a symbol users type that the sheet fonts lack, in
/// characters they have.
fn spelt(c: char) -> Option<&'static str> {
    Some(match c {
        '≥' => ">=",
        '≤' => "<=",
        '≠' => "!=",
        '≈' | '∼' => "~",
        '№' => "No.",
        '✓' | '✔' => "OK",
        '✗' | '✘' => "x",
        '→' => "->",
        '←' => "<-",
        '↔' => "<->",
        '−' => "-",
        '∅' | '⌀' => "\u{d8}",
        '′' => "'",
        '″' => "\"",
        '∙' | '⋅' => "\u{b7}",
        'Ω' => "Ohm",
        '\u{a0}' | '\u{2009}' | '\u{202f}' => " ",
        _ => return None,
    })
}

/// The bounding box `[x0, y0, x1, y1]` of some points.
fn bbox(pts: &[[f64; 2]]) -> [f64; 4] {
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

/// A convex quadrilateral on the page.
type Quad = [[f64; 2]; 4];

fn box_quad(b: [f64; 4]) -> Quad {
    [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]]
}

/// The area a text covers on the page, turned with it.
fn text_quad(s: &Shape) -> Option<Quad> {
    let Shape::Text {
        at,
        angle,
        size,
        bold,
        anchor,
        text,
        ..
    } = s
    else {
        return None;
    };
    let w = text_width(&ansi(text), *size, *bold);
    let (x0, x1) = (-w * anchor, w * (1.0 - anchor));
    let (y0, y1) = (-size * 0.8, size * 0.25);
    let r = angle.to_radians();
    let (c, sn) = (r.cos(), r.sin());
    // Page y points down; the text turns counter-clockwise.
    Some(
        [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
            .map(|(x, y)| [at[0] + x * c + y * sn, at[1] - x * sn + y * c]),
    )
}

/// Whether two convex polygons (a segment counts as one) overlap, by the
/// separating axis test; touching is not overlapping.
fn convex_overlap(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
    for poly in [a, b] {
        for i in 0..poly.len() {
            let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
            let axis = [p[1] - q[1], q[0] - p[0]];
            if axis[0].abs() + axis[1].abs() < 1e-12 {
                continue;
            }
            let span = |pts: &[[f64; 2]]| {
                pts.iter()
                    .map(|v| v[0] * axis[0] + v[1] * axis[1])
                    .fold((f64::MAX, f64::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)))
            };
            let ((a0, a1), (b0, b1)) = (span(a), span(b));
            if a1 <= b0 + 1e-9 || b1 <= a0 + 1e-9 {
                return false;
            }
        }
    }
    true
}

/// The cost of a label covering another label (or a window or chimney):
/// more than any number of lines it may cross.
const TEXT_COST: usize = 1000;

/// What a label must keep clear of: the texts already on the sheet and
/// the boxes no label may enter (as quads), and its lines (as segments),
/// in page points. They are kept in a grid of page cells so a label is
/// only tested against what lies near it: a 500-wall roof has thousands of
/// lines and labels, and testing every candidate spot of every label
/// against all of them took minutes (audit HUNTC-001). The grid only
/// skips obstacles whose bounding box is clear of the label's, which can
/// never overlap it, so the sheet is the same as without it.
struct Obstacles {
    quads: Vec<Quad>,
    segments: Vec<[[f64; 2]; 2]>,
    /// Obstacle numbers by grid cell: `2 * i` is quad `i`, `2 * i + 1`
    /// segment `i`.
    cells: std::collections::HashMap<(i64, i64), Vec<usize>>,
    /// Obstacles too large or not finite for the grid: always tested.
    everywhere: Vec<usize>,
    /// Bounding boxes of the quads and of the segments.
    quad_boxes: Vec<[f64; 4]>,
    segment_boxes: Vec<[f64; 4]>,
}

/// The side of a grid cell, page points.
const CELL: f64 = 24.0;
/// The most cells one obstacle is entered in (an A4 page is about 35 x 25).
const MAX_CELLS: i64 = 4096;

impl Obstacles {
    fn of(shapes: &[Shape]) -> Self {
        let mut o = Obstacles {
            quads: Vec::new(),
            segments: Vec::new(),
            cells: Default::default(),
            everywhere: Vec::new(),
            quad_boxes: Vec::new(),
            segment_boxes: Vec::new(),
        };
        for s in shapes {
            match s {
                Shape::Line { a, b, .. } => o.add_segment([*a, *b]),
                Shape::Text { .. } => {
                    if let Some(q) = text_quad(s) {
                        o.add_quad(q);
                    }
                }
            }
        }
        o
    }

    /// The cells a bounding box covers, `None` when it is too large or not
    /// finite.
    fn cell_range(b: [f64; 4]) -> Option<(i64, i64, i64, i64)> {
        if !b.iter().all(|v| v.is_finite() && v.abs() < 1e9) {
            return None;
        }
        // Widened a little: a box touching a cell edge is in both cells.
        let c = |v: f64| (v / CELL).floor() as i64;
        let (x0, y0, x1, y1) = (
            c(b[0] - 1e-6),
            c(b[1] - 1e-6),
            c(b[2] + 1e-6),
            c(b[3] + 1e-6),
        );
        ((x1 - x0 + 1).saturating_mul(y1 - y0 + 1) <= MAX_CELLS).then_some((x0, y0, x1, y1))
    }

    fn enter(&mut self, id: usize, b: [f64; 4]) {
        match Self::cell_range(b) {
            Some((x0, y0, x1, y1)) => {
                for x in x0..=x1 {
                    for y in y0..=y1 {
                        self.cells.entry((x, y)).or_default().push(id);
                    }
                }
            }
            None => self.everywhere.push(id),
        }
    }

    fn add_quad(&mut self, q: Quad) {
        let id = 2 * self.quads.len();
        self.quads.push(q);
        self.quad_boxes.push(bbox(&q));
        self.enter(id, bbox(&q));
    }

    fn add_segment(&mut self, s: [[f64; 2]; 2]) {
        let id = 2 * self.segments.len() + 1;
        self.segments.push(s);
        self.segment_boxes.push(bbox(&s));
        self.enter(id, bbox(&s));
    }

    /// Calls `f` with the obstacles whose cells meet the bounding box `b`
    /// (some more than once) until it returns true; whether one did.
    fn any_near(&self, b: [f64; 4], mut f: impl FnMut(usize) -> bool) -> bool {
        if self.everywhere.iter().any(|&id| f(id)) {
            return true;
        }
        match Self::cell_range(b) {
            Some((x0, y0, x1, y1)) => (x0..=x1).any(|x| {
                (y0..=y1).any(|y| {
                    self.cells
                        .get(&(x, y))
                        .is_some_and(|v| v.iter().any(|&id| f(id)))
                })
            }),
            // A label beyond the grid: test everything, as before.
            None => (0..self.quads.len())
                .map(|i| 2 * i)
                .chain((0..self.segments.len()).map(|i| 2 * i + 1))
                .any(f),
        }
    }

    /// Whether obstacle `id` overlaps `q` (with bounding box `qb`).
    fn overlaps(&self, id: usize, q: &Quad, qb: &[f64; 4]) -> bool {
        let ob = if id.is_multiple_of(2) {
            &self.quad_boxes[id / 2]
        } else {
            &self.segment_boxes[id / 2]
        };
        if ob[2] < qb[0] - 1e-6
            || qb[2] < ob[0] - 1e-6
            || ob[3] < qb[1] - 1e-6
            || qb[3] < ob[1] - 1e-6
        {
            return false;
        }
        if id.is_multiple_of(2) {
            convex_overlap(&self.quads[id / 2], q)
        } else {
            convex_overlap(&self.segments[id / 2], q)
        }
    }

    /// How badly a text would collide: another text counts more than a
    /// line, so a crowded label at least stays readable.
    fn cost(&self, s: &Shape) -> usize {
        let Some(q) = text_quad(s) else { return 0 };
        let qb = bbox(&q);
        let mut hit = Vec::new();
        self.any_near(qb, |id| {
            if self.overlaps(id, &q, &qb) {
                hit.push(id);
            }
            false
        });
        hit.sort_unstable();
        hit.dedup();
        hit.iter()
            .map(|id| if id.is_multiple_of(2) { TEXT_COST } else { 1 })
            .sum()
    }

    fn free(&self, texts: &[Shape]) -> bool {
        texts.iter().all(|s| {
            text_quad(s).is_none_or(|q| {
                let qb = bbox(&q);
                !self.any_near(qb, |id| self.overlaps(id, &q, &qb))
            })
        })
    }

    /// Draws the text and keeps later labels off it.
    fn put(&mut self, shapes: &mut Vec<Shape>, s: Shape) {
        if let Some(q) = text_quad(&s) {
            self.add_quad(q);
        }
        shapes.push(s);
    }
}
/// Whether `p` lies inside the polygon (page points).
fn inside_page(poly: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut odd = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        {
            odd = !odd;
        }
    }
    odd
}

/// The point inside `poly` nearest to `c` (on a 3 pt grid) where `free`
/// holds; `None` when there is none.
fn free_spot(poly: &[[f64; 2]], c: [f64; 2], free: impl Fn([f64; 2]) -> bool) -> Option<[f64; 2]> {
    if inside_page(poly, c) && free(c) {
        return Some(c);
    }
    let b = poly
        .iter()
        .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| {
            [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ]
        });
    if !(b[2] - b[0]).is_finite() || !(b[3] - b[1]).is_finite() {
        return None;
    }
    const STEP: f64 = 3.0;
    let (nx, ny) = (
        ((b[2] - b[0]) / STEP) as usize,
        ((b[3] - b[1]) / STEP) as usize,
    );
    // A page is about 280 × 200 steps; bounded either way.
    if nx.saturating_mul(ny) > 200_000 {
        return None;
    }
    let mut pts: Vec<[f64; 2]> = (0..=nx)
        .flat_map(|i| (0..=ny).map(move |j| [b[0] + i as f64 * STEP, b[1] + j as f64 * STEP]))
        .filter(|p| inside_page(poly, *p))
        .collect();
    let d2 = |p: &[f64; 2]| (p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2);
    pts.sort_by(|a, b| d2(a).total_cmp(&d2(b)));
    pts.into_iter().find(|p| free(*p))
}

fn esc_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The sheet as an SVG document (A4 landscape, white paper).
pub fn sheet_svg(shapes: &[Shape]) -> String {
    let f = |v: f64| format!("{:.2}", v);
    let mut s = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}pt\" height=\"{h}pt\" viewBox=\"0 0 {w} {h}\">\n<rect width=\"{w}\" height=\"{h}\" fill=\"#ffffff\"/>\n<g font-family=\"Helvetica, Arial, sans-serif\" stroke-linecap=\"round\">\n",
        w = f(PAGE_W),
        h = f(PAGE_H)
    );
    for sh in shapes {
        match sh {
            Shape::Line {
                a,
                b,
                color,
                width,
                dashed,
            } => {
                let dash = if *dashed {
                    " stroke-dasharray=\"3 2\""
                } else {
                    ""
                };
                let _ = writeln!(
                    s,
                    "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{color}\" stroke-width=\"{}\"{dash}/>",
                    f(a[0]),
                    f(a[1]),
                    f(b[0]),
                    f(b[1]),
                    f(*width)
                );
            }
            Shape::Text {
                at,
                angle,
                size,
                color,
                bold,
                anchor,
                text,
            } => {
                let anchor = if *anchor < 0.25 {
                    "start"
                } else if *anchor > 0.75 {
                    "end"
                } else {
                    "middle"
                };
                let weight = if *bold { " font-weight=\"bold\"" } else { "" };
                let rot = if angle.abs() > 1e-6 {
                    format!(
                        " transform=\"rotate({} {} {})\"",
                        f(-angle),
                        f(at[0]),
                        f(at[1])
                    )
                } else {
                    String::new()
                };
                let _ = writeln!(
                    s,
                    "<text x=\"{}\" y=\"{}\" font-size=\"{}\" fill=\"{color}\" text-anchor=\"{anchor}\"{weight}{rot}>{}</text>",
                    f(at[0]),
                    f(at[1]),
                    f(*size),
                    esc_xml(text)
                );
            }
        }
    }
    s + "</g>\n</svg>\n"
}

/// Helvetica glyph widths (Adobe AFM, 1/1000 em) for ASCII 32-126.
const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

/// Letters of Czech, Slovak, Polish and Hungarian names that WinAnsi lacks:
/// the character, the plain letter it is measured as and its Adobe glyph
/// name. The PDF fonts carry them in codes 1.. through `/Differences`, so
/// "Dvořák" prints with its háček (MATH2-004).
const EXTRA_LETTERS: [(char, u8, &str); 31] = [
    ('č', b'c', "ccaron"),
    ('Č', b'C', "Ccaron"),
    ('ď', b'd', "dcaron"),
    ('Ď', b'D', "Dcaron"),
    ('ě', b'e', "ecaron"),
    ('Ě', b'E', "Ecaron"),
    ('ľ', b'l', "lcaron"),
    ('Ľ', b'L', "Lcaron"),
    ('ĺ', b'l', "lacute"),
    ('Ĺ', b'L', "Lacute"),
    ('ň', b'n', "ncaron"),
    ('Ň', b'N', "Ncaron"),
    ('ř', b'r', "rcaron"),
    ('Ř', b'R', "Rcaron"),
    ('ť', b't', "tcaron"),
    ('Ť', b'T', "Tcaron"),
    ('ů', b'u', "uring"),
    ('Ů', b'U', "Uring"),
    ('ŕ', b'r', "racute"),
    ('Ŕ', b'R', "Racute"),
    ('ő', b'o', "ohungarumlaut"),
    ('Ő', b'O', "Ohungarumlaut"),
    ('ű', b'u', "uhungarumlaut"),
    ('Ű', b'U', "Uhungarumlaut"),
    ('ć', b'c', "cacute"),
    ('Ć', b'C', "Cacute"),
    ('ę', b'e', "eogonek"),
    ('Ę', b'E', "Eogonek"),
    ('ą', b'a', "aogonek"),
    ('Ą', b'A', "Aogonek"),
    ('ł', b'l', "lslash"),
];

/// A character in PDF's WinAnsiEncoding (cp1252) or, for the letters in
/// [`EXTRA_LETTERS`], its code 1.. in the fonts' `/Differences`; anything
/// else as "?".
fn win_ansi(c: char) -> u8 {
    let u = c as u32;
    if (0x20..0x7f).contains(&u) || (0xa0..=0xff).contains(&u) {
        return u as u8;
    }
    if let Some(i) = EXTRA_LETTERS.iter().position(|e| e.0 == c) {
        return i as u8 + 1;
    }
    match c {
        '€' => 0x80,
        '‚' => 0x82,
        'ƒ' => 0x83,
        '„' => 0x84,
        '…' => 0x85,
        '†' => 0x86,
        '‡' => 0x87,
        'ˆ' => 0x88,
        '‰' => 0x89,
        'Š' => 0x8a,
        '‹' => 0x8b,
        'Œ' => 0x8c,
        'Ž' => 0x8e,
        '‘' => 0x91,
        '’' => 0x92,
        '“' => 0x93,
        '”' => 0x94,
        '•' => 0x95,
        '–' => 0x96,
        '—' => 0x97,
        '˜' => 0x98,
        '™' => 0x99,
        'š' => 0x9a,
        '›' => 0x9b,
        'œ' => 0x9c,
        'ž' => 0x9e,
        'Ÿ' => 0x9f,
        '·' => 0xb7,
        'Σ' => b'S',
        // Letters of other languages without a code of their own: the plain letter.
        'ń' => b'n',
        'Ń' => b'N',
        'ś' => b's',
        'Ś' => b'S',
        'ź' | 'ż' => b'z',
        'Ź' | 'Ż' => b'Z',
        'Ł' => b'L',
        _ => b'?',
    }
}

/// The `/Differences` of the sheet fonts: codes 1.. take the glyphs of
/// [`EXTRA_LETTERS`].
fn pdf_differences() -> String {
    let names: Vec<String> = EXTRA_LETTERS.iter().map(|e| format!("/{}", e.2)).collect();
    format!("[1 {}]", names.join(" "))
}

/// The plain ASCII form of a PDF text (for the document title, which the
/// PDF info dictionary keeps in a literal string).
fn ascii_fold(text: &str) -> String {
    text.chars()
        .filter_map(|c| match EXTRA_LETTERS.iter().find(|e| e.0 == c) {
            Some(e) => Some(char::from(e.1)),
            None => Some(win_ansi(c))
                .filter(|b| (32..=126).contains(b) && !matches!(b, b'(' | b')' | b'\\'))
                .map(char::from),
        })
        .collect()
}

fn text_width(text: &[u8], size: f64, bold: bool) -> f64 {
    let w: f64 = text
        .iter()
        .map(|&b| match b {
            32..=126 => f64::from(HELVETICA[usize::from(b - 32)]),
            // The accented letters measure as their plain letter.
            1..=31 => f64::from(HELVETICA[usize::from(EXTRA_LETTERS[usize::from(b) - 1].1 - 32)]),
            0x91 | 0x92 => 222.0,
            0x93 | 0x94 => 333.0,
            0x95 => 350.0,
            0xb2 => 333.0,
            0xb0 => 400.0,
            0xb7 => 278.0,
            _ => 556.0,
        })
        .sum();
    w * size / 1000.0 * if bold { 1.05 } else { 1.0 }
}

fn rgb(hex: &str) -> String {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    let c = |s: u32| format!("{:.3}", f64::from((v >> s) & 0xff) / 255.0);
    format!("{} {} {}", c(16), c(8), c(0))
}

/// The sheet as a one-page PDF (vector, Helvetica; no fonts embedded).
pub fn sheet_pdf(shapes: &[Shape], title: &str) -> Vec<u8> {
    let f = |v: f64| format!("{:.2}", v);
    let mut c = String::new();
    for sh in shapes {
        match sh {
            Shape::Line {
                a,
                b,
                color,
                width,
                dashed,
            } => {
                let dash = if *dashed { "[3 2] 0 d" } else { "[] 0 d" };
                let _ = writeln!(
                    c,
                    "{} RG {} w 1 J {dash} {} {} m {} {} l S",
                    rgb(color),
                    f(*width),
                    f(a[0]),
                    f(PAGE_H - a[1]),
                    f(b[0]),
                    f(PAGE_H - b[1])
                );
            }
            Shape::Text {
                at,
                angle,
                size,
                color,
                bold,
                anchor,
                text,
            } => {
                let bytes = ansi(text);
                let w = text_width(&bytes, *size, *bold) * anchor;
                let r = angle.to_radians();
                let (cs, sn) = (r.cos(), r.sin());
                let (x, y) = (at[0] - w * cs, PAGE_H - at[1] - w * sn);
                let mut lit = String::new();
                for b in bytes {
                    match b {
                        b'(' | b')' | b'\\' => {
                            lit.push('\\');
                            lit.push(b as char);
                        }
                        32..=126 => lit.push(b as char),
                        _ => {
                            let _ = write!(lit, "\\{:03o}", b);
                        }
                    }
                }
                let font = if *bold { "F2" } else { "F1" };
                let _ = writeln!(
                    c,
                    "BT {} rg /{font} {} Tf {:.4} {:.4} {:.4} {:.4} {} {} Tm ({lit}) Tj ET",
                    rgb(color),
                    f(*size),
                    cs,
                    sn,
                    -sn,
                    cs,
                    f(x),
                    f(y)
                );
            }
        }
    }
    let title = ascii_fold(title);
    let enc = format!(
        "/Encoding << /Type /Encoding /BaseEncoding /WinAnsiEncoding /Differences {} >>",
        pdf_differences()
    );
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> /Contents 4 0 R >>",
            f(PAGE_W),
            f(PAGE_H)
        ),
        format!("<< /Length {} >>\nstream\n{c}endstream", c.len()),
        format!("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica {enc} >>"),
        format!("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold {enc} >>"),
        format!("<< /Title ({title}) /Producer (Tectora) >>"),
    ];
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    let mut tail = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for o in offsets {
        let _ = writeln!(tail, "{o:010} 00000 n ");
    }
    let _ = write!(
        tail,
        "trailer\n<< /Size {} /Root 1 0 R /Info 7 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    );
    out.extend_from_slice(tail.as_bytes());
    out
}

/// The list and the plan sheet (SVG) of a project from the app or an AI
/// client: the project is checked against the model's limits first and a
/// failing calculation is an error, never a panic.
pub fn checked(project: &Project, opts: &ListOptions) -> Result<(String, String), String> {
    checked_named(project, opts, &BTreeMap::new())
}

/// [`checked`] with the sheet's legend of line names (see [`plan_sheet_named`]).
pub fn checked_named(
    project: &Project,
    opts: &ListOptions,
    names: &BTreeMap<String, String>,
) -> Result<(String, String), String> {
    project.check_limits()?;
    Ok(crate::work::calculate(|| {
        let geos = crate::openings::generate_project(project);
        let info = SheetInfo {
            stamp: opts.stamp.clone(),
            decimals: opts.decimals,
        };
        (
            dacad_list_of(project, &geos, opts),
            sheet_svg(&plan_sheet_named_of(project, &geos, &info, names)),
        )
    })?)
}

/// The plan sheet as a file: `pdf` or `svg` bytes, checked like [`checked`].
pub fn checked_sheet_file(project: &Project, stamp: &str, format: &str) -> Result<Vec<u8>, String> {
    checked_sheet_file_named(project, stamp, format, &BTreeMap::new())
}

/// [`checked_sheet_file`] with the sheet's legend of line names.
pub fn checked_sheet_file_named(
    project: &Project,
    stamp: &str,
    format: &str,
    names: &BTreeMap<String, String>,
) -> Result<Vec<u8>, String> {
    project.check_limits()?;
    let info = SheetInfo {
        stamp: stamp.to_string(),
        decimals: 3,
    };
    match format {
        "pdf" => Ok(crate::work::calculate(|| {
            sheet_pdf(&plan_sheet_named(project, &info, names), &project.name)
        })?),
        "svg" => Ok(crate::work::calculate(|| {
            sheet_svg(&plan_sheet_named(project, &info, names)).into_bytes()
        })?),
        other => Err(format!("unknown plan format `{other}` (pdf or svg)")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_and_letters_the_fonts_lack_are_spelt_not_question_marks() {
        // HUNTIO-007 item 7: "≥ № ș ț ŵ" in a job name printed as "?".
        assert_eq!(ansi("≥ 2° № 5"), b">= 2\xb0 No. 5");
        assert_eq!(ansi("ș ț Ș ŵ ǒ"), b"s t S w o");
        assert_eq!(ansi("∅ 12"), b"\xd8 12");
        assert_eq!(ansi("a?b"), b"a?b");
        // What has no such form stays "?"; the known letters keep their code.
        assert_eq!(ansi("家"), b"?");
        assert_eq!(ansi("ř"), [win_ansi('ř')]);
    }
    use crate::examples::{StandardRoof, standard_roof};

    #[test]
    fn the_label_grid_finds_every_collision_a_full_scan_finds() {
        // HUNTC-001: labels are tested only against obstacles near them;
        // that must never miss one. Lines and texts at every angle and
        // size, some long, some beyond the page, against texts all over.
        let mut seed = 7u64;
        let mut rnd = |lo: f64, hi: f64| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            lo + (hi - lo) * ((seed >> 11) as f64 / (1u64 << 53) as f64)
        };
        let text = |at: [f64; 2], angle: f64, size: f64| Shape::Text {
            at,
            angle,
            size,
            color: INK,
            bold: false,
            anchor: 0.5,
            text: "12,345m".into(),
        };
        let mut shapes = Vec::new();
        for _ in 0..300 {
            let a = [rnd(-50.0, 900.0), rnd(-50.0, 650.0)];
            let len = if rnd(0.0, 1.0) < 0.1 { 800.0 } else { 40.0 };
            let ang = rnd(0.0, std::f64::consts::TAU);
            shapes.push(Shape::Line {
                a,
                b: [a[0] + len * ang.cos(), a[1] + len * ang.sin()],
                color: INK,
                width: 1.0,
                dashed: false,
            });
        }
        for _ in 0..200 {
            shapes.push(text(
                [rnd(0.0, 842.0), rnd(0.0, 595.0)],
                rnd(-90.0, 90.0),
                rnd(6.0, 10.0),
            ));
        }
        shapes.push(text([5e9, 3.0], 0.0, 8.0));
        let o = Obstacles::of(&shapes);
        let full = |q: &Quad| {
            TEXT_COST * o.quads.iter().filter(|x| convex_overlap(*x, q)).count()
                + o.segments.iter().filter(|x| convex_overlap(*x, q)).count()
        };
        let mut hits = 0;
        for k in 0..2000 {
            let at = if k == 0 {
                [5e9, 3.0]
            } else {
                [rnd(-20.0, 860.0), rnd(-20.0, 610.0)]
            };
            let s = text(at, rnd(-90.0, 90.0), rnd(6.0, 10.0));
            let q = text_quad(&s).unwrap();
            let want = full(&q);
            hits += usize::from(want > 0);
            assert_eq!(o.cost(&s), want, "{at:?}");
            assert_eq!(o.free(&[s]), want == 0, "{at:?}");
        }
        assert!(hits > 500, "{hits}");
    }

    #[test]
    fn the_list_alone_is_the_list_of_the_list_and_sheet() {
        let p = dacad_hip();
        let opts = ListOptions::new("hip", "08.11.2026 12:00");
        assert_eq!(
            checked_list(&p, &opts).unwrap(),
            checked(&p, &opts).unwrap().0
        );
        let both = preview(&p, &opts, &BTreeMap::new()).unwrap();
        assert_eq!(both.list, dacad_list(&p, &opts));
        assert_eq!(
            both.svg,
            sheet_svg(&plan_sheet(
                &p,
                &SheetInfo {
                    stamp: opts.stamp.clone(),
                    decimals: 3
                }
            ))
        );
        assert_eq!(both.summary, list_summary(&p, &opts));
    }

    /// The 10 × 8 m hip roof drawn in DACAD under Wine on 2026-11-08:
    /// pitch 30°, eave height 3 m, overhang 0.5 m, tiles, millimetre
    /// precision. Every line below is copied from the list DACAD wrote.
    fn dacad_hip() -> Project {
        let mut p = Project::new("hip");
        p.parts
            .push(standard_roof(StandardRoof::Hip, 10.0, 8.0, 30.0, 3.0, 0.5));
        p
    }

    /// The L-shaped hip roof of a TERRAN job, two 15 m wings 8 m deep:
    /// pitch 38°, eave height 3 m, no overhang, tiles.
    fn terran_l_roof() -> Project {
        let mut p = Project::new("L");
        let mut part = standard_roof(StandardRoof::Hip, 15.0, 8.0, 38.0, 3.0, 0.0);
        let e = part.edges[0].clone();
        part.edges = [
            (0.0, 0.0),
            (15.0, 0.0),
            (15.0, 8.0),
            (8.0, 8.0),
            (8.0, 15.0),
            (0.0, 15.0),
        ]
        .iter()
        .map(|&(x, y)| crate::model::EdgeDef {
            start: crate::geom::Point2::new(x, y),
            ..e.clone()
        })
        .collect();
        p.parts.push(part);
        p
    }

    /// The list TERRAN's DACAD wrote for [`terran_l_roof`] (sent by TERRAN
    /// on 2026-11-08, from the first separator on).
    const TERRAN_L_LIST: &str = "\
------------------------------------------------------------
STREŠNÉ PLOCHY
------------------------------------------------------------
Z1.01 38,00° 55,837m˛ Dĺžka krokvy=5,076m
Z1.02 38,00° 20,304m˛ Dĺžka krokvy=5,076m
Z1.03 38,00° 35,533m˛ Dĺžka krokvy=5,076m
Z1.04 38,00° 35,533m˛ Dĺžka krokvy=5,076m
Z1.05 38,00° 20,304m˛ Dĺžka krokvy=5,076m
Z1.06 38,00° 55,837m˛ Dĺžka krokvy=5,076m
------------------------------------------------------------


------------------------------------------------------------
PLOCHY
------------------------------------------------------------
Stena : 1 180,001m˛
Škridla -  223,347m˛


------------------------------------------------------------
LÍNIE
------------------------------------------------------------
1 Hrebeň - 14,000m
2 Nárožie - 32,313m
3 Úžlabie - 6,463m
6 Odkvap - 60,000m
";

    /// DACAD runs P3c (a roof window) and P3a (the same window and a
    /// chimney), 10 × 8 m hip roof, pitch 35°, eave height 3 m, no
    /// overhang, calculated in DACAD DE.exe under Wine on 2026-11-10 with
    /// its default settings (no measuring norm, centimetres). The rows are
    /// the ones DACAD's list wrote, its section filter left as it is.
    fn dacad_window_roof(chimney: bool) -> Project {
        use crate::geom::Point2;
        let mut p = Project::new("w");
        p.parts
            .push(standard_roof(StandardRoof::Hip, 10.0, 8.0, 35.0, 3.0, 0.0));
        p.windows.push(crate::model::RoofWindow {
            x: 4.5,
            y: 0.8,
            width: 0.78,
            height: 1.18,
        });
        if chimney {
            p.chimneys.push(crate::model::Chimney {
                corners: vec![
                    Point2::new(5.0, 1.5),
                    Point2::new(5.8, 1.5),
                    Point2::new(5.8, 2.3),
                    Point2::new(5.0, 2.3),
                ],
                height: 9.0,
            });
        }
        p
    }

    fn cm(title: &str) -> ListOptions {
        ListOptions {
            decimals: 2,
            ..ListOptions::new(title, "10.11.2026 09:47")
        }
    }

    #[test]
    fn a_roof_window_is_listed_and_deducted_as_dacad_lists_it() {
        let text = dacad_list(&dacad_window_roof(false), &cm("w"));
        let rows: Vec<&str> = text.lines().collect();
        let at = |row: &str| {
            rows.iter()
                .position(|r| *r == row)
                .unwrap_or_else(|| panic!("no row {row:?} in\n{text}"))
        };
        // The window section comes before the faces.
        assert!(at("STREŠNÉ OKNÁ") < at("STREŠNÉ PLOCHY"), "{text}");
        let w = at(" Fenster1.01/1   Breite = 0,78m   Höhe = 1,18m   Material = žiadny Materiál");
        assert_eq!(rows[w - 1], DASHES);
        let f = at("Z1.01 35,00° 29,30m\u{2db} Dĺžka krokvy=4,88m");
        assert_eq!(
            rows[f + 1],
            "Z1.01/1 35,00° -0,92m\u{2db} Dĺžka krokvy=4,88m",
            "{text}"
        );
        at("Škridla -  96,74m\u{2db}");
        // DACAD's default settings measure to no norm: no gross "-Norm"
        // row for the price sheet to pick up instead.
        assert!(!text.contains("-Norm"), "{text}");
        // The price sheet's face rows add up to the tiled area.
        let sum: f64 = sheet(&text).faces.iter().map(|f| f.1).sum();
        assert!((sum - 96.74).abs() < 0.015, "{sum}\n{text}");
    }

    #[test]
    fn a_chimney_and_a_window_on_one_face_are_numbered_as_dacad_numbers_them() {
        let text = dacad_list(&dacad_window_roof(true), &cm("w"));
        let want = "\
Z1.01 35,00° 29,30m\u{2db} Dĺžka krokvy=4,88m
Z1.01:1 35,00° -0,78m\u{2db} Dĺžka krokvy=0,98m
Z1.01/2 35,00° -0,92m\u{2db} Dĺžka krokvy=4,88m
Z1.02 35,00° 19,53m\u{2db} Dĺžka krokvy=4,88m
";
        assert!(text.contains(want), "{text}");
        assert!(
            text.contains(
                "\n Fenster1.01/1   Breite = 0,78m   Höhe = 1,18m   Material = žiadny Materiál\n"
            ),
            "{text}"
        );
        assert!(text.contains("\nŠkridla -  95,96m\u{2db}\n"), "{text}");
    }

    fn texts(shapes: &[Shape]) -> Vec<&str> {
        shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_plan_sheet_shows_windows_and_chimneys_as_dacads_plan_does() {
        // DACAD's plan of P3a: the face 29,30m², the window -0,92m², the
        // chimney -0,78m²; the other faces 19,53m² and 29,30m².
        let p = dacad_window_roof(true);
        let info = SheetInfo {
            stamp: String::new(),
            decimals: 2,
        };
        let shapes = plan_sheet(&p, &info);
        let t = texts(&shapes);
        for want in ["-0,92m²", "-0,78m²", "19,53m²"] {
            assert!(t.contains(&want), "{want} not in {t:?}");
        }
        assert_eq!(t.iter().filter(|x| **x == "29,30m²").count(), 2, "{t:?}");
        // Faces less cut-outs give the total at the foot.
        assert!(t.contains(&"A = 95,96 m²"), "{t:?}");
        let window_lines = shapes
            .iter()
            .filter(|s| matches!(s, Shape::Line { color, .. } if *color == BRAND))
            .count();
        assert_eq!(window_lines, 4);
        // In plan the window is 0.78 m wide along the eave and
        // 1.18 m × cos 35° deep.
        let o =
            crate::openings::window_outline(&crate::openings::generate_project(&p), &p.windows[0]);
        // The core's faces are float32.
        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
        assert!(near(o[1].x - o[0].x, 0.78) && near(o[1].y, o[0].y), "{o:?}");
        assert!(
            near(o[3].y - o[0].y, 1.18 * 35f64.to_radians().cos()),
            "{o:?}"
        );
    }

    /// Every label on the sheet keeps clear of every line and every other
    /// label.
    fn assert_labels_clear(shapes: &[Shape]) {
        let lines: Vec<[[f64; 2]; 2]> = shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Line { a, b, .. } => Some([*a, *b]),
                _ => None,
            })
            .collect();
        let texts: Vec<(&str, Quad)> = shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Text { text, .. } => Some((text.as_str(), text_quad(s)?)),
                _ => None,
            })
            .collect();
        for (i, (t, q)) in texts.iter().enumerate() {
            for l in &lines {
                assert!(!convex_overlap(l, q), "{t} on the line {l:?}");
            }
            for (u, r) in texts.iter().skip(i + 1) {
                assert!(!convex_overlap(q, r), "{t} over {u}");
            }
        }
    }

    #[test]
    fn labels_keep_clear_of_lines_windows_chimneys_and_each_other() {
        // The window of P3a sits right under the middle of its face.
        let info = SheetInfo {
            stamp: String::new(),
            decimals: 2,
        };
        let p = dacad_window_roof(true);
        let shapes = plan_sheet(&p, &info);
        assert_labels_clear(&shapes);
        // The face label is not inside the window either.
        let window: Vec<[f64; 2]> = shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Line { a, color, .. } if *color == BRAND => Some(*a),
                _ => None,
            })
            .collect();
        let wq = box_quad(bbox(&window));
        for s in &shapes {
            if let Shape::Text { text, .. } = s
                && (text.ends_with('°') || text.ends_with("m²") && !text.starts_with('-'))
            {
                assert!(
                    !convex_overlap(&text_quad(s).unwrap(), &wq),
                    "{text} in the window"
                );
            }
        }
        // A window on the hip and one under a face label, as the user
        // drew them: the hip's length moves off the window.
        let mut p = dacad_window_roof(true);
        let mut w = p.windows[0].clone();
        w.x = 2.0;
        w.y = 1.0;
        w.width = 1.2;
        w.height = 1.6;
        p.windows.push(w);
        let mut w = p.windows[0].clone();
        w.x = 1.0;
        w.y = 3.6;
        p.windows.push(w);
        assert_labels_clear(&plan_sheet(&p, &info));
    }

    #[test]
    fn the_plan_sheet_draws_hand_drawn_faces_and_lines() {
        use crate::geom::Point2;
        use crate::model::{ManualFace, ManualLine};
        let mut p = dacad_window_roof(false);
        p.manual_faces.push(ManualFace {
            points: vec![
                Point2::new(12.0, 0.0),
                Point2::new(14.0, 0.0),
                Point2::new(14.0, 3.0),
                Point2::new(12.0, 3.0),
            ],
            pitch_deg: 0.0,
            label: String::new(),
        });
        p.manual_lines.push(ManualLine {
            a: [12.0, 4.0, 0.0],
            b: [16.0, 4.0, 0.0],
            code: "M".into(),
            length: None,
            label: String::new(),
        });
        let info = SheetInfo {
            stamp: String::new(),
            decimals: 2,
        };
        let shapes = plan_sheet(&p, &info);
        let t = texts(&shapes);
        assert!(t.contains(&"6,00m²") && t.contains(&"4,00m"), "{t:?}");
        // A dimension line does not count: drawn dashed.
        assert!(
            shapes
                .iter()
                .any(|s| matches!(s, Shape::Line { dashed: true, color, .. } if *color == MUTED))
        );
    }

    #[test]
    fn the_list_is_terrans_dacad_list() {
        let text = dacad_list(&terran_l_roof(), &ListOptions::new("L", "08.11.2026 16:26"));
        let head = format!("L{}08.11.2026 16:26\n\n", " ".repeat(43));
        assert_eq!(text, format!("{head}{TERRAN_L_LIST}"));
    }

    /// What TERRAN's price sheet (`__VYPOCTY_<date> CZ.xls`, sheet DATA)
    /// reads from a list pasted at DH69: its per-row formulas, with Excel's
    /// 1-based character positions. Face areas by row (only rows 73-115
    /// count), line totals by word (`MID(DH, FIND(" ")+1, FIND("-")-4)`, the
    /// value `MID(DH, FIND("-")+2, LEN(DH)-FIND("-")-2)`), the tile total
    /// by its first word.
    struct Sheet {
        faces: Vec<(usize, f64)>,
        lines: Vec<(String, f64)>,
        /// Line totals by leading code (`LEFT(DH, FIND(" ")-1)`, the
        /// abutments 91-93 in cell AD68).
        codes: Vec<(String, f64)>,
        tiles: Option<String>,
    }

    fn sheet(list: &str) -> Sheet {
        let num = |t: &str| t.trim().replace(',', ".").parse::<f64>().ok();
        let mut out = Sheet {
            faces: Vec::new(),
            lines: Vec::new(),
            codes: Vec::new(),
            tiles: None,
        };
        for (i, row) in list.split('\n').enumerate() {
            let c: Vec<char> = row.chars().collect();
            let find = |pat: &str| row.find(pat).map(|b| row[..b].chars().count() + 1);
            let mid =
                |start: usize, n: usize| -> String { c.iter().skip(start - 1).take(n).collect() };
            if let (Some(deg), Some(m2)) = (find("°"), find("m\u{2db}"))
                && !row.starts_with(['k', 'K'])
                && m2 > deg + 2
                && let Some(a) = num(&mid(deg + 2, m2 - deg - 2))
            {
                out.faces.push((69 + i, a));
            }
            if let (Some(sp), Some(dash)) = (find(" "), find("-"))
                && dash >= 4
                && !row.starts_with('-')
                && let Some(v) = num(&mid(dash + 2, c.len().saturating_sub(dash + 2)))
            {
                out.lines.push((mid(sp + 1, dash - 4), v));
                out.codes.push((mid(1, sp - 1), v));
            }
            if row.starts_with('Š') {
                out.tiles = find("-").map(|d| mid(1, d - 2));
            }
        }
        out
    }

    #[test]
    fn the_price_sheet_reads_every_face_and_total() {
        let text = dacad_list(&terran_l_roof(), &ListOptions::new("L", "08.11.2026 16:26"));
        let s = sheet(&text);
        assert_eq!(s.faces.len(), 6, "{text}");
        assert!(
            s.faces.iter().all(|(row, _)| (73..=115).contains(row)),
            "{:?}",
            s.faces
        );
        let sum: f64 = s.faces.iter().map(|f| f.1).sum();
        assert!((sum - 223.348).abs() < 1e-9, "{sum}");
        for (word, v) in [
            ("Hrebeň", 14.0),
            ("Nárožie", 32.313),
            ("Úžlabie", 6.463),
            ("Odkvap", 60.0),
        ] {
            let got = s.lines.iter().find(|(w, _)| w == word).map(|l| l.1);
            assert_eq!(got, Some(v), "{word} in {:?}", s.lines);
        }
        assert_eq!(s.tiles.as_deref(), Some("Škridla"));
    }

    /// Every kind of roof the editor makes: the standard roofs and the L, T
    /// and U buildings, each as it is and with a dormer, a chimney, a roof
    /// window, a hand-drawn face, a clad gable and sheet metal on one wall;
    /// two buildings side by side; a flat roof.
    fn every_kind_of_roof() -> Vec<(String, Project)> {
        use crate::edit::dormers::{DORMER_KINDS, build_dormer, default_params};
        use crate::geom::Point2;
        let mut out = Vec::new();
        for (k, ex) in crate::examples::EXAMPLES.iter().enumerate() {
            let base = ex.project();
            let pts: Vec<Point2> = base.parts.iter().flat_map(|p| p.outline()).collect();
            let (x0, y0) = pts
                .iter()
                .fold((f64::MAX, f64::MAX), |a, p| (a.0.min(p.x), a.1.min(p.y)));
            let x1 = pts.iter().fold(f64::MIN, |a, p| a.max(p.x));
            let eave = base.parts[0].edges[0].eave_height;
            let mid = x0 + (x1 - x0) * 0.4;
            out.push((ex.id.to_string(), base.clone()));

            let mut p = base.clone();
            let kind = DORMER_KINDS[k % DORMER_KINDS.len()];
            // Front 1.2 m inside the first wall, its eave 1 m above the roof
            // there, as the editor places it.
            let host = eave + 1.2 * base.parts[0].edges[0].pitch_deg.to_radians().tan();
            let at = (host * 100.0).round() / 100.0 + 1.0;
            p.dormers.push(build_dormer(&default_params(
                kind,
                Point2::new(mid, y0 + 1.2),
                0.0,
                at,
            )));
            out.push((format!("{} + dormer {kind:?}", ex.id), p));

            let mut p = base.clone();
            let (cx, cy) = (mid, y0 + 2.0);
            p.chimneys.push(crate::model::Chimney {
                corners: vec![
                    Point2::new(cx, cy),
                    Point2::new(cx + 0.6, cy),
                    Point2::new(cx + 0.6, cy + 0.6),
                    Point2::new(cx, cy + 0.6),
                ],
                height: eave + 4.0,
            });
            p.windows.push(crate::model::RoofWindow {
                x: mid + 1.5,
                y: y0 + 1.5,
                width: 0.78,
                height: 1.18,
            });
            out.push((format!("{} + chimney + window", ex.id), p));

            let mut p = base.clone();
            for e in p.parts[0].edges.iter_mut() {
                if e.pitch_deg >= crate::model::GABLE_PITCH_DEG {
                    e.clad = true;
                }
            }
            p.parts[0].edges[0].material = 2;
            p.manual_faces.push(crate::model::ManualFace {
                points: vec![
                    Point2::new(0.0, 0.0),
                    Point2::new(2.0, 0.0),
                    Point2::new(2.0, 1.0),
                ],
                pitch_deg: 15.0,
                label: String::new(),
            });
            out.push((format!("{} + clad gables, metal, manual face", ex.id), p));
        }
        let mut two = terran_l_roof();
        two.parts.push(standard_roof(
            StandardRoof::Gable,
            10.0,
            8.0,
            38.0,
            3.0,
            0.0,
        ));
        for e in two.parts[1].edges.iter_mut() {
            e.start.x += 15.0;
        }
        out.push(("two buildings".into(), two));
        let mut flat = dacad_hip();
        flat.flat_roof = true;
        out.push(("flat roof".into(), flat));
        out
    }

    /// Whether a list row has one of the shapes DACAD's list has.
    fn known_row(row: &str) -> bool {
        let number = |t: &str| {
            let t = t.strip_prefix('-').unwrap_or(t);
            let (a, b) = t.split_once(',').unwrap_or(("", ""));
            !a.is_empty()
                && a.chars().all(|c| c.is_ascii_digit())
                && b.len() == 3
                && b.chars().all(|c| c.is_ascii_digit())
        };
        let m2 = |t: &str| t.strip_suffix("m\u{2db}").is_some_and(number);
        let m = |t: &str| t.strip_suffix('m').is_some_and(number);
        if row.is_empty()
            || row == DASHES
            || ["STREŠNÉ OKNÁ", "STREŠNÉ PLOCHY", "PLOCHY", "LÍNIE"].contains(&row)
        {
            return true;
        }
        if let Some(rest) = row.strip_prefix(" Fenster") {
            // " Fenster1.01/1   Breite = 0,780m   Höhe = 1,180m   Material = žiadny Materiál"
            let f: Vec<&str> = rest.split("   ").collect();
            return f.len() == 4
                && f[0].starts_with(|c: char| c.is_ascii_digit())
                && f[1].strip_prefix("Breite = ").is_some_and(m)
                && f[2].strip_prefix("Höhe = ").is_some_and(m)
                && f[3] == "Material = žiadny Materiál";
        }
        let w: Vec<&str> = row.split(' ').collect();
        if row.starts_with('Z') && row[1..].starts_with(|c: char| c.is_ascii_digit()) {
            // Z1.01 38,00° 55,837m˛ [Dĺžka krokvy=5,076m] or Z1.01:1 38,00° -1,000m˛
            let pitch = w.get(1).and_then(|p| p.strip_suffix('°')).is_some_and(|p| {
                let (a, b) = p.split_once(',').unwrap_or(("", ""));
                !a.is_empty() && b.len() == 2
            });
            let rafter = match w.get(3) {
                None => true,
                Some(r) => {
                    w.len() == 5 && *r == "Dĺžka" && w[4].strip_prefix("krokvy=").is_some_and(m)
                }
            };
            return pitch && w.len() >= 3 && m2(w[2]) && rafter;
        }
        if let Some(rest) = row.strip_prefix("   Dach-Nummer ") {
            return rest.split_once(": normal: S=").is_some_and(|(_, a)| m2(a));
        }
        if let Some(rest) = row.strip_prefix("Stena : 1 ") {
            return m2(rest);
        }
        let last = w.last().copied().unwrap_or("");
        m2(last) || (row.contains(" - ") && m(last))
    }

    #[test]
    fn every_kind_of_roof_exports_a_list_the_price_sheet_reads() {
        for (name, p) in every_kind_of_roof() {
            let text = dacad_list(&p, &ListOptions::new(&name, "08.11.2026 20:30"));
            for row in text.lines().skip(1) {
                assert!(known_row(row), "{name}: row {row:?} in\n{text}");
            }
            let s = sheet(&text);
            let geos = crate::openings::generate_project(&p);
            let shown = |a: f64| a >= 0.0005;
            let n_faces = geos
                .iter()
                .map(|g| {
                    g.faces
                        .iter()
                        .filter(|f| shown(f.area + f.deducted))
                        .count()
                        + g.clad_faces.iter().filter(|f| shown(f.area)).count()
                })
                .sum::<usize>()
                + p.manual_faces
                    .iter()
                    .filter(|f| f.pitch_counts() && shown(f.area()))
                    .count();
            // One sheet row per face with an area (deductions read as 0),
            // all in reach.
            let faces: Vec<_> = s.faces.iter().filter(|f| f.1 > 0.0).collect();
            assert_eq!(faces.len(), n_faces, "{name}:\n{text}");
            if n_faces <= 41 {
                assert!(
                    faces.iter().all(|f| (73..=115).contains(&f.0)),
                    "{name}:\n{text}"
                );
            }
            // Line totals as the sheet looks them up, against the quantities.
            let totals = crate::quantities::dacad_line_totals(&p);
            for (code, word) in [
                ("F", "Hrebeň"),
                ("G", "Nárožie"),
                ("K", "Úžlabie"),
                ("OL", "Krajné ľavé"),
                ("OR", "Krajné pravé"),
                ("T", "Odkvap"),
                ("P", "Pult"),
            ] {
                let want = totals.get(code).copied().unwrap_or(0.0);
                let got = s.lines.iter().find(|(w, _)| w == word).map_or(0.0, |l| l.1);
                assert!(
                    (got - want).abs() < 0.011,
                    "{name}: {word} {got} vs {want}\n{text}"
                );
            }
            for (code, sheet_code) in [("WV", "91"), ("WS", "92"), ("WH", "93")] {
                let want = totals.get(code).copied().unwrap_or(0.0);
                let got = s
                    .codes
                    .iter()
                    .find(|(c, _)| c == sheet_code)
                    .map_or(0.0, |l| l.1);
                assert!(
                    (got - want).abs() < 0.011,
                    "{name}: {code} {got} vs {want}\n{text}"
                );
            }
            // The tile area is the net roof area of the tiles.
            let q = crate::quantities::roof_totals(&p);
            let tiles: f64 = q
                .area_by_material
                .iter()
                .filter(|m| m.0 == 1)
                .map(|m| m.1)
                .sum();
            if tiles > 0.0 {
                assert_eq!(s.tiles.as_deref(), Some("Škridla"), "{name}:\n{text}");
                let row = text.lines().find(|r| r.starts_with("Škridla -  ")).unwrap();
                let v: f64 = row["Škridla -  ".len()..]
                    .trim_end_matches("m\u{2db}")
                    .replace(',', ".")
                    .parse()
                    .unwrap();
                assert!(
                    (v - tiles).abs() < 0.011,
                    "{name}: tiles {v} vs {tiles}\n{text}"
                );
            }
        }
    }

    #[test]
    fn the_list_names_every_line_type_as_the_sheet_looks_it_up() {
        // The words of the sheet's VLOOKUPs (cells AD60-AD67).
        let words = [
            "Hrebeň",
            "Nárožie",
            "Úžlabie",
            "Krajné ľavé",
            "Krajné pravé",
            "Odkvap",
            "Pult",
        ];
        for code in ["F", "G", "K", "OL", "OR", "T", "P"] {
            let row = format!("{} 1,000m", line_group(code));
            let s = sheet(&row);
            assert!(
                words.contains(&s.lines[0].0.as_str()),
                "{code}: {:?}",
                s.lines
            );
            assert_eq!(s.lines[0].1, 1.0);
        }
    }

    #[test]
    fn the_list_has_dacads_values_for_a_hip_roof() {
        let text = dacad_list(&dacad_hip(), &ListOptions::new("", "08.11.2026 13:02"));
        let lines: Vec<&str> = text.lines().collect();
        // Head: padded to 60 characters.
        assert_eq!(lines[0].chars().count(), 60, "{:?}", lines[0]);
        assert!(lines[0].ends_with("08.11.2026 13:02"));
        // Every value as DACAD wrote it for this roof.
        for want in [
            "Z1.01 30,00° 33,775m˛ Dĺžka krokvy=5,196m",
            "Z1.02 30,00° 23,383m˛ Dĺžka krokvy=5,196m",
            "Škridla -  114,315m˛",
            "1 Hrebeň - 2,000m",
            "2 Nárožie - 27,495m",
            "6 Odkvap - 40,000m",
        ] {
            assert!(lines.contains(&want), "missing {want:?} in\n{text}");
        }
        // Sections start after two empty lines, like DACAD's "\n\n".
        let i = lines.iter().position(|l| *l == "PLOCHY").unwrap();
        assert_eq!(&lines[i - 3..i], &["", "", DASHES]);
    }

    /// Sheet metal on one face of a gable roof is not tiled: the tiles'
    /// area is the roof area less the sheet-metal face, in the results
    /// (`area_by_material`) and in the list's material rows. DACAD keeps
    /// one area group per material in its list (`Škridla - `, `Plech - `,
    /// … in every `dacad_norms` fixture's `area_groups`), so a face counts
    /// in its own material's group only.
    #[test]
    fn sheet_metal_is_not_counted_as_tiles() {
        let mut p = crate::examples::find("gable").unwrap().project();
        let all_tiles = crate::quantities::roof_totals(&p).roof_area;
        p.parts[0].edges[0].material = 2;
        let geos = crate::openings::generate_project(&p);
        let sheet_face: f64 = geos[0]
            .faces
            .iter()
            .filter(|f| f.edge == 0)
            .map(|f| f.area)
            .sum();
        assert!(sheet_face > 1.0, "{sheet_face}");

        let q = crate::quantities::roof_totals(&p);
        // The roof area stays the whole roof; the split moves the face.
        assert!((q.roof_area - all_tiles).abs() < 1e-9);
        let by = |m: u8| {
            q.area_by_material
                .iter()
                .find(|(k, _)| *k == m)
                .map_or(0.0, |x| x.1)
        };
        assert!(
            (by(2) - sheet_face).abs() < 1e-9,
            "{:?}",
            q.area_by_material
        );
        assert!(
            (by(1) - (all_tiles - sheet_face)).abs() < 1e-9,
            "{:?}",
            q.area_by_material
        );

        let s = list_summary(&p, &ListOptions::new("", "21.11.2026 12:00"));
        let mat = |m: u8| s.materials.iter().find(|x| x.material == m).map(|x| x.area);
        assert!((mat(1).unwrap() - by(1)).abs() < 1e-9, "{:?}", s.materials);
        assert!((mat(2).unwrap() - by(2)).abs() < 1e-9, "{:?}", s.materials);

        // The price sheet reads the tiles' row: it holds the tiles only.
        let text = dacad_list(&p, &ListOptions::new("", "21.11.2026 12:00"));
        assert_eq!(sheet(&text).tiles.as_deref(), Some("Škridla"));
        let row = |name: &str| -> f64 {
            let r = text.lines().find(|r| r.starts_with(name)).unwrap();
            r[name.len()..]
                .trim()
                .trim_end_matches("m\u{2db}")
                .replace(',', ".")
                .parse()
                .unwrap()
        };
        let tiles = row("Škridla - ");
        assert!((row("Plech - ") - by(2)).abs() < 0.001, "{text}");
        assert!((tiles - by(1)).abs() < 0.001, "{tiles} in\n{text}");
    }

    #[test]
    fn the_list_names_verges_left_and_right_for_a_gable_roof() {
        let mut p = Project::new("gable");
        p.parts.push(standard_roof(
            StandardRoof::Gable,
            14.0,
            7.5,
            33.7,
            3.0,
            0.0,
        ));
        let text = dacad_list(&p, &ListOptions::new("gable.tectora", "01.01.2027 08:00"));
        assert!(text.contains("\n4 Krajné ľavé - "), "{text}");
        assert!(text.contains("\n5 Krajné pravé - "), "{text}");
        // Walls with their gable triangles: 2 × 14 × 3 + 2 × 7.5 × 3 + 2 × 9.38.
        assert!(text.contains("\nStena : 1 147,7"), "{text}");
        // Two faces of 14 × 4.507 m.
        assert_eq!(text.matches("33,70° 63,10").count(), 2, "{text}");
    }

    /// A 12 × 8 m gable roof with a 2 m gable dormer on its front face.
    fn gable_with_dormer() -> Project {
        use crate::edit::dormers::{DormerKind, build_dormer, default_params};
        let mut p = Project::new("dormer");
        p.parts.push(standard_roof(
            StandardRoof::Gable,
            12.0,
            8.0,
            40.0,
            3.0,
            0.5,
        ));
        let d = default_params(
            DormerKind::Gable,
            crate::geom::Point2::new(5.0, 1.0),
            0.0,
            5.0,
        );
        p.dormers.push(build_dormer(&d));
        p
    }

    #[test]
    fn the_list_names_dormer_faces_after_the_walls() {
        let p = gable_with_dormer();
        let geos = crate::openings::generate_project(&p);
        assert!(
            geos[0].faces.iter().any(|f| f.edge == usize::MAX),
            "the dormer is cut into the roof"
        );
        // Used to overflow (`edge` of a dormer face is usize::MAX): a panic
        // in debug builds, every dormer face named Z1.00 in release.
        let text = dacad_list(&p, &ListOptions::new("", "08.11.2026 13:02"));
        assert!(!text.contains("Z1.00"), "{text}");
        let names: Vec<&str> = text
            .lines()
            .filter(|l| l.starts_with("Z1."))
            .map(|l| l.split(' ').next().unwrap())
            .collect();
        let mut unique = names.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), names.len(), "{names:?}");
        // Dormer faces are listed as a roof of their own after the parts
        // (`Z<parts+1>.nn`, as the price sheet export names them).
        assert!(text.lines().any(|l| l.starts_with("Z2.01 ")), "{text}");
        // The plan sheet takes the dormer too.
        assert!(!plan_sheet(&p, &SheetInfo::default()).is_empty());
    }

    #[test]
    fn numbers_use_a_decimal_comma_and_no_negative_zero() {
        assert_eq!(num(1.23456, 3), "1,235");
        assert_eq!(num(-0.0001, 2), "0,00");
        assert_eq!(num(-1.5, 1), "-1,5");
    }

    #[test]
    fn utc_stamps_follow_the_calendar() {
        assert_eq!(utc_stamp(0), "01.01.1970 00:00");
        // 2026-11-08 12:44 UTC.
        assert_eq!(utc_stamp(1_794_141_840_000), "08.11.2026 12:44");
        // Leap day.
        assert_eq!(utc_stamp(951_782_400_000), "29.02.2000 00:00");
    }

    #[test]
    fn the_sheet_labels_every_face_with_area_and_pitch() {
        let p = dacad_hip();
        let shapes = plan_sheet(
            &p,
            &SheetInfo {
                stamp: "x".into(),
                decimals: 3,
            },
        );
        let texts: Vec<&str> = shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(texts.iter().filter(|t| **t == "30,00°").count(), 4);
        assert_eq!(texts.iter().filter(|t| **t == "33,775m²").count(), 2);
        assert!(texts.contains(&"6,874m"));
        assert!(texts.contains(&"A = 114,315 m²"));
        let svg = sheet_svg(&shapes);
        assert!(svg.starts_with("<svg") && svg.contains("30,00°"));
        let pdf = sheet_pdf(&shapes, "Střecha (Novák)");
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        // The degree sign in WinAnsi, octal 260.
        assert!(pdf.windows(4).any(|w| w == b"\\260"));
        // The xref offsets point at the objects.
        let at = pdf.windows(9).position(|w| w == b"xref\n0 8\n").unwrap();
        let entry = std::str::from_utf8(&pdf[at + 9 + 20..at + 9 + 30]).unwrap();
        let first: usize = entry.parse().unwrap();
        assert!(pdf[first..].starts_with(b"1 0 obj"));
    }

    #[test]
    fn the_pdf_keeps_czech_letters_and_typographic_quotes() {
        // MATH2-004: háčky were dropped and quotes turned into "?".
        let text = |t: &str| Shape::Text {
            at: [10.0, 10.0],
            angle: 0.0,
            size: 9.0,
            color: "#000000",
            bold: false,
            anchor: 0.0,
            text: t.into(),
        };
        let pdf = sheet_pdf(
            &[
                text("Dvořák"),
                text("„U Nováků“ – O’Brien"),
                text("Žluťoučký"),
            ],
            "Dvořak",
        );
        let s: String = pdf.iter().map(|&b| char::from(b)).collect();
        // ř is the 13th extra letter, code 13 = octal 015; á is octal 341.
        assert!(s.contains("(Dvo\\015\\341k)"), "{s}");
        // „ \204, “ \223, ů code 17 = octal 021, ’ \222.
        assert!(
            s.contains("(\\204U Nov\\341k\\021\\223 \\226 O\\222Brien)"),
            "{s}"
        );
        assert!(!s.contains("O?Brien") && !s.contains("Nov\\341ku?"));
        for glyph in ["/rcaron", "/uring", "/tcaron", "/ccaron"] {
            assert!(s.contains(glyph), "{glyph}");
        }
        // The title stays plain ASCII.
        assert!(s.contains("/Title (Dvorak)"));
        // The accented letter is as wide as its plain letter.
        assert_eq!(
            text_width(&ansi("ř"), 10.0, false),
            text_width(&ansi("r"), 10.0, false)
        );
    }

    #[test]
    fn the_sheet_foot_shows_every_line_total() {
        // UX-002: totals past the page edge were left out without a word.
        assert_eq!(
            [0, 1, 7, 8, 14, 15].map(foot_rows),
            [1, 1, 1, 2, 2, 3],
            "rows for a number of codes"
        );
        // The last column of a row ends on the page.
        let last = MARGIN + 150.0 + (FOOT_PER_ROW - 1) as f64 * FOOT_COL_W;
        assert!(last + FOOT_COL_W - 10.0 <= PAGE_W - MARGIN, "{last}");
        let info = SheetInfo {
            stamp: "x".into(),
            decimals: 3,
        };
        // A gable roof with four dormers and a chimney: nine line codes.
        let many = Project::from_json(include_str!(
            "../../../tests/fixtures/edit/sheet_foot_many_codes.tectora"
        ))
        .unwrap();
        let mut most = 0;
        let examples = crate::examples::EXAMPLES.iter().map(|ex| ex.project());
        for p in examples.chain([many]) {
            let codes: Vec<(String, f64)> = crate::quantities::dacad_line_totals(&p)
                .into_iter()
                .filter(|(_, v)| v.abs() > 1e-9)
                .collect();
            most = most.max(codes.len());
            let shapes = plan_sheet(&p, &info);
            for (code, v) in &codes {
                let value = format!("{} m", num(*v, 3));
                let shown = shapes.windows(2).any(|w| {
                    matches!(&w[0], Shape::Text { text, .. } if text == code)
                        && matches!(&w[1], Shape::Text { text, at, .. }
                            if *text == value && at[0] < PAGE_W - MARGIN && at[1] < PAGE_H - MARGIN)
                });
                assert!(shown, "{}: {code} {value} is not in the foot", p.name);
            }
        }
        assert!(
            most > FOOT_PER_ROW,
            "no job fills more than one row ({most})"
        );
    }

    /// The job of review UX-011: a 12 × 8 m gable roof with a 2 m dormer, a
    /// 0,6 m chimney, a roof window and a hand-drawn face.
    fn crowded_job() -> Project {
        serde_json::from_str(r#"{"schema_version": 2, "name": "ux-tools-cs", "parts": [{"name": "Budova 1", "edges": [
            {"start": {"x": 0.0, "y": 0.0}, "pitch_deg": 40.0, "eave_height": 3.0, "overhang": 0.5},
            {"start": {"x": 12.0, "y": 0.0}, "pitch_deg": 90.0, "eave_height": 3.0, "overhang": 0.5},
            {"start": {"x": 12.0, "y": 8.0}, "pitch_deg": 40.0, "eave_height": 3.0, "overhang": 0.5},
            {"start": {"x": 0.0, "y": 8.0}, "pitch_deg": 90.0, "eave_height": 3.0, "overhang": 0.5}]}],
          "dormers": [{"edges": [
            {"start": {"x": 6.0, "y": 2.0}, "pitch_deg": 45.0, "eave_height": 6.11, "overhang": 0.0, "direction_rad": 4.71238898038469},
            {"start": {"x": 6.0, "y": 2.0}, "pitch_deg": 90.0, "eave_height": 6.11, "overhang": 0.0},
            {"start": {"x": 8.0, "y": 2.0}, "pitch_deg": 45.0, "eave_height": 6.11, "overhang": 0.0, "direction_rad": 1.5707963267948966}],
            "end": {"x": 8.0, "y": 2.0}}],
          "chimneys": [{"corners": [{"x": 3.0, "y": 6.0}, {"x": 2.4, "y": 6.0}, {"x": 2.4, "y": 5.4}, {"x": 3.0, "y": 5.4}], "height": 5.85}],
          "windows": [{"x": 9.0, "y": 6.0, "width": 0.78, "height": 1.18}],
          "manual_faces": [{"points": [{"x": 2.0, "y": -2.0}, {"x": 6.0, "y": -2.0}, {"x": 6.0, "y": -5.0}, {"x": 2.0, "y": -5.0}], "pitch_deg": 30.0}]}"#)
        .unwrap()
    }

    /// No label of the sheet covers another one.
    fn assert_texts_apart(shapes: &[Shape]) {
        let texts: Vec<(&str, Quad)> = shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Text { text, .. } => Some((text.as_str(), text_quad(s)?)),
                _ => None,
            })
            .collect();
        for (i, (t, q)) in texts.iter().enumerate() {
            for (u, r) in texts.iter().skip(i + 1) {
                assert!(!convex_overlap(q, r), "{t} over {u}");
            }
        }
    }

    #[test]
    fn labels_at_a_dormer_and_a_chimney_do_not_overlap() {
        // UX-011: "2,549m²2,549m²", "45,00°45,00°" over the dormer and
        // "-0,470m²" over "0,600m" at the chimney.
        let p = crowded_job();
        for decimals in [2, 3] {
            let info = SheetInfo {
                stamp: "14.11.2026 15:00".into(),
                decimals,
            };
            let shapes = plan_sheet(&p, &info);
            assert_texts_apart(&shapes);
            // Every face still has its area and pitch on the sheet.
            let t = texts(&shapes);
            assert_eq!(t.iter().filter(|x| x.ends_with('°')).count(), 5, "{t:?}");
        }
        assert_texts_apart(&plan_sheet(&gable_with_dormer(), &SheetInfo::default()));
    }

    #[test]
    fn small_object_lengths_stay_off_the_object_and_foot_codes_match_their_lines() {
        // Sweep 2026-11-15: the chimney's "0,783m" ran across its own
        // outline, and WH / WS / WV were grey in the foot but brown on the
        // plan. Placement and colour only: the figures stay the same.
        let mut p = crowded_job();
        // Without the hand-drawn face, at the scale of the sweep's sheet.
        p.manual_faces.clear();
        let info = SheetInfo {
            stamp: String::new(),
            decimals: 3,
        };
        let shapes = plan_sheet(&p, &info);
        let ch: Vec<[f64; 2]> = shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Line {
                    a, color, width, ..
                } if *color == MUTED && *width == 0.8 => Some(*a),
                _ => None,
            })
            .collect();
        assert_eq!(ch.len(), 4, "the chimney's outline");
        let b = bbox(&ch);
        // The inside of the chimney, less a hair for lines on its edge.
        let inside = box_quad([b[0] + 0.5, b[1] + 0.5, b[2] - 0.5, b[3] - 0.5]);
        let mut lengths = 0;
        for s in &shapes {
            if let Shape::Text { text, .. } = s
                && text.ends_with('m')
                && !text.ends_with(" m")
            {
                lengths += 1;
                assert!(
                    !convex_overlap(&text_quad(s).unwrap(), &inside),
                    "{text} inside the chimney"
                );
            }
        }
        assert!(lengths > 0);
        assert_texts_apart(&shapes);
        // Every foot code has the colour its lines are drawn in.
        let roof_colors: Vec<&str> = crate::openings::generate_project(&p)
            .iter()
            .flat_map(|g| g.lines.iter().map(|l| (l.dacad_code(), kind_color(l.kind))))
            .filter(|(c, _)| c.starts_with('W'))
            .map(|(_, col)| col)
            .collect();
        assert!(!roof_colors.is_empty(), "the job has wall abutments");
        let codes = crate::quantities::dacad_line_totals(&p);
        for (code, _) in codes
            .iter()
            .filter(|(c, v)| c.starts_with('W') && **v > 1e-9)
        {
            let color = shapes.iter().find_map(|s| match s {
                Shape::Text {
                    text,
                    color,
                    bold: true,
                    size,
                    ..
                } if text == code && *size == 9.0 => Some(*color),
                _ => None,
            });
            assert_eq!(color, Some(kind_color(code_kind(code).unwrap())), "{code}");
            assert_ne!(color, Some(MUTED), "{code} is grey");
            assert!(roof_colors.contains(&color.unwrap()), "{code}");
        }
        // A code and its total do not touch ("WH0,600 m").
        for w in shapes.windows(2) {
            if let (
                Shape::Text {
                    text: code,
                    at: a,
                    bold: true,
                    size,
                    ..
                },
                Shape::Text {
                    text: value, at: b, ..
                },
            ) = (&w[0], &w[1])
                && *size == 9.0
                && value.ends_with(" m")
            {
                let width = text_width(&ansi(code), 9.0, true);
                assert!(b[0] - a[0] >= width + 2.0, "{code} touches {value}");
            }
        }
        // The figures are the list's.
        let t = texts(&shapes);
        for (code, v) in codes.iter().filter(|(_, v)| **v > 1e-9) {
            let value = format!("{} m", num(*v, 3));
            assert!(t.contains(&value.as_str()), "{code} {value}");
        }
    }

    #[test]
    fn the_sheet_foot_names_the_line_codes_it_lists() {
        // UX-013: the foot had codes only.
        let p = crowded_job();
        let names: BTreeMap<String, String> = [
            ("T", "Okapy"),
            ("F", "Hřebeny"),
            ("K", "Úžlabí"),
            ("OL", "Štítová hrana vlevo"),
            ("OR", "Štítová hrana vpravo"),
            ("WV", "Napojení čelní"),
            ("WS", "Napojení boční"),
            ("WH", "Napojení zadní\u{7}"),
            ("G", "Nároží"),
        ]
        .into_iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        let info = SheetInfo::default();
        let shapes = plan_sheet_named(&p, &info, &names);
        let legend: String = shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Text {
                    text, size, color, ..
                } if *size == LEGEND_SIZE && *color == MUTED && !text.starts_with("1 : ") => {
                    Some(text.as_str())
                }
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(" · ");
        let codes = crate::quantities::dacad_line_totals(&p);
        for (code, _) in codes.iter().filter(|(_, v)| v.abs() > 1e-9) {
            let name = names
                .get(code)
                .map(|n| n.trim_end_matches('\u{7}'))
                .unwrap();
            assert!(
                legend.contains(&format!("{code} {name}")),
                "{code} not in {legend}"
            );
        }
        // A code not on the roof is not in the legend; control characters are dropped.
        assert!(
            !legend.contains("G Nároží") && !legend.contains('\u{7}'),
            "{legend}"
        );
        assert_texts_apart(&shapes);
        // Every legend row stays on the page and under the foot's line.
        for s in &shapes {
            if let Shape::Text { at, .. } = s {
                assert!(at[1] < PAGE_H - MARGIN + 1.0, "{s:?}");
            }
        }
        // Without names the sheet is as before.
        assert_eq!(
            plan_sheet_named(&p, &info, &BTreeMap::new()),
            plan_sheet(&p, &info)
        );
    }

    #[test]
    fn the_summary_has_the_lists_rows() {
        // UX-003: the Export dialog shows the summary in the UI language and
        // copies the list; both must say the same.
        let mut all = every_kind_of_roof();
        all.push(("window".into(), dacad_window_roof(true)));
        for (name, p) in all {
            let opts = ListOptions::new(&name, "08.11.2026 20:30");
            let text = dacad_list(&p, &opts);
            let s = list_summary(&p, &opts);
            let d = s.decimals;
            for f in &s.faces {
                let row = format!("Z{} {}° {}{M2}", f.name, num(f.pitch, 2), num(f.area, d));
                assert!(text.contains(&row), "{name}: {row} not in\n{text}");
            }
            let face_rows = text
                .lines()
                .filter(|l| {
                    l.strip_prefix('Z')
                        .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))
                        && !l.contains(':')
                        && !l.contains('/')
                })
                .count();
            assert_eq!(face_rows, s.faces.len(), "{name}");
            for w in &s.windows {
                let row = format!("Fenster{}/", w.face);
                assert!(text.contains(&row), "{name}: {row}");
            }
            for l in &s.lines {
                let row = format!("\n{} {}m\n", line_group(&l.code), num(l.length, d));
                assert!(text.contains(&row), "{name}: {row:?} not in\n{text}");
            }
            let lines_section = text.split("LÍNIE").nth(1).unwrap_or_default();
            let listed = lines_section.lines().filter(|l| l.ends_with('m')).count();
            assert_eq!(listed, s.lines.len(), "{name}: {lines_section}");
            for m in &s.materials {
                let row = format!("{} {}{M2}", material_group(&p, m.material), num(m.area, d));
                assert!(text.contains(&row), "{name}: {row}");
            }
            if let Some(w) = s.wall_area {
                assert!(
                    text.contains(&format!("Stena : 1 {}{M2}", num(w, d))),
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn an_empty_project_still_exports() {
        let p = Project::new("empty");
        let text = dacad_list(&p, &ListOptions::new("", ""));
        assert!(text.contains("LÍNIE") && !text.contains("Stena"));
        let shapes = plan_sheet(&p, &SheetInfo::default());
        assert!(!sheet_pdf(&shapes, "").is_empty());
    }
    use crate::geom::Point2;

    fn square_chimney(x: f64, y: f64, s: f64) -> crate::model::Chimney {
        crate::model::Chimney {
            corners: vec![
                Point2::new(x, y),
                Point2::new(x + s, y),
                Point2::new(x + s, y + s),
                Point2::new(x, y + s),
            ],
            height: 9.0,
        }
    }

    /// Audit r23 TEST-2206 (mutant P3): a face whose deduction cannot be
    /// told apart per object (a chimney beside a dormer, whose cut is in
    /// the same face's figure) gives the chimney no figure of its own
    /// (`None`), not a share, and the breakdown names no row.
    #[test]
    fn a_chimney_on_a_face_with_a_dormer_has_no_figure_of_its_own() {
        use crate::edit::dormers::{DormerKind, build_dormer, default_params};
        let mut p = crate::examples::find("gable").unwrap().project();
        p.chimneys.push(square_chimney(2.0, 1.5, 0.6));
        let mut d = default_params(DormerKind::Gable, Point2::new(6.0, 0.5), 0.0, 4.0);
        d.width = 1.6;
        p.dormers.push(build_dormer(&d));
        let geos = crate::openings::generate_project(&p);
        assert!(geos[0].error.is_none(), "{:?}", geos[0].error);
        assert_eq!(cutout_deductions(&p, &geos), vec![None]);
    }

    /// Audit r23 UX-2207: each chimney and tower shaft is its own row of
    /// the breakdown, by the core's index, summing to the deduction.
    #[test]
    fn the_breakdown_names_each_chimney_and_tower_shaft() {
        let mut p = crate::examples::find("gable").unwrap().project();
        p.chimneys.push(square_chimney(3.0, 1.5, 0.6));
        p.towers.push(crate::tower::Tower::pyramid(
            Point2::new(8.5, 2.5),
            1.6,
            12.0,
            2.0,
        ));
        let b = crate::breakdown::breakdown(&p);
        let rows = b.parts[0].cutouts.clone().expect("named rows");
        let named: Vec<(&str, usize)> = rows.iter().map(|r| (r.kind, r.index)).collect();
        assert_eq!(named, [("chimney", 0), ("tower", 0)]);
        assert!(
            (rows[0].area - 0.36 / 40f64.to_radians().cos()).abs() < 1e-3,
            "{}",
            rows[0].area
        );
        let want: f64 = (b.parts[0].openings.iter())
            .filter(|o| matches!(o.kind, crate::roof::OpeningKind::Chimney))
            .map(|o| o.area)
            .sum();
        let got: f64 = rows.iter().map(|r| r.area).sum();
        assert!((want - got).abs() < 1e-3, "{want} {got}");
    }
}
