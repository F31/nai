//! The workspace harness as a library.
//!
//! The check logic lives here, the CLI shell lives in `main.rs`. The split is
//! not cosmetic: `cargo xtask check --profile portable` runs workspace builds,
//! and on Windows the image that is currently executing cannot be relinked. With
//! the checks in a library the profile can test the harness without selecting —
//! and therefore without linking — the `nai-xtask` binary target.
pub mod deps;
pub mod frontend;
pub mod golden;
pub mod sbom;
pub mod schema;
pub mod secrets;

use std::{env, path::Path, process::Command};

/// The running package. Referenced instead of a literal so a rename cannot
/// leave the profile excluding a package that no longer exists.
pub const HARNESS: &str = env!("CARGO_PKG_NAME");

fn run(root: &Path, args: &[&str]) -> Result<(), String> {
    println!("cargo {}", args.join(" "));
    let status = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args(args)
        .current_dir(root)
        .status()
        .map_err(|error| format!("cannot run cargo: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("cargo {} failed: {status}", args.join(" ")))
    }
}

/// V4.8 RF01–04 engineering scope; does not grant any complete ACC acceptance.
fn workbench_checks(root: &Path) -> Result<(), String> {
    deps::check(root)?;
    schema::node(root, &["scripts/check-acceptance-registry.mjs"])?;
    run(
        root,
        &[
            "test",
            "-p",
            HARNESS,
            "--lib",
            "workbench_tests",
            "--locked",
        ],
    )?;
    // 元门控契约套件（2026-12-29 P6/P7 接入）：除 `descriptor.test.mjs` 外全部在 workbench 门控内执行。
    // `descriptor.test.mjs` 需要 protoc 3.21.12 与编译产物，已在 `schema::contracts`（CI contracts 套件）真正执行。
    schema::node(
        root,
        &[
            "--test",
            "tests/contracts/archived-evidence.test.mjs",
            "tests/contracts/archived-proposal.test.mjs",
            "tests/contracts/avatar-worker-steps.test.mjs",
            "tests/contracts/doc-links.test.mjs",
            "tests/contracts/foundation.test.mjs",
            "tests/contracts/gate-coverage.test.mjs",
            "tests/contracts/npm-scripts.test.mjs",
            "tests/contracts/pending-registration.test.mjs",
            "tests/contracts/personal-live-policy.test.mjs",
            "tests/contracts/personal-policy-migration-journal.test.mjs",
            "tests/contracts/preparation.test.mjs",
            "tests/contracts/publication.test.mjs",
            "tests/contracts/schema.test.mjs",
            "tests/contracts/spec-merge.test.mjs",
            "tests/contracts/step-config.test.mjs",
            "tests/contracts/step-overlap.test.mjs",
            "tests/contracts/step-target.test.mjs",
            "tests/contracts/tier-payment.test.mjs",
            "tests/contracts/workbench-ci.test.mjs",
            "tests/contracts/workbench-source.test.mjs",
            "tests/contracts/workflow-triggers.test.mjs",
            "tests/contracts/workflow.test.mjs",
            "tests/contracts/xtask-commands.test.mjs",
            "tests/platform/platform-matrix.test.mjs",
        ],
    )?;
    // 验收合同/预算（.mjs）与界面/跨语言编解码（.cjs）套件（2026-12-29 P9 接入）。
    // 三项跨语言编解码需要 NAI_CONTRACT_PYTHON，CI 在门控前装配并导出该解释器；
    // 缺席时它们按各自的 skip 条件跳过，不冒充已跑。
    schema::node(root, &["--test", "tests/acceptance/*.test.mjs"])?;
    schema::node(root, &["--test", "tests/acceptance/*.test.cjs"])?;
    // 域库单测不链接 Tauri；串行运行（danmaku_bridge 的端口探测使用实时时钟）。
    run(
        root,
        &[
            "test",
            "-p",
            "nai-studio",
            "--locked",
            "--",
            "--test-threads",
            "1",
        ],
    )?;
    run(root, &["test", "-p", "nai-composer", "--locked"])?;
    run(
        root,
        &["test", "-p", "nai-foundation-sqlite", "workbench_store", "--locked"],
    )?;
    // Real Windows credential-store and audio-device tests cannot share one
    // test-binary batch: concurrent batches make different tests fail with
    // CapabilityUnavailable. Run each package in its own batch, one test thread.
    for package in [
        "nai-runtime-core",
        "nai-workbench-engine",
        "nai-audition-worker",
        "nai-public-output-keeper",
        "nai-llm-openai",
    ] {
        run(
            root,
            &[
                "test",
                "-p",
                package,
                "--locked",
                "--",
                "--test-threads",
                "1",
            ],
        )?;
    }
    run(
        root,
        &["test", "-p", HARNESS, "--lib", "deps::tests", "--locked"],
    )?;
    run(
        root,
        &[
            "clippy",
            "-p",
            "nai-foundation-sqlite",
            "-p",
            "nai-runtime-core",
            "-p",
            "nai-workbench-engine",
            "-p",
            "nai-workbench-host",
            "-p",
            "nai-studio",
            "-p",
            "nai-composer",
            "-p",
            "nai-public-output-keeper",
            "-p",
            "nai-llm-openai",
            "--lib",
            "--bins",
            "--locked",
            "--",
            "-D",
            "warnings",
        ],
    )?;
    schema::node(root, &["scripts/workbench-frontend.mjs"])?;
    schema::node(root, &["scripts/workbench-commands.mjs", "--check"])?;
    schema::node(root, &["scripts/check-workbench-architecture.mjs"])?;
    println!(
        "Workbench engineering scope passed; acceptance remains tests/acceptance/registry.yaml (no complete product certification)"
    );
    Ok(())
}

/// 两种工程 profile 已退役；原编排见tests/legacy/v311/engineering-profile.rs.txt。
pub fn execute(args: &[String], root: &Path) -> Result<(), String> {
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["check", "--profile", "workbench"] => workbench_checks(root),
        ["check-deps"] => deps::check(root),
        ["check", "--golden"] => golden::check(root, None),
        ["check", "--golden", "--dir", dir] => golden::check(root, Some(dir)),
        ["check", "--secrets"] => secrets::check(root),
        ["sbom"] => sbom::generate(root, None),
        ["sbom", "--out", path] => sbom::generate(root, Some(Path::new(path))),
        ["schema"] => schema::generate(root, false),
        ["schema", "--check"] => schema::generate(root, true),
        ["test", "--suite", "contracts"] => schema::contracts(root),
        ["test", "--suite", "session"] => run(
            root,
            &[
                "test",
                "--locked",
                "--package",
                "nai-kernel",
                "--package",
                "nai-media-core",
            ],
        ),
        ["test", "--suite", "kernel"] => run(
            root,
            &[
                "test",
                "--locked",
                "--package",
                "nai-kernel",
                "--package",
                "nai-plugin-sdk",
            ],
        ),
        ["test", "--suite", "hosts"] => run(
            root,
            &[
                "test",
                "--locked",
                "--package",
                "nai-workbench-host",
                "--package",
                "nai-plugin-sdk",
            ],
        ),
        ["check", "--profile", "portable" | "windows-local" | "full"] => Err(
            "LEGACY_PROFILE_RETIRED: use check --profile workbench; V4.8 release certification is not implemented".into()
        ),
        ["help"] | ["--help"] | [] => {
            println!(
                "Usage: cargo xtask check-deps | check --golden [--dir <path>] | check --secrets | check --profile workbench | sbom [--out <path>] | schema [--check] | test --suite contracts|kernel|hosts|session\nOther suites, certify and package tasks are not available yet."
            );
            Ok(())
        }
        _ => Err(format!(
            "unsupported or not implemented task: {} (use cargo xtask help)",
            args.join(" ")
        )),
    }
}

#[cfg(test)]
mod workbench_tests {
    #[test]
    fn retired_profiles_cannot_report_v43_success() {
        for profile in ["portable", "windows-local", "full"] {
            let args = ["check", "--profile", profile].map(String::from);
            assert!(
                super::execute(&args, std::path::Path::new("."))
                    .unwrap_err()
                    .starts_with("LEGACY_PROFILE_RETIRED")
            );
        }
    }
}
