//! `check tui`: the checks that tell whether the terminal apps work.
//!
//! For every TUI package: typecheck, lint and format check. For every app: it must
//! draw at a full console size without crashing (on every distro, for an app that is
//! told its distro); the install screen's docs must also draw, on every
//! distro, at the size their pane really has on each console (the docs at their
//! page); snapshots under an app's `snapshots/[<distro>/]<columns>x<rows>/<page>.txt`
//! must match, at sizes the app is really shown at; and each app's declared story
//! (keys typed in turn, text the screens must show) must hold. A real story (`"real":
//! true`, the real tools on a live system) is only parsed here; the install scenario's
//! `--driver ui` replays it (`install_tests::story`).

use anyhow::{Context, Result, bail};
use regex::Regex;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use super::inspect::{CaptureError, LiveCapture, Shot, Size, Wait, capture};
use super::{Launch, Tools};
use crate::cli::{Distro, INSPECT_SIZE, INSPECT_WAIT};
use install_tests::pty::parse_keys;
use distro_builder::tui_apps::{Story, StoryStep, TuiApp, Workspace};
use distro_contract::install_ux::{DOCS, DOCS_PAGE, DOCS_PANE};

/// Console sizes the install screen runs on. The live media force no display mode, so
/// the console is the panel's preferred mode in fbcon cells (8x16, or 16x32 on a large
/// panel): a serial terminal (80x24), 1024x768 (128x48), 2560x1440 (160x45, 16x32 font),
/// 1280x800 (160x50, QEMU virtio-gpu's own default), 1280x1024 (160x64), 1366x768
/// (170x48), and 1080p or 4K with the 16x32 font (240x67). The smallest grid that is
/// not serial is 128 columns by 45 rows.
const CONSOLES: &[(u16, u16)] =
    &[(80, 24), (128, 48), (160, 45), (160, 50), (160, 64), (170, 48), (240, 67)];
const FULL: Size = Size {
    columns: INSPECT_SIZE.0,
    rows: INSPECT_SIZE.1,
};
const WAIT: Wait = Wait {
    timeout: std::time::Duration::from_secs(INSPECT_WAIT),
};
/// Screens that mean the app is broken even though it is still running. (A crash
/// exits non-zero, which a capture already reports.)
const BROKEN: &[&str] = &["Terminal too small", "Invalid hook call"];

