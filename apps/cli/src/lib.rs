//! CLI argument parsing, pure command dispatch, and OS filesystem/stdio execution for `jalur`.

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Read, Write};
use std::process::ExitCode;

use jalur_core::{
    DiagramSpec, JALUR_VERSION, LayoutConfig, ResourceLimits, Severity, SvgTheme, ThemePreset,
    ValidationIssue, ValidationReport, check_diagram, demo_sop_diagram, layout_diagram, render_svg,
    run_editor_demo_diagram, validate_resource_limits,
};
use thiserror::Error;

/// I/O error surfaced while executing CLI filesystem or stdio operations.
#[derive(Debug, Error)]
pub enum CliIoError {
    #[error("failed writing file '{path}': {source}")]
    WriteFile {
        path: String,
        #[source]
        source: io::Error,
    },
    #[error("failed writing to stdout: {0}")]
    WriteStdout(#[source] io::Error),
    #[error("failed writing to stderr: {0}")]
    WriteStderr(#[source] io::Error),
}

/// Pure command result returned by `dispatch_command`, decoupled from OS I/O.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliOutcome {
    pub exit_code: u8,
    pub stdout: String,
    pub stderr: String,
    pub write_file: Option<(String, String)>,
}

struct ParsedCliFlags {
    positional: Vec<String>,
    json_output: bool,
    theme: Option<ThemePreset>,
    error: Option<String>,
}

fn usage_text() -> String {
    format!(
        "jalur {JALUR_VERSION} - ISO 5807:1985 swimlane layout & orthogonal connector router\n\n\
Usage:\n  \
jalur demo [out.svg] [--theme light|dark|print]      Render built-in 3-lane SOP\n  \
jalur edit-demo [out.svg]                            Run DiagramEditor workflow\n  \
jalur render <in.json|-> [out.svg] [--theme <name>]  Layout, route, and render SVG\n  \
jalur layout <in.json|->                             Print LayoutResult JSON to stdout\n  \
jalur check <in.json|-> [--json]                     Validate ISO 5807 & invariants\n  \
jalur --version                                      Show version\n  \
jalur --help                                         Show this help message\n"
    )
}

fn parse_theme_preset(name: &str) -> Option<ThemePreset> {
    match name {
        "light" => Some(ThemePreset::Light),
        "dark" => Some(ThemePreset::Dark),
        "print" => Some(ThemePreset::Print),
        _ => None,
    }
}

fn apply_theme_override(mut spec: DiagramSpec, preset_opt: Option<ThemePreset>) -> DiagramSpec {
    if let Some(preset) = preset_opt {
        let mut base = spec.theme.unwrap_or_default();
        base.preset = preset;
        spec.theme = Some(base);
    }
    spec
}

fn parse_cli_flags(args: &[String]) -> ParsedCliFlags {
    let mut positional = Vec::new();
    let mut json_output = false;
    let mut theme = None;
    let mut i = 1usize;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "--json" {
            json_output = true;
            i += 1;
        } else if arg == "--theme" {
            if i + 1 >= args.len() {
                return ParsedCliFlags {
                    positional,
                    json_output,
                    theme,
                    error: Some("jalur: --theme requires a value (light|dark|print)".to_owned()),
                };
            }
            let val = args[i + 1].as_str();
            let Some(preset) = parse_theme_preset(val) else {
                return ParsedCliFlags {
                    positional,
                    json_output,
                    theme,
                    error: Some(format!(
                        "jalur: unknown theme '{val}' (expected light, dark, or print)"
                    )),
                };
            };
            theme = Some(preset);
            i += 2;
        } else {
            positional.push(arg.to_owned());
            i += 1;
        }
    }
    ParsedCliFlags {
        positional,
        json_output,
        theme,
        error: None,
    }
}

fn format_limit_errors(issues: &[ValidationIssue]) -> String {
    let mut out = String::new();
    for iss in issues {
        let _ = writeln!(out, "jalur: [{}] {}", iss.code, iss.message);
    }
    out
}

fn svg_outcome(svg: String, out_path: Option<String>) -> CliOutcome {
    match out_path {
        Some(p) => CliOutcome {
            exit_code: 0,
            stdout: format!("wrote {p}\n"),
            stderr: String::new(),
            write_file: Some((p, svg)),
        },
        None => CliOutcome {
            exit_code: 0,
            stdout: svg,
            stderr: String::new(),
            write_file: None,
        },
    }
}

