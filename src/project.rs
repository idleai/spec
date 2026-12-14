use crate::{Fields, Spec, parent};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::{fmt::Write as _, fs, path::Path};

fn json_file(dir: &Path, name: &str, value: &Value) -> Result<()> {
    fs::write(dir.join(name), serde_json::to_string_pretty(value)? + "\n")?;
    Ok(())
}

fn html(screen: &Value) -> String {
    fn escape(s: &Value) -> String {
        s.text()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#x27;")
    }
    let title = escape(&screen["title"]);
    let mut out = format!(
        "<!doctype html><meta charset=\"utf-8\">\n<title>{title}</title><main><h1>{title}</h1>\n"
    );
    let controls = |out: &mut String, id: &str| {
        for c in screen["controls"]
            .items()
            .iter()
            .filter(|c| c["region"] == id)
        {
            writeln!(
                out,
                "<span data-control=\"{}\" data-role=\"{}\">{}</span>",
                escape(&c["id"]),
                escape(&c["role"]),
                escape(&c["label"])
            )
            .unwrap();
        }
    };
    for r in screen["regions"].items() {
        writeln!(
            out,
            "<section data-region=\"{}\"><h2>{}</h2>",
            escape(&r["id"]),
            escape(&r["name"])
        )
        .unwrap();
        controls(&mut out, r["id"].text());
        out += "</section>\n";
    }
    controls(&mut out, "viewport");
    out + "</main>\n"
}

fn swift(id: &str, screen: &Value) -> String {
    fn quote(s: &Value) -> String {
        let mut result = String::from("\"");
        for c in s.text().chars() {
            match c {
                '"' => result += "\\\"",
                '\\' => result += "\\\\",
                '\n' => result += "\\n",
                '\t' => result += "\\t",
                '\r' => result += "\\r",
                x if x.is_control() => write!(result, "\\u{{{:x}}}", x as u32).unwrap(),
                _ => result.push(c),
            }
        }
        result + "\""
    }
    let mut out = format!(
        "import SwiftUI\n\nstruct Screen{}: View {{\n    var body: some View {{\n        List {{\n",
        id.replace('-', "_")
    );
    for c in screen["controls"].items() {
        writeln!(
            out,
            "            Text({}).accessibilityIdentifier({})",
            quote(&c["label"]),
            quote(&c["id"])
        )
        .unwrap();
    }
    out + &format!(
        "        }}.navigationTitle({})\n    }}\n}}\n",
        quote(&screen["title"])
    )
}

impl Spec {
    pub fn platform_links(&self, platform: &str) -> Value {
        let mut result = json!({"features":{},"flows":{}});
        for (id, flow) in self.view["flows"].obj() {
            let links: Vec<_> = flow["variants"]
                .items()
                .iter()
                .filter(|v| v["platform"] == platform)
                .map(|v| json!({"flow":v["flow"],"visits":v["visits"]}))
                .collect();
            if !links.is_empty() {
                result["flows"][id] = Value::Array(links);
            }
        }
        for (id, feat) in self.view["features"].obj() {
            if feat.has("platforms") && !feat["platforms"].items().iter().any(|p| p == platform) {
                continue;
            }
            let flows: Vec<_> = feat["flows"]
                .items()
                .iter()
                .filter(|f| result["flows"].has(f.text()))
                .cloned()
                .collect();
            if !flows.is_empty() {
                result["features"][id] = Value::Array(flows);
            }
        }
        result
    }

    /// Stage the starter next to its final path. Never merge with an implementation.
    pub fn project(&self, out: &Path) -> Result<()> {
        ensure!(
            !out.try_exists()?,
            "Output already exists at {}",
            out.display()
        );
        fs::create_dir_all(parent(out))?;
        let temp = tempfile::tempdir_in(parent(out))?;
        let root = temp.path().join("starter");
        let shared = root.join("shared");
        let acceptance = root.join("acceptance");
        fs::create_dir_all(&shared)?;
        fs::create_dir(&acceptance)?;
        fs::write(
            root.join("state.yaml"),
            serde_yaml_ng::to_string(self.state())?,
        )?;
        json_file(&root, "state.json", self.state())?;
        for name in [
            "features", "flows", "checks", "storage", "services", "context",
        ] {
            json_file(&shared, &format!("{name}.json"), &self.view[name])?;
        }
        json_file(
            &shared,
            "types.schema.json",
            &json!({"$defs":self.view["types"]}),
        )?;
        let mut js = String::from("export const actions = {\n");
        for name in self.actions.obj().keys() {
            writeln!(
                js,
                "  {name:?}: async () => {{ throw new Error(\"Implement {name}\"); }},"
            )?;
        }
        fs::write(shared.join("actions.mjs"), js + "};\n")?;
        for (platform, part) in self.view["platforms"].obj() {
            let doc = &part["document"];
            let dir = root.join("platforms").join(platform);
            fs::create_dir_all(&dir)?;
            json_file(&dir, "shared.json", &self.platform_links(platform))?;
            json_file(&dir, "navigation.json", &doc["flows"])?;
            let bindings = self.view["bindings"]
                .items()
                .iter()
                .filter(|b| b["platform"] == *platform)
                .cloned()
                .collect();
            json_file(&dir, "bindings.json", &Value::Array(bindings))?;
            let kind = part["view_format"].text();
            if !matches!(kind, "html" | "swiftui") {
                json_file(&dir, "screens.json", &doc["screens"])?;
                continue;
            }
            for (sid, screen) in doc["screens"].obj() {
                if kind == "html" {
                    fs::write(dir.join(format!("{sid}.html")), html(screen))?;
                } else {
                    fs::write(dir.join(format!("{sid}.swift")), swift(sid, screen))?;
                }
            }
        }
        json_file(
            &acceptance,
            "cases.json",
            &json!({"cases":self.view["cases"],"fixtures":self.view["fixtures"]}),
        )?;
        fs::write(
            acceptance.join("run-case.mjs"),
            include_str!("../tools/run-case.mjs"),
        )?;
        fs::rename(root, out)?;
        Ok(())
    }
}
