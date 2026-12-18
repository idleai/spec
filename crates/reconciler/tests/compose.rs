//! Keep the public Compose commands and their product rules directly navigable.
use spec::{Fields, Spec};
use std::{collections::BTreeSet, fs, path::Path};

#[test]
fn compose_commands_resolve_the_reviewed_options_and_checks() -> anyhow::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/docker-compose");
    let spec = Spec::load(&root.join("main.yaml"))?;
    let revision = spec.state()["model"]["notes"]["revision"].text();
    let mut expected = BTreeSet::new();
    for row in fs::read_to_string(root.join("coverage.tsv"))?
        .lines()
        .skip(1)
    {
        let fields: Vec<_> = row.split('\t').collect();
        let command = fields[0].strip_prefix("docker ").unwrap_or(fields[0]);
        let id = format!("cli.{}", command.replace(' ', "."));
        assert!(expected.insert(id.clone()));
        let action = &spec.actions()[&id];
        assert_eq!(action["result"], "ExitCode", "{id}");
        let inputs = action["inputs"]
            .obj()
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        assert_eq!(inputs, fields[2].split(',').collect(), "{id}");
        for check in fields[3].split_whitespace().filter(|&c| c != "-") {
            assert!(
                action["checks"].items().iter().any(|c| c == check),
                "{id} missing {check}"
            );
        }
        let path = action["links"][0]["code"].text();
        assert!(
            path.contains(&format!("/blob/{revision}/docs/reference/docker_compose")),
            "{id}"
        );
    }
    let actual = spec
        .actions()
        .obj()
        .keys()
        .filter(|k| k.starts_with("cli."))
        .cloned()
        .collect::<BTreeSet<_>>();
    assert_eq!(actual, expected);
    assert!(
        !spec.state()["features"]
            .obj()
            .keys()
            .any(|k| k.starts_with("source."))
    );
    Ok(())
}
