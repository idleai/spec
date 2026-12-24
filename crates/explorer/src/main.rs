mod driver;
mod explore;
mod model;
mod package;
mod split;
mod task;
mod task_file;
#[cfg(test)]
mod tests;
mod visual;

use anyhow::{Context, Result, ensure};
use clap::{Args, Parser};
use driver::Driver;
use model::{Effort, Inference, Model};
use serde_json::Value;
use spec::Spec;
use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser)]
#[command(version, about)]
enum Cli {
    /// Validate a web task offline without a model, driver or archive.
    CheckTask(CheckTask),
    /// Open a fresh Chromium context and explore one origin.
    Web {
        #[command(flatten)]
        run: Run,
        #[arg(long)]
        url: String,
        /// Show the browser during the run.
        #[arg(long)]
        headed: bool,
        /// Pause for manual login in the temporary browser before inspecting any UI.
        #[arg(long)]
        sign_in: bool,
        /// Exchange driver JSON Lines with a parent-owned browser fixture.
        #[arg(long, conflicts_with_all = ["sign_in", "headed"])]
        driver_stdio: bool,
        #[arg(long, value_enum, default_value = "inference")]
        planner: Planner,
        /// Emit main.yaml, model.yaml and web.yaml for a simple modular seed.
        #[arg(long)]
        split_web: bool,
    },
    /// Drive an installed app with Explorer on a paired iPhone or iPad.
    Ios {
        #[command(flatten)]
        run: Run,
        #[command(flatten)]
        device: driver::Device,
    },
    /// Print the app's tabs or a task's scoped controls once, without inference or actions.
    InspectIos {
        #[command(flatten)]
        device: driver::Device,
        /// Limit the preview to the labels in this task. Defaults to tabs.
        task: Option<PathBuf>,
    },
    /// Replay the saved observations and decisions without a driver or network.
    Verify {
        out: PathBuf,
        /// The same input product used for reconciliation.
        #[arg(long)]
        seed: Option<PathBuf>,
        /// Verify the modular output selected when recording.
        #[arg(long)]
        split_web: bool,
    },
    /// Combine recorded visual journeys in a new offline review folder.
    Review {
        /// Run or review folders containing visuals.json.
        #[arg(required = true)]
        archives: Vec<PathBuf>,
        /// A reviewed product to show alongside the captures.
        #[arg(long)]
        spec: Option<PathBuf>,
        /// New folder for review.html and its local images and records.
        #[arg(long)]
        out: PathBuf,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum Planner {
    Inference,
    SingleChoice,
    Ordered,
    Discover,
}

impl Planner {
    fn id(self) -> &'static str {
        match self {
            Self::Inference => "inference",
            Self::SingleChoice => "single-choice",
            Self::Ordered => "ordered",
            Self::Discover => "discover",
        }
    }
}

#[derive(Args)]
struct CheckTask {
    task: PathBuf,
    #[arg(long)]
    seed: Option<PathBuf>,
    #[arg(long, value_enum, default_value = "inference")]
    planner: Planner,
    #[arg(long, default_value_t = 12, value_parser = clap::value_parser!(u8).range(1..=64))]
    max_steps: u8,
    #[arg(long, default_value_t = 16, value_parser = clap::value_parser!(u8).range(1..=128))]
    max_requests: u8,
}

struct Preparation<'a> {
    task: &'a Path,
    seed: Option<&'a Path>,
    platform: task::Platform,
    planner: Planner,
    max_steps: u8,
    max_requests: u8,
    base_url: Option<&'a str>,
    model: Option<&'a str>,
    reasoning_effort: Option<Effort>,
}

struct Prepared {
    task: task::Task,
    seed: Option<Value>,
    settings: explore::Settings,
}

impl CheckTask {
    fn preparation(&self) -> Preparation<'_> {
        Preparation {
            task: &self.task,
            seed: self.seed.as_deref(),
            platform: task::Platform::Web,
            planner: self.planner,
            max_steps: self.max_steps,
            max_requests: self.max_requests,
            base_url: None,
            model: None,
            reasoning_effort: None,
        }
    }
}

