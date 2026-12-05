//! The job group: facts about a job built from drawings. Only for a job
//! with evidence, so a job drawn by hand gets no warnings here (plan Q5).

use crate::model::Project;
use crate::store::Attachment;

use super::{CheckItem, CheckTarget, Status};

const GROUP: &str = "process";

/// The job's facts. `attachments` is `None` when the job's files could not
/// be listed (ERR-003): then one `files_not_listed` item, never a sheet
/// "not attached". Evidence `over` its counts is not walked.
pub(super) fn items(
    project: &Project,
    attachments: Option<&[Attachment]>,
    over: bool,
    out: &mut Vec<CheckItem>,
) {
    // An emptied evidence (only its id counter left) is no evidence.
    let Some(evidence) = project.evidence.as_ref().filter(|e| !e.is_empty()) else {
        return;
    };
    let named = evidence.sheets.iter().any(|s| !s.file.is_empty());
    let sheets = match attachments {
        _ if over => &[][..],
        None if named => {
            out.push(CheckItem::cannot(
                "files_not_listed",
                GROUP,
                "files_unreadable",
            ));
            &[][..]
        }
        None => &[][..],
        Some(_) => evidence.sheets.as_slice(),
    };
    let attachments = attachments.unwrap_or_default();
    let attached = |file: &str| {
        let file = crate::nfc::nfc(file);
        attachments.iter().any(|a| crate::nfc::nfc(&a.name) == file)
    };
    for (i, s) in sheets.iter().enumerate() {
        // A sheet without a file name is the drawing group's
        // `drawing_not_checked` / `no_file_name`, not a sheet to attach.
        if !s.file.is_empty() && !attached(&s.file) {
            out.push(CheckItem {
                target: Some(CheckTarget {
                    sheet: Some(i),
                    ..Default::default()
                }),
                file: Some(s.file.clone()),
                ..CheckItem::new("sheet_not_attached", GROUP, Status::Warning)
            });
        }
    }
    let job = &project.job;
    if [&job.number, &job.customer, &job.address]
        .iter()
        .any(|t| t.trim().is_empty())
    {
        out.push(CheckItem::new("job_data_missing", GROUP, Status::Warning));
    }
    if project.notes.trim().is_empty() {
        out.push(CheckItem::new("notes_empty", GROUP, Status::Warning));
    }
}