fn input_error_outcome(
    cmd: &str,
    json_output: bool,
    code: &str,
    msg: String,
    stderr_msg: String,
) -> CliOutcome {
    if cmd == "check" && json_output {
        let rep = ValidationReport {
            valid: false,
            issues: vec![ValidationIssue {
                code: code.to_owned(),
                severity: Severity::Error,
                message: msg,
            }],
        };
        let encoded = serde_json::to_string(&rep).unwrap_or_else(|_| {
            "{\"valid\":false,\"issues\":[{\"code\":\"encode_error\",\"severity\":\"Error\",\"message\":\"serialization failed\"}]}".to_owned()
        });
        return CliOutcome {
            exit_code: 1,
            stdout: format!("{encoded}\n"),
            stderr: String::new(),
            write_file: None,
        };
    }
    CliOutcome {
        exit_code: 1,
        stdout: String::new(),
        stderr: stderr_msg,
        write_file: None,
    }
}

/// Pure CLI command dispatcher decoupled from OS filesystem and stdio side effects.
pub fn dispatch_command(args: &[String], input_json: Option<&str>) -> CliOutcome {
    let Some(first) = args.first().map(String::as_str) else {
        return CliOutcome {
            exit_code: 0,
            stdout: usage_text(),
            stderr: String::new(),
            write_file: None,
        };
    };
    if matches!(first, "--help" | "-h" | "help") {
        return CliOutcome {
            exit_code: 0,
            stdout: usage_text(),
            stderr: String::new(),
            write_file: None,
        };
    }
    if matches!(first, "--version" | "-V") {
        return CliOutcome {
            exit_code: 0,
            stdout: format!("jalur {JALUR_VERSION}\n"),
            stderr: String::new(),
            write_file: None,
        };
    }

    let cmd = first;
    let flags = parse_cli_flags(args);
    if let Some(err_msg) = flags.error {
        return CliOutcome {
            exit_code: 2,
            stdout: String::new(),
            stderr: err_msg,
            write_file: None,
        };
    }

    let opt_out = flags.positional.first().cloned();
    if cmd == "demo" {
        let spec = apply_theme_override(demo_sop_diagram(), flags.theme);
        let svg = render_svg(&layout_diagram(&spec, LayoutConfig::default()));
        return svg_outcome(svg, opt_out);
    }
    if cmd == "edit-demo" {
        let Ok(spec) = run_editor_demo_diagram() else {
            return CliOutcome {
                exit_code: 1,
                stdout: String::new(),
                stderr: "jalur: editor demo rejected edit".to_owned(),
                write_file: None,
            };
        };
        let svg = render_svg(&layout_diagram(&spec, LayoutConfig::default()));
        return svg_outcome(svg, opt_out);
    }
    if !matches!(cmd, "render" | "layout" | "check") {
        return CliOutcome {
            exit_code: 2,
            stdout: String::new(),
            stderr: format!("jalur: unknown command '{cmd}'"),
            write_file: None,
        };
    }
    let Some(path) = flags.positional.first() else {
        return CliOutcome {
            exit_code: 2,
            stdout: String::new(),
            stderr: "jalur: missing input JSON path".to_owned(),
            write_file: None,
        };
    };

    let Some(raw) = input_json else {
        return CliOutcome {
            exit_code: 1,
            stdout: String::new(),
            stderr: format!("jalur: failed to read '{path}'"),
            write_file: None,
        };
    };

    let limits = ResourceLimits::default();
    if (raw.len() as u64) > limits.max_input_bytes {
        let msg = format!(
            "input size {} bytes exceeds limit {}",
            raw.len(),
            limits.max_input_bytes
        );
        return input_error_outcome(
            cmd,
            flags.json_output,
            "limit_input_bytes",
            msg.clone(),
            format!("jalur: [limit_input_bytes] {msg}"),
        );
    }

    let Ok(decoded_spec) = serde_json::from_str::<DiagramSpec>(raw) else {
        let msg = format!("invalid DiagramSpec JSON in '{path}'");
        return input_error_outcome(
            cmd,
            flags.json_output,
            "invalid_json",
            msg.clone(),
            format!("jalur: {msg}"),
        );
    };

    let spec = apply_theme_override(decoded_spec, flags.theme);
    let cfg = spec.config.unwrap_or_default();

    if cmd == "check" {
        let report = check_diagram(&spec, cfg);
        if flags.json_output {
            let encoded = serde_json::to_string(&report).unwrap_or_else(|_| {
                "{\"valid\":false,\"issues\":[{\"code\":\"encode_error\",\"severity\":\"Error\",\"message\":\"serialization failed\"}]}".to_owned()
            });
            return CliOutcome {
                exit_code: u8::from(!report.valid),
                stdout: format!("{encoded}\n"),
                stderr: String::new(),
                write_file: None,
            };
        }
        let mut out_str = String::new();
        for iss in &report.issues {
            let sev = match iss.severity {
                Severity::Error => "error",
                Severity::Warning => "warn",
            };
            let _ = writeln!(out_str, "[{sev}] {}: {}", iss.code, iss.message);
        }
        if !report.valid {
            return CliOutcome {
                exit_code: 1,
                stdout: out_str,
                stderr: String::new(),
                write_file: None,
            };
        }
        let _ = writeln!(
            out_str,
            "ok: {} nodes, {} edges, 0 invariant violations",
            spec.nodes.len(),
            spec.edges.len()
        );
        return CliOutcome {
            exit_code: 0,
            stdout: out_str,
            stderr: String::new(),
            write_file: None,
        };
    }

    let limit_issues = validate_resource_limits(&spec, limits);
    if !limit_issues.is_empty() {
        return CliOutcome {
            exit_code: 1,
            stdout: String::new(),
            stderr: format_limit_errors(&limit_issues),
            write_file: None,
        };
    }
    let layout = layout_diagram(&spec, cfg);
    if cmd == "render" {
        let render_out = flags.positional.get(1).cloned();
        return svg_outcome(render_svg(&layout), render_out);
    }
    let Ok(encoded) = serde_json::to_string(&layout) else {
        return CliOutcome {
            exit_code: 1,
            stdout: String::new(),
            stderr: "jalur: failed encoding LayoutResult JSON".to_owned(),
            write_file: None,
        };
    };
    CliOutcome {
        exit_code: 0,
        stdout: format!("{encoded}\n"),
        stderr: String::new(),
        write_file: None,
    }
}