pub fn run(bless: bool, skip_scripts: bool) -> Result<()> {
    let root = crate::util::repo::repo_root()?;
    crate::tasks::check::install_js_workspace(&root)?;
    let workspace = Workspace::load(&root)?;
    let distros = Distro::all()?;
    let mut failed = Vec::new();
    let mut step = |name: String, result: Result<()>| match result {
        Ok(()) => eprintln!("[ok]   {name}"),
        Err(e) => {
            eprintln!("[FAIL] {name}: {e:#}");
            failed.push(name);
        }
    };

    if !skip_scripts {
        let mut script_jobs: Vec<(String, (std::path::PathBuf, &'static str))> = Vec::new();
        for dir in &workspace.packages {
            let name = dir.strip_prefix(&root).unwrap_or(dir).display().to_string();
            // Only the scripts the package defines, as the sweep does: a
            // package dropping one must not fail here while passing there.
            let defined = crate::tasks::check::package_scripts(dir).ok();
            for script in ["typecheck", "lint", "format:check"] {
                if defined
                    .as_ref()
                    .is_none_or(|defined| defined.iter().any(|s| s == script))
                {
                    script_jobs.push((format!("{script} {name}"), (dir.clone(), script)));
                }
            }
        }
        for (name, res) in run_parallel_jobs(script_jobs, |(_, (dir, script))| bun_run(dir, script)) {
            step(name, res);
        }
    }

    step(
        "install screen apps".to_string(),
        distro_builder::install_ux::Screen::resolve(&workspace).map(drop),
    );
    enum CheckJob<'a> {
        Render(&'a Launch<'a>, Vec<String>, Size),
        RealStory(&'a Story),
        Story(&'a Launch<'a>, &'a Story),
        Snapshots(&'a Launch<'a>, std::path::PathBuf, Option<&'a Distro>),
    }
    let mut launches: Vec<(&TuiApp, Option<Launch>)> = Vec::with_capacity(workspace.apps.len());
    for app in &workspace.apps {
        match Launch::new(&root, app, Tools::StandIns) {
            Ok(launch) => launches.push((app, Some(launch))),
            Err(e) => {
                step(format!("prepare {}", app.name), Err(e));
                launches.push((app, None));
            }
        }
    }
    let mut jobs: Vec<(String, CheckJob<'_>)> = Vec::new();
    for (app, launch_opt) in &launches {
        let Some(launch) = launch_opt.as_ref() else {
            continue;
        };
        let name = &app.name;
        let told = told_distro(app);
        for distro in if told { &distros[..] } else { &[] } {
            let args = launch.distro_args(distro);
            jobs.push((
                format!("render {name} on {} {}x{}", distro.id(), FULL.columns, FULL.rows),
                CheckJob::Render(launch, args, FULL),
            ));
        }
        if !told {
            jobs.push((
                format!("render {name} {}x{}", FULL.columns, FULL.rows),
                CheckJob::Render(launch, Vec::new(), FULL),
            ));
        }
        let docs_pane = (name == DOCS).then_some(1);
        for (pane, distro) in docs_pane.into_iter().flat_map(|pane| distros.iter().map(move |d| (pane, d))) {
            let mut args = launch.distro_args(distro);
            args.extend([DOCS_PANE.to_string(), app.page_arg()?.to_string(), DOCS_PAGE.to_string()]);
            for &(columns, rows) in CONSOLES {
                let (pane_columns, pane_rows) = install_split_pane::pane_sizes(columns, rows)[pane];
                let size = Size {
                    columns: pane_columns,
                    rows: pane_rows,
                };
                jobs.push((
                    format!("render {name} in {}'s install screen on a {columns}x{rows} console ({pane_columns}x{pane_rows})", distro.id()),
                    CheckJob::Render(launch, args.clone(), size),
                ));
            }
        }
        for story_spec in &app.inspect.stories {
            if story_spec.real {
                // Real tools on a live system only: parsed here, replayed by
                // `cargo xtask test install <distro> --driver ui`.
                jobs.push((
                    format!("real story {name}: {} (parsed, not replayed)", story_spec.name),
                    CheckJob::RealStory(story_spec),
                ));
                continue;
            }
            jobs.push((
                format!("story {name}: {}", story_spec.name),
                CheckJob::Story(launch, story_spec),
            ));
        }
        let snapshots = app.dir.join("snapshots");
        if snapshots.is_dir() {
            if told {
                for distro in &distros {
                    jobs.push((
                        format!("snapshots {name} on {}", distro.id()),
                        CheckJob::Snapshots(launch, snapshots.join(distro.id()), Some(distro)),
                    ));
                }
            } else {
                jobs.push((
                    format!("snapshots {name}"),
                    CheckJob::Snapshots(launch, snapshots, None),
                ));
            }
        }
    }
    for (name, res) in run_parallel_jobs(jobs, |(_, job)| match job {
        CheckJob::Render(launch, args, size) => render(launch, &args, *size),
        CheckJob::RealStory(spec) => install_tests::story::check_real(spec),
        CheckJob::Story(launch, spec) => story(launch, spec),
        CheckJob::Snapshots(launch, dir, distro) => compare_snapshots(launch, &dir, *distro, bless),
    }) {
        step(name, res);
    }

    if !failed.is_empty() {
        bail!("{} check(s) failed: {}", failed.len(), failed.join(", "));
    }
    Ok(())
}

/// Run independent `(label, job)` items across `min(cpus, 8)` worker threads
/// and return `(label, Result)` in deterministic input order.
fn run_parallel_jobs<J, F>(jobs: Vec<(String, J)>, run: F) -> Vec<(String, Result<()>)>
where
    J: Send + Sync,
    F: Fn(&(String, J)) -> Result<()> + Sync,
{
    if jobs.is_empty() {
        return Vec::new();
    }
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 8)
        .min(jobs.len());
    let next = AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<Result<()>>>> = (0..jobs.len()).map(|_| Mutex::new(None)).collect();
    std::thread::scope(|s| {
        for _ in 0..workers {
            let jobs = &jobs;
            let next = &next;
            let slots = &slots;
            let run = &run;
            s.spawn(move || loop {
                let idx = next.fetch_add(1, Ordering::Relaxed);
                if idx >= jobs.len() {
                    break;
                }
                let res = run(&jobs[idx]);
                *slots[idx].lock().unwrap_or_else(|e| e.into_inner()) = Some(res);
            });
        }
    });
    jobs.into_iter()
        .zip(slots)
        .map(|((name, _), slot)| {
            let res = slot
                .into_inner()
                .unwrap_or_else(|e| e.into_inner())
                .unwrap_or_else(|| Err(anyhow::anyhow!("check worker did not produce a result")));
            (name, res)
        })
        .collect()
}

/// Whether the app is told which distro it runs on (its manifest declares the flags).
fn told_distro(app: &TuiApp) -> bool {
    app.distro_args.os_name.is_some() || app.distro_args.shell.is_some()
}

fn bun_run(dir: &Path, script: &str) -> Result<()> {
    let output = Command::new("bun")
        .current_dir(dir)
        .args(["run", script])
        .output()
        .with_context(|| format!("running bun run {script}"))?;
    if !output.status.success() {
        let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&output.stderr));
        let tail: Vec<&str> = text.lines().rev().take(20).collect();
        bail!("{}", tail.into_iter().rev().collect::<Vec<_>>().join("\n"));
    }
    Ok(())
}

fn render(launch: &Launch, args: &[String], size: Size) -> Result<()> {
    let shot = capture(launch, args, &[], &[], size, WAIT).map_err(capture_error)?;
    healthy(&shot)
}

fn healthy(shot: &Shot) -> Result<()> {
    if let Some(marker) = BROKEN.iter().find(|marker| shot.plain.contains(*marker)) {
        bail!("the screen shows '{marker}':\n{}", shot.plain);
    }
    Ok(())
}

fn capture_error(error: CaptureError) -> anyhow::Error {
    match error.shot {
        Some(shot) => anyhow::anyhow!("{}\nscreen:\n{}", error.message, shot.plain),
        None => anyhow::anyhow!(error.message),
    }
}

/// Runs the story: the screen must be healthy after its keys, and show each step's
/// expected text once that step's keys are typed.
fn story(launch: &Launch, spec: &Story) -> Result<()> {
    let start = launch.start(Some(spec), None)?;
    // One session for the whole story: each step's keys are pressed once,
    // as the story goes, instead of respawning the app and replaying
    // every key so far at each checked step (thousands of wasted settles).
    let mut live =
        LiveCapture::start(launch, &start.args, &start.env, FULL, WAIT).map_err(capture_error)?;
    let checked = (|| -> Result<()> {
        let mut typed = String::new();
        let last = spec.steps.len().saturating_sub(1);
        if spec.steps.is_empty() {
            let shot = live.press(&[], &StoryStep::default()).map_err(capture_error)?;
            return healthy(&shot);
        }
        for (index, step) in spec.steps.iter().enumerate() {
            let expect = step.expect.as_deref().map(|text| start.fill(text)).transpose()?;
            let step = &StoryStep { expect, ..step.clone() };
            let keys = parse_keys(&step.keys)?;
            typed.push_str(&step.keys);
            let shot = live.press(&keys, step).map_err(capture_error)?;
            if let Some(secret) = &step.no_file_holds
                && let Some(file) = start.file_holding(secret)? {
                    bail!("step {} (keys so far '{typed}'): {} holds '{secret}'", index + 1, file.display());
                }
            if step.expect.is_none() && index != last {
                continue;
            }
            healthy(&shot)?;
            if let Some(expect) = &step.expect
                && !install_tests::story::shows(&shot.plain, expect) {
                    bail!(
                        "step {} (keys so far '{typed}'): expected '{expect}' on screen:\n{}",
                        index + 1,
                        shot.plain
                    );
                }
        }
        Ok(())
    })();
    // The story's own verdict wins over a teardown failure: a failed
    // assertion must not be masked by the kill/reap also failing.
    let finish_err = live.finish().err().map(capture_error);
    match (checked, finish_err) {
        (Err(e), Some(f)) => bail!("{e:#}; teardown also failed: {f:#}"),
        (Err(e), None) => Err(e),
        (Ok(()), Some(f)) => Err(f),
        (Ok(()), None) => Ok(()),
    }
}

/// `<dir>/<columns>x<rows>/<page>.txt`: render each page at that size (on `distro`)
/// and compare. A size the app is not shown at (the full size, or for the docs a pane
/// size of a console) is stale.
fn compare_snapshots(launch: &Launch, dir: &Path, distro: Option<&Distro>, bless: bool) -> Result<()> {
    let app = launch.app;
    let masks = app
        .inspect
        .mask
        .iter()
        .map(|pattern| Regex::new(pattern).with_context(|| format!("mask '{pattern}'")))
        .collect::<Result<Vec<_>>>()?;
    let mask = |text: &str| {
        masks
            .iter()
            .fold(text.to_string(), |text, re| re.replace_all(&text, "<masked>").into_owned())
    };
    let mut shown = vec![(FULL.columns, FULL.rows)];
    if app.name == DOCS {
        shown.extend(CONSOLES.iter().map(|&(columns, rows)| install_split_pane::docs_pane_size(columns, rows)));
    }
    let distro_args = distro.map(|distro| launch.distro_args(distro)).unwrap_or_default();
    let page_arg = app.page_arg()?.to_string();
    let mut mismatches = Vec::new();
    let mut sizes: Vec<_> = fs::read_dir(dir)
        .with_context(|| format!("reading '{}'", dir.display()))?
        .collect::<std::io::Result<_>>()?;
    sizes.sort_by_key(|entry| entry.file_name());
    for size_dir in sizes {
        let size_name = size_dir.file_name().to_string_lossy().into_owned();
        let size = parse_size(&size_name)
            .with_context(|| format!("snapshot directory '{size_name}' is not <columns>x<rows>"))?;
        if !shown.contains(&(size.columns, size.rows)) {
            let shown: Vec<String> = shown.iter().map(|(c, r)| format!("{c}x{r}")).collect();
            bail!(
                "snapshots at {size_name}, a size {} is not shown at (it is at {}): move them",
                app.name,
                shown.join(", ")
            );
        }
        let mut pages: Vec<_> = fs::read_dir(size_dir.path())?.collect::<std::io::Result<_>>()?;
        pages.sort_by_key(|entry| entry.file_name());
        for page_file in pages {
            let path = page_file.path();
            if path.extension().and_then(|e| e.to_str()) != Some("txt") {
                continue;
            }
            let Some(page) = path.file_stem().and_then(|s| s.to_str()).map(str::to_string) else {
                continue;
            };
            let args = [distro_args.clone(), vec![page_arg.clone(), page.clone()]].concat();
            let shot = capture(launch, &args, &[], &[], size, WAIT).map_err(capture_error)?;
            let actual = format!("{}\n", mask(&shot.plain));
            if bless {
                fs::write(&path, &actual)?;
                continue;
            }
            let expected = fs::read_to_string(&path)?;
            if expected != actual {
                mismatches.push(format!(
                    "{size_name}/{page}.txt:\n{}",
                    line_diff(&expected, &actual)
                ));
            }
        }
    }
    if !mismatches.is_empty() {
        bail!(
            "{} snapshot(s) differ (rerun with --bless to accept):\n{}",
            mismatches.len(),
            mismatches.join("\n")
        );
    }
    Ok(())
}

fn parse_size(name: &str) -> Option<Size> {
    let (columns, rows) = name.split_once('x')?;
    Some(Size {
        columns: columns.parse().ok()?,
        rows: rows.parse().ok()?,
    })
}

/// The lines that differ, as `-expected` / `+actual` pairs.
fn line_diff(expected: &str, actual: &str) -> String {
    let (e, a): (Vec<&str>, Vec<&str>) = (expected.lines().collect(), actual.lines().collect());
    let mut out = String::new();
    for i in 0..e.len().max(a.len()) {
        let (x, y) = (e.get(i).copied(), a.get(i).copied());
        if x != y {
            out.push_str(&format!("  line {}:\n  -{}\n  +{}\n", i + 1, x.unwrap_or(""), y.unwrap_or("")));
        }
    }
    out
}
