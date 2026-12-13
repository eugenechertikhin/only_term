//! Команды разработчика из BUILD.md.
use std::{
    env,
    process::{Command, ExitCode},
};

type TaskResult = Result<(), String>;
const USAGE: &str = "cargo xtask {check [windows] | build [--target T] [--debug] | version}";
const WINDOWS: &str = "x86_64-pc-windows-msvc";

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["check"] => check(),
        ["check", "windows"] => check_windows(),
        ["build", options @ ..] => build(options),
        ["version"] => {
            version();
            Ok(())
        }
        _ => Err(USAGE.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn cargo(args: &[&str]) -> TaskResult {
    let command = format!("cargo {}", args.join(" "));
    let status = Command::new(env!("CARGO"))
        .args(args)
        .status()
        .map_err(|error| format!("{command}: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{command}: {status}"))
    }
}

fn check() -> TaskResult {
    cargo(&["fmt", "--all", "--", "--check"])?;
    cargo(&[
        "clippy",
        "--workspace",
        "--all-targets",
        "--",
        "-D",
        "warnings",
    ])?;
    cargo(&["test", "--workspace"])
}

fn check_windows() -> TaskResult {
    let mut args = Vec::new();
    if !cfg!(windows) {
        args.push("xwin");
    }
    args.extend([
        "clippy",
        "--workspace",
        "--exclude",
        "xtask",
        "--all-targets",
        "--target",
        WINDOWS,
        "--",
        "-D",
        "warnings",
    ]);
    cargo(&args)
}

fn build_args<'a>(mut options: &[&'a str]) -> Result<Vec<&'a str>, String> {
    let mut debug = false;
    let mut target = None;
    while !options.is_empty() {
        match options {
            ["--debug", rest @ ..] if !debug => {
                debug = true;
                options = rest;
            }
            ["--target", value, rest @ ..]
                if target.is_none() && !value.is_empty() && !value.starts_with('-') =>
            {
                target = Some(*value);
                options = rest;
            }
            _ => return Err(USAGE.into()),
        }
    }
    let mut args = vec!["build", "--package", "oterm"];
    if !debug {
        args.push("--release");
    }
    if let Some(value) = target {
        args.extend(["--target", value]);
    }
    Ok(args)
}

fn build(options: &[&str]) -> TaskResult {
    cargo(&build_args(options)?)
}

fn version() {
    println!("{}", env!("CARGO_PKG_VERSION"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_by_default() {
        assert_eq!(
            build_args(&[]).unwrap(),
            ["build", "--package", "oterm", "--release"]
        );
    }

    #[test]
    fn debug_target_in_either_order() {
        for options in [
            ["--debug", "--target", WINDOWS],
            ["--target", WINDOWS, "--debug"],
        ] {
            assert_eq!(
                build_args(&options).unwrap(),
                ["build", "--package", "oterm", "--target", WINDOWS]
            );
        }
    }

    #[test]
    fn rejects_invalid_options() {
        for options in [
            &["--target"][..],
            &["--target", "--debug"],
            &["--debug", "--debug"],
            &["--other"],
        ] {
            assert!(build_args(options).is_err());
        }
    }
}
