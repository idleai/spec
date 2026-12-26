use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

const PRIVATE: &str = "synthetic-private-marker-7391";

struct Fixture {
    temp: tempfile::TempDir,
    task: PathBuf,
    work: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let task = temp.path().join("board.yaml");
        let work = temp.path().join("work");
        fs::create_dir(&work).unwrap();
        let fixture = Self { temp, task, work };
        fixture.write(
            json!({"product":"Board","role":"member","feature":"tasks","flow":"open",
            "allow":{"link":[PRIVATE]},"observe":{"heading":["Panel"]}}),
        );
        fixture
    }

    fn write(&self, value: Value) {
        fs::write(&self.task, serde_yaml_ng::to_string(&value).unwrap()).unwrap();
    }

    fn goal(&self) {
        let mut value: Value =
            serde_yaml_ng::from_str(&fs::read_to_string(&self.task).unwrap()).unwrap();
        value["goal"] = json!(PRIVATE);
        value["expect"] = json!({"role":"heading","label":"Panel"});
        self.write(value);
    }

    fn plan(&self) {
        fs::write(self.task.with_extension("plan.json"),serde_json::to_vec(&json!([
            {"action":{"role":"link","label":PRIVATE},"after":{"role":"heading","label":"Panel"}}
        ])).unwrap()).unwrap();
    }

    fn command(&self, args: &[&str]) -> Output {
        let output = Command::new(env!("CARGO_BIN_EXE_spec-explorer"))
            .env_clear()
            .current_dir(&self.work)
            .arg("check-task")
            .arg(&self.task)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(
            fs::read_dir(&self.work).unwrap().count(),
            0,
            "preflight created output"
        );
        assert!(!String::from_utf8_lossy(&output.stdout).contains(PRIVATE));
        assert!(!String::from_utf8_lossy(&output.stderr).contains(PRIVATE));
        output
    }

    fn valid(&self, planner: &str, args: &[&str]) {
        let output = self.command(args);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            format!("Task valid: platform=web planner={planner}\n")
        );
        assert!(output.stderr.is_empty());
    }

    fn invalid(&self, args: &[&str]) {
        let output = self.command(args);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            "Error: Task validation failed\n"
        );
    }
}

#[test]
fn offline_success_all_planners_without_runtime_setup_or_outputs() {
    let fixture = Fixture::new();
    fixture.valid("inference", &[]);
    fixture.valid("discover", &["--planner", "discover"]);
    fixture.goal();
    fixture.valid("single-choice", &["--planner", "single-choice"]);
    fixture.plan();
    fixture.valid("ordered", &["--planner", "ordered"]);
    fixture.valid("inference", &[]);
}

#[test]
fn inference_preflight_preserves_inputs_and_exploration_eligibility() {
    let fixture = Fixture::new();
    fixture.write(
        json!({"product":"Board","role":"member","feature":"tasks","flow":"open",
        "allow":{"textbox":[PRIVATE],"tab":["*"]},"inputs":{PRIVATE:PRIVATE}}),
    );
    fixture.valid("inference", &[]);
    fixture.invalid(&["--planner", "discover"]);
    fixture.invalid(&["--planner", "single-choice"]);
}

#[test]
fn preflight_sanitizes_yaml_plan_seed_and_scope_failures() {
    for source in [
        format!("{PRIVATE}: ["),
        format!("product: {PRIVATE}\nunknown: {PRIVATE}\n"),
        String::new(),
    ] {
        let fixture = Fixture::new();
        fs::write(&fixture.task, source).unwrap();
        fixture.invalid(&[]);
    }
    for plan in [json!(null), json!([])] {
        let fixture = Fixture::new();
        let mut value: Value =
            serde_yaml_ng::from_str(&fs::read_to_string(&fixture.task).unwrap()).unwrap();
        value["plan"] = plan;
        fixture.write(value);
        for planner in ["inference", "single-choice", "ordered", "discover"] {
            fixture.invalid(&["--planner", planner]);
        }
    }
    let fixture = Fixture::new();
    fixture.goal();
    fixture.invalid(&["--planner", "ordered"]);
    fs::remove_file(&fixture.task).unwrap();
    fixture.invalid(&[]);
    let fixture = Fixture::new();
    let seed = fixture.temp.path().join("seed.yaml");
    fs::write(&seed, format!("{PRIVATE}: [")).unwrap();
    fixture.invalid(&["--seed", seed.to_str().unwrap()]);
}