fn read_stdin_bounded(stdin: &mut dyn Read) -> Option<String> {
    let limits = ResourceLimits::default();
    let max_read = limits.max_input_bytes.saturating_add(1);
    let mut buf = Vec::new();
    stdin.take(max_read).read_to_end(&mut buf).ok()?;
    String::from_utf8(buf).ok()
}

/// Runs the CLI command against explicit streams and host filesystem.
pub fn run_cli(
    args: &[String],
    stdin: &mut dyn Read,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> Result<u8, CliIoError> {
    let input_json = if args
        .first()
        .is_some_and(|c| matches!(c.as_str(), "render" | "layout" | "check"))
    {
        let flags = parse_cli_flags(args);
        if flags.error.is_none() {
            flags.positional.first().and_then(|in_path| {
                if in_path == "-" {
                    read_stdin_bounded(stdin)
                } else {
                    fs::read_to_string(in_path).ok()
                }
            })
        } else {
            None
        }
    } else {
        None
    };

    let res = dispatch_command(args, input_json.as_deref());
    if let Some((path, contents)) = res.write_file {
        fs::write(&path, contents).map_err(|source| CliIoError::WriteFile { path, source })?;
    }
    if !res.stdout.is_empty() {
        stdout
            .write_all(res.stdout.as_bytes())
            .map_err(CliIoError::WriteStdout)?;
    }
    if !res.stderr.is_empty() {
        writeln!(stderr, "{}", res.stderr).map_err(CliIoError::WriteStderr)?;
    }
    Ok(res.exit_code)
}

/// Process entrypoint invoked by `main.rs`.
pub fn run_from_env() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut stdin = io::stdin().lock();
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    match run_cli(&args, &mut stdin, &mut stdout, &mut stderr) {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            let _ = writeln!(stderr, "jalur: {err}");
            ExitCode::from(1)
        }
    }
}

/// Re-export `SvgTheme` for callers inspecting CLI theme behavior.
pub fn default_theme() -> SvgTheme {
    SvgTheme::default()
}
