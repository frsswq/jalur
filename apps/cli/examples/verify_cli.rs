//! Live CLI verification covering command dispatch, stdio streaming, flags, themes, and errors.

use std::io::Cursor;
use std::process::ExitCode;

use jalur_cli::{dispatch_command, run_cli};
use jalur_core::{JALUR_VERSION, ValidationReport, demo_sop_diagram};

fn check(cond: bool, msg: impl Into<String>) -> Result<(), String> {
    if cond { Ok(()) } else { Err(msg.into()) }
}

fn run() -> Result<(), String> {
    let demo_res = dispatch_command(&["demo".to_owned(), "sop.svg".to_owned()], None);
    check(demo_res.exit_code == 0, "demo exit code")?;
    let (demo_path, demo_svg) = demo_res
        .write_file
        .ok_or_else(|| "demo missing write_file".to_owned())?;
    check(demo_path == "sop.svg", "demo write path")?;
    check(
        demo_svg.contains("Expense Approval SOP"),
        "demo SVG title missing",
    )?;

    let json_in = serde_json::to_string(&demo_sop_diagram())
        .map_err(|e| format!("failed encoding demo spec: {e}"))?;

    let check_res = dispatch_command(&["check".to_owned(), "in.json".to_owned()], Some(&json_in));
    check(check_res.exit_code == 0, "check exit code")?;
    check(
        check_res.stdout.contains("0 invariant violations"),
        "check stdout ok line",
    )?;

    let render_res = dispatch_command(
        &[
            "render".to_owned(),
            "in.json".to_owned(),
            "out.svg".to_owned(),
        ],
        Some(&json_in),
    );
    check(render_res.exit_code == 0, "render exit code")?;
    let (out_path, out_svg) = render_res
        .write_file
        .ok_or_else(|| "render missing write_file".to_owned())?;
    check(
        out_path == "out.svg" && out_svg == demo_svg,
        "render parity",
    )?;

    let layout_res = dispatch_command(&["layout".to_owned(), "in.json".to_owned()], Some(&json_in));
    check(layout_res.exit_code == 0, "layout exit code")?;
    check(
        layout_res.stdout.contains("Expense Approval SOP"),
        "layout stdout title",
    )?;

    let bad_res = dispatch_command(
        &["check".to_owned(), "bad.json".to_owned()],
        Some("{broken"),
    );
    check(bad_res.exit_code == 1, "bad json exit code")?;
    check(
        bad_res.stderr.contains("invalid DiagramSpec JSON"),
        "bad json stderr",
    )?;

    let unk_res = dispatch_command(&["nope".to_owned(), "x.json".to_owned()], Some("{}"));
    check(unk_res.exit_code == 2, "unknown cmd exit code")?;

    let edit_res = dispatch_command(&["edit-demo".to_owned()], None);
    check(edit_res.exit_code == 0, "edit-demo exit code")?;
    check(edit_res.stdout.contains("<svg "), "edit-demo SVG")?;

    let ver_res = dispatch_command(&["--version".to_owned()], None);
    check(ver_res.exit_code == 0, "--version exit code")?;
    check(
        ver_res.stdout == format!("jalur {JALUR_VERSION}\n"),
        "--version output",
    )?;

    let chk_json = dispatch_command(
        &["check".to_owned(), "--json".to_owned(), "-".to_owned()],
        Some(&json_in),
    );
    check(chk_json.exit_code == 0, "check --json exit code")?;
    let rep: ValidationReport = serde_json::from_str(chk_json.stdout.trim())
        .map_err(|e| format!("check --json decode failed: {e}"))?;
    check(rep.valid, "check --json valid")?;

    let print_demo = dispatch_command(
        &["demo".to_owned(), "--theme".to_owned(), "print".to_owned()],
        None,
    );
    check(print_demo.exit_code == 0, "print theme exit code")?;
    check(
        print_demo.stdout.contains("stroke=\"#000000\""),
        "print theme stroke",
    )?;

    let bad_theme = dispatch_command(
        &["demo".to_owned(), "--theme".to_owned(), "neon".to_owned()],
        None,
    );
    check(bad_theme.exit_code == 2, "bad theme exit code")?;
    check(
        bad_theme.stderr.contains("unknown theme"),
        "bad theme message",
    )?;

    // Exercise `run_cli` stdin streaming (`-`) end-to-end without touching disk.
    let mut stdin = Cursor::new(json_in.as_bytes());
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let rc = run_cli(
        &["check".to_owned(), "--json".to_owned(), "-".to_owned()],
        &mut stdin,
        &mut stdout,
        &mut stderr,
    )
    .map_err(|e| format!("run_cli stdin failed: {e}"))?;
    check(rc == 0 && stderr.is_empty(), "run_cli stdin exit code")?;
    let out_text =
        String::from_utf8(stdout).map_err(|e| format!("run_cli stdout utf8 error: {e}"))?;
    let streamed_rep: ValidationReport = serde_json::from_str(out_text.trim())
        .map_err(|e| format!("run_cli json decode failed: {e}"))?;
    check(streamed_rep.valid, "run_cli stdin report valid")?;

    println!("ok: verify_cli passed all CLI dispatch and streaming checks");
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("verify_cli failed: {msg}");
            ExitCode::FAILURE
        }
    }
}