#[test]
fn preflight_ordered_strict_grammar_scope_budgets_and_fresh_reads() {
    let fixture = Fixture::new();
    fixture.goal();
    fixture.plan();
    fixture.valid("ordered", &["--planner", "ordered"]);
    let sidecar = fixture.task.with_extension("plan.json");
    let valid = fs::read(&sidecar).unwrap();
    for raw in [b"{}".to_vec(),b"[]".to_vec(),vec![0xff],vec![b' ';256*1024+1],
        br#"[{"action":["link","Other"],"after":{"role":"heading","label":"Panel"}}]"#.to_vec(),
        br#"[{"action":{"role":"link","label":"Other"},"after":{"role":"heading","label":"Panel","state":null,"state":null}}]"#.to_vec(),
        br#"[{"action":{"role":"link","label":"Other","extra":true},"after":{"role":"heading","label":"Panel"}}]"#.to_vec(),
        [valid.clone(),b"[]".to_vec()].concat(),
        serde_json::to_vec(&json!([{"action":{"role":"link","label":PRIVATE},"after":{"role":"heading","label":"Other"}}])).unwrap(),
    ] {
        fs::write(&sidecar,raw).unwrap();
        fixture.invalid(&["--planner","ordered"]);
    }
    fs::write(&sidecar, &valid).unwrap();
    fixture.valid(
        "ordered",
        &[
            "--planner",
            "ordered",
            "--max-steps",
            "1",
            "--max-requests",
            "1",
        ],
    );
    fixture.valid("ordered", &["--planner", "ordered"]);
}

#[test]
fn preflight_ordered_valid_distinct_plan_checks_each_budget_independently() {
    let fixture = Fixture::new();
    fixture.goal();
    let mut task: Value =
        serde_yaml_ng::from_str(&fs::read_to_string(&fixture.task).unwrap()).unwrap();
    task["allow"]["button"] = json!(["Continue"]);
    task["observe"]["heading"] = json!(["List", "Panel"]);
    fixture.write(task);
    let plan = json!([
        {"action":{"role":"link","label":PRIVATE},"after":{"role":"heading","label":"List"}},
        {"action":{"role":"button","label":"Continue"},"after":{"role":"heading","label":"Panel"}}
    ]);
    fs::write(
        fixture.task.with_extension("plan.json"),
        serde_json::to_vec(&plan).unwrap(),
    )
    .unwrap();
    fixture.valid("ordered", &["--planner", "ordered"]);
    fixture.valid(
        "ordered",
        &[
            "--planner",
            "ordered",
            "--max-steps",
            "2",
            "--max-requests",
            "2",
        ],
    );
    fixture.invalid(&[
        "--planner",
        "ordered",
        "--max-steps",
        "1",
        "--max-requests",
        "2",
    ]);
    fixture.invalid(&[
        "--planner",
        "ordered",
        "--max-steps",
        "2",
        "--max-requests",
        "1",
    ]);
}

#[test]
fn preflight_ordered_duplicate_action_rejection_is_independent_of_budgets() {
    let fixture = Fixture::new();
    fixture.goal();
    fixture.plan();
    fixture.valid("ordered", &["--planner", "ordered"]);
    let sidecar = fixture.task.with_extension("plan.json");
    let mut repeated: Value = serde_json::from_slice(&fs::read(&sidecar).unwrap()).unwrap();
    let action = repeated[0].clone();
    repeated.as_array_mut().unwrap().push(action);
    fs::write(&sidecar, serde_json::to_vec(&repeated).unwrap()).unwrap();
    fixture.invalid(&[
        "--planner",
        "ordered",
        "--max-steps",
        "2",
        "--max-requests",
        "2",
    ]);
}

#[test]
fn nonordered_preflight_ignores_siblings_and_discover_clamps_live_valid_budgets() {
    let fixture = Fixture::new();
    let sidecar = fixture.task.with_extension("plan.json");
    fs::write(&sidecar, "malformed").unwrap();
    fixture.valid("inference", &[]);
    fixture.valid(
        "discover",
        &[
            "--planner",
            "discover",
            "--max-steps",
            "64",
            "--max-requests",
            "128",
        ],
    );
    fs::remove_file(&sidecar).unwrap();
    fs::create_dir(&sidecar).unwrap();
    fixture.valid("inference", &[]);
    fixture.valid("discover", &["--planner", "discover"]);
    fixture.goal();
    fixture.valid("single-choice", &["--planner", "single-choice"]);
    fixture.invalid(&["--planner", "ordered"]);
}

