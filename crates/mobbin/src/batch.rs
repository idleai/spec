use super::*;
use std::collections::HashSet;

#[derive(Args)]
pub struct Batch {
    /// Directory containing inputs/index.json and release inventories.
    cohort: PathBuf,
    #[command(flatten)]
    settings: Settings,
}

fn plans(dir: &Path) -> Result<Vec<(Value, Selection)>> {
    let root = dir.canonicalize()?;
    let entries = read_json(&root.join("inputs/index.json"))?;
    ensure!(
        !entries.items().is_empty(),
        "Cohort index must list at least one release"
    );
    let mut seen = HashSet::new();
    let mut selections = vec![];
    for entry in entries.items() {
        let file = Path::new(entry["file"].text());
        let location = root.join(file).canonicalize()?;
        ensure!(
            file.is_relative() && location.starts_with(&root),
            "Inventory must stay in cohort directory"
        );
        let selection = Selection::inventory(read_json(&location)?)?;
        let (platform, app) = source::listing_info(&selection.listing)?;
        let release = selection.release.as_ref().unwrap();
        ensure!(
            seen.insert((app.to_string(), platform.to_string(), release.clone()))
                && entry["release"] == *release
                && entry["platform"] == platform
                && !entry["product"].text().is_empty(),
            "Duplicated or inconsistent release"
        );
        selections.push((
            json!({"product":entry["product"],"platform":platform,"release":release,"file":file}),
            selection,
        ));
    }
    Ok(selections)
}

impl Batch {
    pub fn run(self) -> Result<u8> {
        self.execute(build)
    }

    fn execute(
        &self,
        mut run: impl FnMut(
            &Selection,
            &Settings,
            &PublicSource,
            &Vision,
        ) -> Result<(PathBuf, Value, usize)>,
    ) -> Result<u8> {
        let mut pending = plans(&self.cohort)?;
        let _lock = lock(&self.cohort.join(".batch.lock"))?;
        let mut report = json!({"model":self.settings.model,"prompt_revision":vision::revision(),"workers":self.settings.jobs,"attempts":[]});
        let path = self.cohort.join("batch-run.json");
        let start = Instant::now();
        let mut partial = false;
        for attempt in 1..=2 {
            let mut failed = vec![];
            for (entry, selection) in pending {
                let begun = Instant::now();
                let source = PublicSource::new()?;
                let vision = self.settings.vision()?;
                let mut record = entry.clone();
                record["attempt"] = json!(attempt);
                let outcome = run(&selection, &self.settings, &source, &vision).and_then(
                    |(dest, coverage, fresh)| {
                        ensure!(
                            coverage["product"].text().to_lowercase()
                                == entry["product"].text().to_lowercase(),
                            "Product in index differs from source"
                        );
                        record["corpus"] = json!(pathdiff::diff_paths(
                            dest.canonicalize()?,
                            self.cohort.canonicalize()?
                        ));
                        record["status"] = coverage["status"].clone();
                        record["screens"] = coverage["screen_count"].clone();
                        record["flows"] = coverage["flow_count"].clone();
                        record["fresh_screens"] = json!(fresh);
                        partial |= coverage["status"] == "partial";
                        Ok(())
                    },
                );
                if let Err(e) = outcome {
                    record["status"] = json!("failed");
                    record["error"] = json!(e.to_string());
                    failed.push((entry, selection));
                }
                record["elapsed_seconds"] = json!(elapsed(begun));
                record["inference"] = vision.usage.snapshot();
                record["source_http_attempts"] = source.usage();
                report["attempts"].as_array_mut().unwrap().push(record);
                report["elapsed_seconds"] = json!(elapsed(start));
                save_json(&path, &report)?;
            }
            pending = failed;
            if pending.is_empty() {
                break;
            }
        }
        println!("{}", path.display());
        Ok(if !pending.is_empty() {
            1
        } else if partial {
            3
        } else {
            0
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_release_is_retried_and_remains_partial() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let inputs = root.join("inputs");
        fs::create_dir(&inputs)?;
        fs::create_dir(root.join("published"))?;
        let mut inv = super::super::tests::manifest();
        inv["totals"] = Value::Null;
        save_json(&inputs.join("release.json"), &inv)?;
        let row = json!({"file":"inputs/release.json","product":"Example","release":inv["release"],"platform":"web"});
        save_json(&inputs.join("index.json"), &json!([row]))?;
        let job = Batch {
            cohort: root.into(),
            settings: super::super::tests::settings(root),
        };
        let mut count = 0;
        let status = job.execute(|_, _, _, _| {
            count += 1;
            if count == 1 {
                bail!("synthetic source failure");
            }
            Ok((
                root.join("published"),
                json!({"product":"Example","status":"partial","screen_count":3,"flow_count":2}),
                3,
            ))
        })?;
        assert_eq!(status, 3);
        let report = read_json(&root.join("batch-run.json"))?;
        assert_eq!(report["attempts"][0]["status"], "failed");
        assert_eq!(report["attempts"][1]["corpus"], "published");
        save_json(&inputs.join("index.json"), &json!([row, row]))?;
        assert!(plans(root).is_err());
        Ok(())
    }
}
