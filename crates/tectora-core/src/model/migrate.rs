//! Upgrades of older `.tectora` files to [`SCHEMA_VERSION`].

use super::*;

/// Upgrades the JSON of an older project file in place, one format version
/// at a time.
pub(super) fn migrate(v: &mut serde_json::Value) -> serde_json::Result<()> {
    use serde::de::Error;
    let Some(obj) = v.as_object_mut() else {
        return Err(serde_json::Error::custom(
            "a project file holds a JSON object",
        ));
    };
    // A file without the field is format 1; a field that is no whole
    // number is a damaged file, not format 1 (it could be a newer one).
    // `2.0` (as some JSON writers put a whole number) is version 2; a whole
    // number beyond `u64` (`1e30`) is a version this release cannot know
    // (ARCH-205 item 1).
    let version = match obj.get("schema_version") {
        None => 1,
        Some(v) => match (v.as_u64(), v.as_f64()) {
            (Some(n), _) => n,
            (None, Some(f)) if f.is_finite() && f.fract() == 0.0 && f >= 0.0 => {
                if f < u64::MAX as f64 {
                    f as u64
                } else {
                    return Err(serde_json::Error::custom(format!(
                        "the file's format version {f:e} is newer than this Tectora reads (up to {SCHEMA_VERSION}) or the file is damaged"
                    )));
                }
            }
            _ => {
                return Err(serde_json::Error::custom(
                    "the file's format version `schema_version` is not a whole number",
                ));
            }
        },
    };
    if version > u64::from(SCHEMA_VERSION) {
        return Err(serde_json::Error::custom(format!(
            "the file was saved by a newer Tectora (format {version}, this version reads up to {SCHEMA_VERSION})"
        )));
    }
    // 1 -> 2: adds the optional `result_snapshot`; 2 -> 3: adds the other
    // optional fields listed at [`SCHEMA_VERSION`]; 3 -> 4: `towers`; 4 -> 5: `evidence`. Every new field is
    // optional, so there is nothing to convert; the bump makes older
    // releases refuse what this one writes.
    obj.insert("schema_version".into(), SCHEMA_VERSION.into());
    Ok(())
}