#[cfg(unix)]
#[test]
fn preflight_ignores_fifo_and_unreadable_siblings_except_in_ordered_mode() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    let sidecar = fixture.task.with_extension("plan.json");
    assert!(
        Command::new("mkfifo")
            .arg(&sidecar)
            .status()
            .unwrap()
            .success()
    );
    fixture.valid("inference", &[]);
    fixture.valid("discover", &["--planner", "discover"]);
    fixture.goal();
    fixture.valid("single-choice", &["--planner", "single-choice"]);
    fixture.invalid(&["--planner", "ordered"]);
    fs::remove_file(&sidecar).unwrap();
    fixture.plan();
    fs::set_permissions(&sidecar, fs::Permissions::from_mode(0o0)).unwrap();
    fixture.valid("inference", &[]);
    fixture.valid("single-choice", &["--planner", "single-choice"]);
    fs::set_permissions(&sidecar, fs::Permissions::from_mode(0o600)).unwrap();
}

fn seed_value() -> Value {
    json!({"format":spec::PRODUCT_FORMAT,
        "product":{"name":"Board","purpose":"Manage work.","roles":{"member":"Member"}},
        "features":{"tasks":{"goal":"Track tasks.","flows":{"open":{"as":"member","story":"Inspect the panel.",
            "steps":[{"inspect":"Inspect the panel."}],"checks":{"visible":"The panel is visible."}}}}},
        "model":{"types":{}}})
}

#[test]
fn preflight_seed_entry_directory_and_incompatible_ownership_are_checked() {
    let fixture = Fixture::new();
    let folder = fixture.temp.path().join("seed");
    fs::create_dir(&folder).unwrap();
    let entry = folder.join("main.yaml");
    fs::write(&entry, serde_yaml_ng::to_string(&seed_value()).unwrap()).unwrap();
    fixture.valid("inference", &["--seed", folder.to_str().unwrap()]);
    fixture.valid("inference", &["--seed", entry.to_str().unwrap()]);
    for variant in 0..6 {
        let mut seed = seed_value();
        match variant {
            0 => seed["product"]["name"] = json!(PRIVATE),
            1 => seed["product"]["roles"] = json!({"worker":PRIVATE}),
            2 => seed["product"]["lock"] = json!(true),
            3 => seed["features"]["tasks"]["lock"] = json!(true),
            4 => seed["features"]["tasks"]["flows"]["open"]["lock"] = json!(true),
            _ => seed["features"]["tasks"]["platforms"] = json!(["ios"]),
        }
        fs::write(&entry, serde_yaml_ng::to_string(&seed).unwrap()).unwrap();
        fixture.invalid(&["--seed", entry.to_str().unwrap()]);
    }
    fs::write(&entry, serde_yaml_ng::to_string(&seed_value()).unwrap()).unwrap();
    let mut task: Value =
        serde_yaml_ng::from_str(&fs::read_to_string(&fixture.task).unwrap()).unwrap();
    task["anchors"] = json!({PRIVATE:{"role":"heading","label":"Panel"}});
    fixture.write(task);
    fixture.invalid(&["--seed", entry.to_str().unwrap()]);
}

#[test]
fn preflight_cli_is_narrow_and_help_is_generic() {
    let fixture = Fixture::new();
    let help = fixture.command(&["--help"]);
    assert!(help.status.success());
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(text.contains("--planner") && text.contains("--seed"));
    for option in [
        "--url",
        "--out",
        "--base-url",
        "--model",
        "--reasoning-effort",
        "--screenshots",
        "--split-web",
        "--driver-stdio",
        "--headed",
        "--sign-in",
        "--platform",
    ] {
        assert!(!text.contains(option), "unexpected help option {option}");
        let output = fixture.command(&[option, "unused"]);
        assert!(!output.status.success());
    }
    for args in [
        ["--max-steps", "0"],
        ["--max-steps", "65"],
        ["--max-requests", "0"],
        ["--max-requests", "129"],
        ["--planner", "other"],
    ] {
        assert!(!fixture.command(&args).status.success());
    }
}
