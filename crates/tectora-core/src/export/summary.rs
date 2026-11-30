//! The rows of the text list as numbers, for the Export dialog.

use super::*;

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
    list_summary_of(project, &crate::calc::generate_project(project), opts)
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
        wall_area: crate::calc::wall_area(project).filter(|w| *w > 1e-9),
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
