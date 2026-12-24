use crate::task::PlanStep;
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

const PLAN_LIMIT: u64 = 256 * 1024;

pub fn ordered_plan(task_path: &Path) -> Result<Vec<PlanStep>> {
    let path = task_path.with_extension("plan.json");
    let regular_file = || format!("Ordered plan must be a regular file: {}", path.display());
    let metadata = fs::metadata(&path)
        .with_context(|| format!("Cannot inspect ordered plan {}", path.display()))?;
    ensure!(metadata.is_file(), "{}", regular_file());
    let file = File::open(&path)
        .with_context(|| format!("Cannot open ordered plan {}", path.display()))?;
    ensure!(file.metadata()?.is_file(), "{}", regular_file());
    let mut bytes = Vec::new();
    file.take(PLAN_LIMIT + 1)
        .read_to_end(&mut bytes)
        .with_context(|| format!("Cannot read ordered plan {}", path.display()))?;
    ensure!(
        bytes.len() as u64 <= PLAN_LIMIT,
        "Ordered plan exceeds 256 KiB: {}",
        path.display()
    );
    decode(&bytes).map_err(|_| anyhow::anyhow!("Invalid ordered plan JSON: {}", path.display()))
}

fn decode(bytes: &[u8]) -> Result<Vec<PlanStep>> {
    let plan = serde_json::from_slice::<Vec<PlanStep>>(bytes)?;
    // Typed decoding rejects duplicates, including null state; the shape check
    // excludes serde's positional struct arrays without changing archive types.
    let shape = serde_json::from_slice::<Value>(bytes)?;
    ensure!(
        shape
            .as_array()
            .is_some_and(|steps| steps.iter().all(|step| step.is_object()
                && step["action"].is_object()
                && step["after"].is_object())),
        "Plan steps, actions and results must be JSON objects"
    );
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = r#"[{"action":{"role":"link","label":"List"},"after":{"role":"heading","label":"List","state":null}}]"#;

    #[test]
    fn typed_decode_rejects_duplicate_fields_including_null_state() {
        for (old, new) in [
            (
                "\"action\":",
                "\"action\":{\"role\":\"link\",\"label\":\"List\"},\"action\":",
            ),
            (
                "\"after\":",
                "\"after\":{\"role\":\"heading\",\"label\":\"List\"},\"after\":",
            ),
            ("\"role\":\"link\"", "\"role\":\"link\",\"role\":\"link\""),
            (
                "\"label\":\"List\"",
                "\"label\":\"List\",\"label\":\"List\"",
            ),
            (
                "\"role\":\"heading\"",
                "\"role\":\"heading\",\"role\":\"heading\"",
            ),
            ("\"state\":null", "\"state\":null,\"state\":null"),
            ("\"state\":null", "\"state\":null,\"state\":\"selected\""),
        ] {
            let raw = VALID.replace(old, new);
            assert!(
                serde_json::from_str::<Vec<PlanStep>>(&raw)
                    .unwrap_err()
                    .to_string()
                    .contains("duplicate field"),
                "{raw}"
            );
            assert!(decode(raw.as_bytes()).is_err());
        }
    }

    #[test]
    fn sidecar_requires_object_shapes_unlike_archive_structs() {
        for raw in [
            r#"[[{"role":"link","label":"List"},{"role":"heading","label":"List"}]]"#,
            r#"[{"action":["link","List"],"after":{"role":"heading","label":"List"}}]"#,
            r#"[{"action":{"role":"link","label":"List"},"after":["heading","List",null]}]"#,
        ] {
            assert!(serde_json::from_str::<Vec<PlanStep>>(raw).is_ok());
            assert!(decode(raw.as_bytes()).is_err());
        }
        assert!(decode(VALID.as_bytes()).is_ok());
    }
}
