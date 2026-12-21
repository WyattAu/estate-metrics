//! estate-metrics CLI: collect metric families and render README blocks.
//!
//! Exit codes: 0 success; 1 drift or invalid input; 2 upstream failure
//! (an error envelope is still written).

mod collectors;
mod output;
mod upstream;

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
        /// Output file; stdout when omitted.
        #[arg(short, long)]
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
    Docs,
    Git,
    Graph,
    Size,
    Security,
    All,
}

#[derive(Subcommand)]
enum RenderCmd {
    /// Render the managed block from a snapshot envelope.
    Readme {
        readme: PathBuf,
        #[arg(long)]
        snapshot: PathBuf,
        /// Exit 1 when the block is stale instead of writing.
        #[arg(long)]
        check: bool,
        #[arg(long)]
        detail_url: Option<String>,
        /// Show open advisory ids (private surfaces only).
        #[arg(long)]
        include_advisory_ids: bool,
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
        Command::Collect {
            family,
            repo,
            slug,
            now,
            crates_file,
            runs_file,
            audit_file,
            artifacts,
            out,
        } => {
            let repo_s = repo.display().to_string();
            let crates = load(&crates_file);
            let runs = load(&runs_file);
            let audit = load(&audit_file);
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
    };
    std::process::exit(code);
}