enum PlannerModel {
    Inference(Inference),
    SingleChoice(model::SingleChoice),
    Discover(model::Discover),
}

impl Model for PlannerModel {
    fn complete(&mut self, request: &Value) -> Result<model::Answer> {
        match self {
            Self::Inference(model) => model.complete(request),
            Self::SingleChoice(model) => model.complete(request),
            Self::Discover(model) => model.complete(request),
        }
    }
}

#[derive(Args)]
struct Run {
    /// YAML task with product, goal and permitted controls.
    task: PathBuf,
    /// Reconcile a product entry or package directory.
    #[arg(long)]
    seed: Option<PathBuf>,
    /// New directory for the run archive, report and compiled product.
    #[arg(long)]
    out: PathBuf,
    /// Save local viewport images and an offline flow viewer. Images can contain private content.
    #[arg(long)]
    screenshots: bool,
    /// Local OpenAI-compatible base URL, including /v1.
    #[arg(long)]
    base_url: Option<String>,
    #[arg(long)]
    model: Option<String>,
    #[arg(long, value_enum)]
    reasoning_effort: Option<Effort>,
    /// Maximum number of actions, including waits.
    #[arg(long, default_value_t = 12, value_parser = clap::value_parser!(u8).range(1..=64))]
    max_steps: u8,
    /// Maximum calls including the final review.
    #[arg(long, default_value_t = 16, value_parser = clap::value_parser!(u8).range(1..=128))]
    max_requests: u8,
}

fn seed(path: Option<&Path>) -> Result<Option<Value>> {
    path.map(|p| {
        let entry = if p.is_dir() {
            p.join("main.yaml")
        } else {
            p.into()
        };
        Ok(Spec::load(&entry)?.state().clone())
    })
    .transpose()
}

fn read_task(path: &Path) -> Result<task::Task> {
    let value = spec::read_yaml(path)?;
    ensure!(
        value.get("plan").is_none(),
        "Embedded plan is not supported in live task YAML; move it to the sibling .plan.json file and use --planner ordered"
    );
    serde_json::from_value(value).context("Invalid task")
}

impl Preparation<'_> {
    fn prepare(self) -> Result<Prepared> {
        let mut task = read_task(self.task)?;
        if matches!(self.planner, Planner::Ordered) {
            task.plan = Some(task_file::ordered_plan(self.task)?);
        }
        let seed = seed(self.seed)?;
        task.check(self.platform, seed.as_ref())?;
        let ordered = matches!(self.planner, Planner::Ordered);
        let discover = matches!(self.planner, Planner::Discover);
        ensure!(
            ordered == task.plan.is_some(),
            "Only ordered planner accepts and requires a plan"
        );
        let local = matches!(
            self.planner,
            Planner::SingleChoice | Planner::Ordered | Planner::Discover
        );
        if local {
            ensure!(
                self.base_url.is_none() && self.model.is_none() && self.reasoning_effort.is_none(),
                "Local planners do not accept inference options"
            );
            ensure!(
                discover || (task.goal.is_some() && task.expect.is_some()),
                "Single-choice planner requires goal and expect"
            );
        }
        let settings = explore::Settings {
            policy: if discover {
                explore::Policy::V5
            } else if ordered {
                explore::Policy::V4
            } else {
                explore::Policy::CURRENT
            },
            platform: self.platform,
            model: if discover {
                "discover".into()
            } else if ordered {
                "ordered".into()
            } else if local {
                "single-choice".into()
            } else {
                self.model.unwrap_or("deepseek-v4-flash").to_owned()
            },
            effort: self.reasoning_effort.unwrap_or(Effort::Disabled),
            max_steps: if discover {
                self.max_steps.min(8)
            } else {
                self.max_steps
            },
            max_requests: if discover {
                self.max_requests.min(10)
            } else {
                self.max_requests
            },
        };
        settings.check_task(&task)?;
        Ok(Prepared {
            task,
            seed,
            settings,
        })
    }
}

