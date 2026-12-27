//! estate-metrics CLI: collect metric families and render README blocks.
//!
//! Exit codes: 0 success; 1 drift or invalid input; 2 upstream failure
//! (an error envelope is still written).

pub(crate) mod collectors;
pub(crate) mod output;
pub(crate) mod report;
pub(crate) mod ship;
pub(crate) mod upstream;

use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(name = "estate-metrics", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Collect metric families for one repo.
    Collect {
        #[arg(value_enum)]
        family: Family,
        #[arg(long)]
        repo: PathBuf,
        /// OWNER/REPO slug (required for ci and all).
        #[arg(long)]
        slug: Option<String>,
        /// Injected clock for reproducible output.
        #[arg(long)]
        now: Option<String>,
        /// Recorded crates.io response (offline replay).
        #[arg(long)]
        crates_file: Option<PathBuf>,
        /// Recorded `gh run list --json` array (offline replay).
        #[arg(long)]
        runs_file: Option<PathBuf>,
        /// Recorded `cargo audit --json` output (offline replay).
        #[arg(long)]
        audit_file: Option<PathBuf>,
        /// Existing build-artifact directory for the size family
        /// (default: <repo>/target/release).
        #[arg(long)]
        artifacts: Option<PathBuf>,
        /// Competitor set as crate:github-slug pairs, comma-separated
        /// (competitors family).
        /// Competitor set as crate:github-slug pairs, comma-separated
        /// (competitors family).
        #[arg(long, value_delimiter = ',')]
        competitors: Vec<String>,
        /// Warehouse API base for trend-history embedding (default: the
        /// estate-metrics worker). The snapshot embeds per-metric series
        /// so README blocks can chart trends.
        #[arg(
            long,
            default_value = "https://estate-metrics-worker.wyatt-au.workers.dev/api/estate"
        )]
        history_api: String,
        /// Output file; stdout when omitted.
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Emit idempotent warehouse SQL for a snapshot envelope.
    Ship {
        #[arg(long)]
        snapshot: PathBuf,
        /// Write SQL here instead of stdout.
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Render a markdown report of every repo's latest metrics
    Report {
        /// Read API base (estate-metrics worker)
        #[arg(
            long,
            default_value = "https://estate-metrics-worker.wyatt-au.workers.dev/api/estate"
        )]
        api: String,
        /// Write markdown here (stdout when omitted)
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Render or check a README managed block.
    Render {
        #[command(subcommand)]
        what: RenderCmd,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum Family {
    Cargo,
    Ci,
    Code,
    Competitors,
    Docs,
    Git,
    Graph,
    Platform,
    Size,
    Security,
    Bench,
    Progress,
    Secrets,
    All,
}

#[derive(Subcommand)]
enum RenderCmd {
    /// Render the managed block (or a full README from readme.toml).
    Readme {
        readme: PathBuf,
        #[arg(long)]
        snapshot: PathBuf,
        /// Structured metadata; when given, the whole README is rendered
        /// from it plus --template instead of splicing the managed block.
        #[arg(long)]
        toml: Option<PathBuf>,
        /// Markdown template for --toml mode (default: the built-in one).
        #[arg(long)]
        template: Option<PathBuf>,
        /// Exit 1 when the block is stale instead of writing.
        #[arg(long)]
        check: bool,
        #[arg(long)]
        detail_url: Option<String>,
        /// Show open advisory ids (private surfaces only).
        #[arg(long)]
        include_advisory_ids: bool,
    },
    /// Print the Documentation table from an estate.docs.index envelope.
    Docs {
        #[arg(long)]
        index: PathBuf,
        /// Prefix for relative doc paths (e.g. a GitHub blob URL).
        #[arg(long)]
        base_url: Option<String>,
    },
}

fn load_file(path: &Option<PathBuf>) -> Result<Option<serde_json::Value>, String> {
    match path {
        None => Ok(None),
        Some(p) => {
            let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))
        }
    }
}

fn load(path: &Option<PathBuf>) -> Option<serde_json::Value> {
    match load_file(path) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("estate-metrics: {e}");
            std::process::exit(1);
        }
    }
}

