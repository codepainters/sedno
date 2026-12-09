use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use time::macros::format_description;
use time::OffsetDateTime;

fn main() {
    embuild::espidf::sysenv::output();
    rerun_triggers();
    build_web();
    println!("cargo:rustc-env=SEDNO_VERSION={}", version());
    let time = build_time();
    let (date, clock) = utc(time);
    // Unix seconds for comparing builds, and the app descriptor's strings.
    println!("cargo:rustc-env=SEDNO_BUILD_TIME={time}");
    println!("cargo:rustc-env=SEDNO_BUILD_DATE={date}");
    println!("cargo:rustc-env=SEDNO_BUILD_CLOCK={clock}");
}

/// Edits to the sources, a commit, a checkout or staging all rerun this script,
/// so the version and build time follow them. A build without changes keeps both.
fn rerun_triggers() {
    for path in [
        "src",
        // Not all of web/: node_modules would be scanned too.
        "web/src",
        "web/build.mjs",
        "web/package-lock.json",
        "Cargo.toml",
        "../core/src",
        "../core/Cargo.toml",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    if let Some(git_dir) = git(&["rev-parse", "--absolute-git-dir"]) {
        // HEAD itself doesn't change on a commit, but its log does.
        for file in ["HEAD", "logs/HEAD", "index"] {
            println!("cargo:rerun-if-changed={git_dir}/{file}");
        }
    }
    println!("cargo:rerun-if-env-changed=SOURCE_DATE_EPOCH");
}

/// Bundles web/src into `$OUT_DIR/index.html.gz`, which http.rs embeds.
fn build_web() {
    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR is set by cargo");
    if !Path::new("web/node_modules").is_dir() {
        panic!("web/node_modules is missing: run `npm ci` in fw/firmware/web");
    }
    let status = Command::new("node")
        .args(["web/build.mjs", &out_dir])
        .status()
        .unwrap_or_else(|e| panic!("can't run node for web/build.mjs (is Node.js installed?): {e}"));
    if !status.success() {
        panic!("web/build.mjs failed: {status}");
    }
}

/// `SOURCE_DATE_EPOCH` for reproducible builds, otherwise now.
fn build_time() -> u64 {
    std::env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs())
        })
}

/// "YYYY-MM-DD" and "HH:MM:SS" in UTC.
fn utc(time: u64) -> (String, String) {
    let t = OffsetDateTime::from_unix_timestamp(time as i64).expect("build time in range");
    let date = t.format(format_description!("[year]-[month]-[day]"));
    let clock = t.format(format_description!("[hour]:[minute]:[second]"));
    (date.expect("formattable"), clock.expect("formattable"))
}

/// "0.1.0+e502521", with "-dirty" when the firmware sources have uncommitted
/// changes, or just the package version when git isn't available.
fn version() -> String {
    let package = env!("CARGO_PKG_VERSION");
    let Some(hash) = git(&["rev-parse", "--short=7", "HEAD"]) else {
        return package.into();
    };
    // Only the firmware's own sources count: a modified PCB file elsewhere in the
    // repository doesn't make the firmware dirty. `--no-optional-locks` keeps
    // `git status` from rewriting the index, which would rerun this script.
    let status = git(&["status", "--porcelain", "--", "../core", "."]);
    let dirty = status.is_none_or(|s| !s.is_empty());
    format!("{package}+{hash}{}", if dirty { "-dirty" } else { "" })
}

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("--no-optional-locks")
        .args(args)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}