impl Run {
    fn preparation(&self, platform: task::Platform, planner: Planner) -> Preparation<'_> {
        Preparation {
            task: &self.task,
            seed: self.seed.as_deref(),
            platform,
            planner,
            max_steps: self.max_steps,
            max_requests: self.max_requests,
            base_url: self.base_url.as_deref(),
            model: self.model.as_deref(),
            reasoning_effort: self.reasoning_effort,
        }
    }

    fn execute(
        self,
        platform: task::Platform,
        planner: Planner,
        protocol: bool,
        split_web: bool,
        open: impl FnOnce(&task::Task) -> Result<Box<dyn Driver>>,
    ) -> Result<u8> {
        ensure!(
            !self.out.try_exists()?,
            "Choose a new output directory to preserve previous runs"
        );
        if split_web {
            split::validate(self.seed.as_deref(), &self.out, false)?;
        }
        let Prepared {
            mut task,
            seed,
            settings,
        } = self.preparation(platform, planner).prepare()?;
        let discover = matches!(planner, Planner::Discover);
        let local = matches!(
            planner,
            Planner::SingleChoice | Planner::Ordered | Planner::Discover
        );
        let mut inference = if discover {
            PlannerModel::Discover(model::Discover)
        } else if local {
            PlannerModel::SingleChoice(model::SingleChoice)
        } else {
            PlannerModel::Inference(Inference::new(self.base_url)?)
        };
        let inputs = task.take_inputs();
        let mut driver = open(&task)?;
        let mut live = driver::Live::new(&mut *driver, inputs);
        if self.screenshots {
            live.record();
        }
        let mut run = explore::run(task, settings, &mut inference, &mut live)?;
        run.screenshots = live.frames(&run.visits)?;
        driver.finish()?;
        drop(driver);
        package::publish_output(
            &self.out,
            seed.as_ref(),
            self.seed.as_deref(),
            &run,
            false,
            protocol,
            split_web,
        )
    }
}

fn main() -> Result<ExitCode> {
    let status = match Cli::parse() {
        Cli::CheckTask(check) => {
            check
                .preparation()
                .prepare()
                .map_err(|_| anyhow::anyhow!("Task validation failed"))?;
            println!("Task valid: platform=web planner={}", check.planner.id());
            0
        }
        Cli::Web {
            run,
            url,
            headed,
            sign_in,
            driver_stdio,
            planner,
            split_web,
        } => {
            let screenshots = run.screenshots;
            run.execute(
                task::Platform::Web,
                planner,
                driver_stdio,
                split_web,
                |task| {
                    if driver_stdio {
                        return Ok(Box::new(driver::Web::stdio(&url, task, screenshots)?));
                    }
                    Ok(Box::new(driver::Web::open(
                        &url,
                        headed,
                        sign_in,
                        task,
                        screenshots,
                    )?))
                },
            )?
        }
        Cli::Ios { run, device } => run.execute(
            task::Platform::Ios,
            Planner::Inference,
            false,
            false,
            |task| Ok(Box::new(driver::Ios::open(&device, Some(task))?)),
        )?,
        Cli::InspectIos { device, task } => {
            let mut task = task.as_deref().map(read_task).transpose()?;
            if let Some(task) = &task {
                task.check_scope()?;
            }
            let mut driver = driver::Ios::open(&device, task.as_ref())?;
            let nodes = if let Some(task) = &mut task {
                let mut live = driver::Live::new(&mut driver, task.take_inputs());
                explore::Surface::start(&mut live, task)?
            } else {
                driver.observe()?
            };
            driver.finish()?;
            println!("{}", serde_json::to_string_pretty(&nodes)?);
            0
        }
        Cli::Verify {
            out,
            seed: source,
            split_web,
        } => {
            if split_web {
                split::validate(source.as_deref(), &out, true)?;
            }
            let saved = serde_json::from_slice(&fs::read(out.join("run.json"))?)?;
            let seed = seed(source.as_deref())?;
            let run = explore::verify(saved, seed.as_ref())?;
            package::publish_output(
                &out,
                seed.as_ref(),
                source.as_deref(),
                &run,
                true,
                false,
                split_web,
            )?
        }
        Cli::Review {
            archives,
            spec,
            out,
        } => {
            visual::combine(&archives, spec.as_deref(), &out)?;
            0
        }
    };
    Ok(ExitCode::from(status))
}