fn main() {
    let cli = Cli::parse();
    let code = match cli.command {
        Command::Ship { snapshot, out } => {
            let text = match std::fs::read_to_string(&snapshot) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("estate-metrics: {}: {e}", snapshot.display());
                    std::process::exit(1);
                }
            };
            let env: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
            match ship::snapshot_sql(&env) {
                Ok(sql) => {
                    match out {
                        Some(path) => {
                            if let Err(e) = std::fs::write(&path, sql) {
                                eprintln!("estate-metrics: {}: {e}", path.display());
                                std::process::exit(1);
                            }
                            println!("shipped: {}", path.display());
                        }
                        None => print!("{sql}"),
                    }
                    0
                }
                Err(e) => {
                    eprintln!("estate-metrics: {e}");
                    1
                }
            }
        }
        Command::Report { api, out } => match report::fetch_all(&api) {
            Ok(map) => {
                let md = report::render(&map);
                match out {
                    Some(p) => {
                        if let Err(e) = std::fs::write(p, md) {
                            eprintln!("estate-metrics: {e}");
                            std::process::exit(1);
                        }
                    }
                    None => print!("{md}"),
                }
                0
            }
            Err(e) => {
                eprintln!("estate-metrics: {e}");
                1
            }
        },
        Command::Collect {
            family,
            repo,
            slug,
            now,
            crates_file,
            runs_file,
            audit_file,
            artifacts,
            competitors,
            history_api,
            out,
        } => {
            let repo_s = repo.display().to_string();
            let crates = load(&crates_file);
            let runs = load(&runs_file);
            let audit = load(&audit_file);
            let competitor_refs: Vec<(&str, &str)> = competitors
                .iter()
                .filter_map(|pair| pair.split_once(':'))
                .map(|(c, g)| (c.trim(), g.trim()))
                .collect();
            let result = match family {
                Family::Cargo => collectors::cargo::collect(&repo_s, crates, now.as_deref()),
                Family::Ci => slug
                    .as_deref()
                    .ok_or_else(|| "--slug is required for ci".to_string())
                    .and_then(|s| collectors::ci::collect_slug(s, runs, now.as_deref())),
                Family::Security => {
                    collectors::security::collect_repo(&repo_s, audit, now.as_deref())
                }
                Family::Code => collectors::code::collect(&repo_s, now.as_deref()),
                Family::Platform => collectors::platform::collect(&repo_s, now.as_deref()),
                Family::Competitors => {
                    let set: Vec<(&str, &str)> = competitors
                        .iter()
                        .filter_map(|pair| pair.split_once(':'))
                        .map(|(c, g)| (c.trim(), g.trim()))
                        .collect();
                    collectors::competitors::collect(
                        repo_s.split('/').next_back().unwrap_or(&repo_s),
                        &repo_s,
                        &set,
                        now.as_deref(),
                    )
                }
                Family::Docs => Ok(collectors::docs::collect(&repo_s, now.as_deref())),
                Family::Git => Ok(collectors::git::collect(&repo_s, now.as_deref())),
                Family::Graph => collectors::graph::collect(&repo_s, now.as_deref()),
                Family::Size => Ok(collectors::size::collect(
                    &repo_s,
                    artifacts
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .as_deref(),
                    now.as_deref(),
                )),
                Family::Bench => Ok(collectors::bench::collect(&repo_s, now.as_deref())),
                Family::Progress | Family::Secrets => {
                    Err("progress and secrets are collected via `collect all` only".to_string())
                }
                Family::All => slug
                    .as_deref()
                    .ok_or_else(|| "--slug is required for all".to_string())
                    .and_then(|s| {
                        collectors::all::collect(
                            &repo_s,
                            s,
                            crates,
                            runs,
                            audit,
                            artifacts
                                .as_ref()
                                .map(|p| p.display().to_string())
                                .as_deref(),
                            &competitor_refs,
                            Some(history_api.as_str()),
                            now.as_deref(),
                        )
                    }),
            };
            match result {
                Ok(env) => {
                    output::emit(&env, out.as_deref());
                    if env["data"]["status"] == "error" {
                        2
                    } else {
                        0
                    }
                }
                Err(e) => {
                    eprintln!("estate-metrics: {e}");
                    1
                }
            }
        }
        Command::Render {
            what:
                RenderCmd::Readme {
                    readme,
                    snapshot,
                    toml,
                    template,
                    check,
                    detail_url,
                    include_advisory_ids,
                },
        } => {
            let snap_text = match std::fs::read_to_string(&snapshot) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("estate-metrics: {}: {e}", snapshot.display());
                    std::process::exit(1);
                }
            };
            let env: serde_json::Value = serde_json::from_str(&snap_text).unwrap_or_default();
            let snap = match metrics_core::render::Snapshot::from_envelope(&env) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("estate-metrics: invalid snapshot: {e}");
                    std::process::exit(1);
                }
            };
            let block = match metrics_core::render_block(
                &snap,
                detail_url.as_deref(),
                include_advisory_ids,
            ) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("estate-metrics: {e}");
                    std::process::exit(1);
                }
            };
            if let Some(toml_path) = toml {
                let spec_text = match std::fs::read_to_string(&toml_path) {
                    Ok(t) => t,
                    Err(e) => {
                        eprintln!("estate-metrics: {}: {e}", toml_path.display());
                        std::process::exit(1);
                    }
                };
                let spec: metrics_core::ReadmeSpec = match toml::from_str(&spec_text) {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("estate-metrics: {}: {e}", toml_path.display());
                        std::process::exit(1);
                    }
                };
                let tpl = match &template {
                    Some(path) => match std::fs::read_to_string(path) {
                        Ok(t) => t,
                        Err(e) => {
                            eprintln!("estate-metrics: {}: {e}", path.display());
                            std::process::exit(1);
                        }
                    },
                    None => metrics_core::DEFAULT_TEMPLATE.to_string(),
                };
                let updated = metrics_core::render_template(&tpl, &spec, &block);
                let original = std::fs::read_to_string(&readme).unwrap_or_default();
                let code = if check {
                    if updated != original {
                        eprintln!("STALE: {}: rendered README is stale", readme.display());
                        1
                    } else {
                        println!("ok: {}", readme.display());
                        0
                    }
                } else {
                    match std::fs::write(&readme, updated) {
                        Ok(()) => {
                            println!("rendered: {}", readme.display());
                            0
                        }
                        Err(e) => {
                            eprintln!("estate-metrics: {}: {e}", readme.display());
                            1
                        }
                    }
                };
                code
            } else {
                let original = match std::fs::read_to_string(&readme) {
                    Ok(t) => t,
                    Err(e) => {
                        eprintln!("estate-metrics: {}: {e}", readme.display());
                        std::process::exit(1);
                    }
                };
                let updated = metrics_core::splice(&original, &block);
                if check {
                    if updated != original {
                        eprintln!(
                            "STALE: {}: managed block is stale; run render readme",
                            readme.display()
                        );
                        1
                    } else {
                        println!("ok: {}", readme.display());
                        0
                    }
                } else {
                    match std::fs::write(&readme, updated) {
                        Ok(()) => {
                            println!("rendered: {}", readme.display());
                            0
                        }
                        Err(e) => {
                            eprintln!("estate-metrics: {}: {e}", readme.display());
                            1
                        }
                    }
                }
            }
        }
        Command::Render {
            what: RenderCmd::Docs { index, base_url },
        } => {
            let text = match std::fs::read_to_string(&index) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("estate-metrics: {}: {e}", index.display());
                    std::process::exit(1);
                }
            };
            let env: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
            if env["kind"] != "estate.docs.index" {
                eprintln!(
                    "estate-metrics: {}: not an estate.docs.index envelope",
                    index.display()
                );
                std::process::exit(1);
            }
            for line in metrics_core::docs_table(&env, base_url.as_deref()) {
                println!("{line}");
            }
            0
        }
    };
    std::process::exit(code);
}
