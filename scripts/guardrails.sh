#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

MAX_LINES=800
SKIP_TLA=0
SKIP_CARGO=0
SKIP_WASM=0

while (( $# > 0 )); do
    case "$1" in
        --skip-tla) SKIP_TLA=1 ;;
        --skip-cargo) SKIP_CARGO=1 ;;
        --skip-wasm) SKIP_WASM=1 ;;
        -h|--help)
            echo "Usage: scripts/guardrails.sh [--skip-tla] [--skip-cargo] [--skip-wasm]"
            exit 0
            ;;
        *)
            echo "Unknown option: $1" >&2
            exit 2
            ;;
    esac
    shift
done

SRC_DIRS=(crates apps ffi)
SAFE_DIRS=(crates apps)
fail=0

WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT

detect_tla_workers() {
    local cpus=2
    if command -v nproc >/dev/null 2>&1; then
        cpus="$(nproc)"
    elif command -v sysctl >/dev/null 2>&1; then
        cpus="$(sysctl -n hw.ncpu 2>/dev/null || echo 2)"
    fi
    if (( cpus >= 4 )); then
        echo 2
    else
        echo 1
    fi
}

TLA_WORKERS="$(detect_tla_workers)"

EVERYSTATE_CMD=()
resolve_everystate() {
    if (( ${#EVERYSTATE_CMD[@]} > 0 )); then
        return 0
    fi
    if [[ -n "${EVERYSTATE_BINARY:-}" && -x "${EVERYSTATE_BINARY}" ]]; then
        EVERYSTATE_CMD=("$EVERYSTATE_BINARY")
        return 0
    fi
    if command -v everystate >/dev/null 2>&1; then
        EVERYSTATE_CMD=("$(command -v everystate)")
        return 0
    fi

    local npm_cache="${npm_config_cache:-${NPM_CONFIG_CACHE:-$HOME/.npm}}"
    local os_name arch_name plat_arch
    os_name="$(uname -s)"
    arch_name="$(uname -m)"
    case "$os_name" in
        Linux) os_name="linux" ;;
        Darwin) os_name="darwin" ;;
        *) os_name="" ;;
    esac
    case "$arch_name" in
        x86_64|amd64) arch_name="x64" ;;
        aarch64|arm64) arch_name="arm64" ;;
        *) arch_name="" ;;
    esac
    plat_arch=""
    if [[ -n "$os_name" && -n "$arch_name" ]]; then
        plat_arch="${os_name}-${arch_name}"
    fi

    find_cached_everystate() {
        local candidate=""
        if [[ -n "$plat_arch" ]]; then
            candidate="$(ls -t "$npm_cache"/_npx/*/node_modules/everystate/native/"$plat_arch"/everystate 2>/dev/null | head -n 1 || true)"
            if [[ -n "$candidate" && -f "$candidate" ]]; then
                [[ -x "$candidate" ]] || chmod +x "$candidate" 2>/dev/null || true
                if [[ -x "$candidate" ]]; then
                    printf '%s\n' "$candidate"
                    return 0
                fi
            fi
        fi
        candidate="$(ls -t "$npm_cache"/_npx/*/node_modules/.bin/everystate 2>/dev/null | head -n 1 || true)"
        if [[ -n "$candidate" && -x "$candidate" ]]; then
            printf '%s\n' "$candidate"
            return 0
        fi
        return 1
    }

    local found=""
    if found="$(find_cached_everystate)"; then
        EVERYSTATE_CMD=("$found")
        return 0
    fi

    if command -v npx >/dev/null 2>&1; then
        npx --yes everystate --version >/dev/null 2>&1 || true
        if found="$(find_cached_everystate)"; then
            EVERYSTATE_CMD=("$found")
            return 0
        fi
    fi

    EVERYSTATE_CMD=(npx --yes everystate)
}

echo "[1/12] Checking no-test policy..."
test_dirs="$(find "${SRC_DIRS[@]}" -type d -name tests || true)"
test_files="$(find "${SRC_DIRS[@]}" -type f \( -name '*_test.rs' -o -name '*_tests.rs' -o -name 'tests.rs' \) || true)"
test_attrs="$(grep -rnE '^\s*#\[(cfg\(test\)|test)\]' "${SRC_DIRS[@]}" || true)"
if [[ -n "$test_dirs" || -n "$test_files" || -n "$test_attrs" ]]; then
    echo "FAIL: Test code found in crates/, apps/, or ffi/ (no-test policy; verify with everystate and live checks)." >&2
    [[ -n "$test_dirs" ]] && echo "$test_dirs" >&2
    [[ -n "$test_files" ]] && echo "$test_files" >&2
    [[ -n "$test_attrs" ]] && echo "$test_attrs" >&2
    fail=1
fi

echo "[2/12] Checking Rust file size limit (<= ${MAX_LINES} lines)..."
while IFS= read -r -d '' file; do
    lines="$(wc -l < "$file")"
    if (( lines > MAX_LINES )); then
        echo "FAIL: $file has $lines lines (limit: $MAX_LINES)." >&2
        fail=1
    fi
done < <(find "${SRC_DIRS[@]}" -name '*.rs' -print0)

echo "[3/12] Checking folder shape (prefix families and breadth)..."
if command -v python3 >/dev/null 2>&1; then
    if ! python3 - <<'PY'
import os, sys
from collections import defaultdict

fail = 0
for root_dir in ("crates", "apps", "ffi"):
    if not os.path.isdir(root_dir):
        continue
    for dirpath, dirnames, filenames in os.walk(root_dir):
        if os.path.basename(dirpath) in ("examples", "benches", "bin", "target"):
            dirnames[:] = []
            continue
        rs_files = [f for f in filenames if f.endswith(".rs")]
        if len(rs_files) > 60:
            print(f"FAIL: {dirpath} has {len(rs_files)} .rs files (limit: 60).", file=sys.stderr)
            fail = 1

        stems = {f[:-3] for f in rs_files}
        subdirs = set(dirnames)
        prefixed = defaultdict(list)
        for stem in stems:
            if "_" in stem:
                prefix = stem.split("_", 1)[0]
                prefixed[prefix].append(stem)

        for prefix, siblings in sorted(prefixed.items()):
            has_anchor = prefix in stems or prefix in subdirs
            if (has_anchor and len(siblings) >= 2) or len(siblings) >= 3:
                print(
                    f"FAIL: {dirpath} has prefix family '{prefix}_*' ({sorted(siblings)}); move into {dirpath}/{prefix}/.",
                    file=sys.stderr,
                )
                fail = 1

sys.exit(fail)
PY
    then
        fail=1
    fi
fi

echo "[4/12] Checking zero .unwrap(), .expect(), or panic macros in crates/, apps/, and ffi/..."
panic_hits="$(grep -rnE '\.(unwrap|expect)\(|(^|[^a-zA-Z0-9_])(panic|unimplemented|todo)!\(' "${SRC_DIRS[@]}" --include='*.rs' || true)"
if [[ -n "$panic_hits" ]]; then
    echo "FAIL: Disallowed panic/unwrap/expect call found:" >&2
    echo "$panic_hits" >&2
    fail=1
fi

echo "[5/12] Checking unsafe_code = \"forbid\" and zero unsafe in crates/ and apps/..."
if ! grep -q 'unsafe_code = "forbid"' Cargo.toml; then
    echo "FAIL: Root Cargo.toml must forbid unsafe_code." >&2
    fail=1
fi
unsafe_hits="$(grep -rnE '\bunsafe\b' "${SAFE_DIRS[@]}" --include='*.rs' || true)"
if [[ -n "$unsafe_hits" ]]; then
    echo "FAIL: unsafe keyword found in crates/ or apps/:" >&2
    echo "$unsafe_hits" >&2
    fail=1
fi

echo "[6/12] Checking resolved crate dependency layers, isolation, and acyclicity..."
if command -v python3 >/dev/null 2>&1; then
    if ! python3 - <<'PY'
import json, os, subprocess, sys

res = subprocess.run(
    ["cargo", "metadata", "--format-version", "1", "--all-features"],
    capture_output=True,
    text=True,
)
if res.returncode != 0:
    print("FAIL: cargo metadata failed:", res.stderr, file=sys.stderr)
    sys.exit(1)

meta = json.loads(res.stdout)
root = os.path.realpath(meta["workspace_root"])
workspace_ids = set(meta["workspace_members"])
pkg_by_id = {p["id"]: p for p in meta["packages"]}
nodes_by_id = {n["id"]: n for n in meta["resolve"]["nodes"]}

def rel_manifest(pkg):
    return os.path.relpath(os.path.realpath(pkg["manifest_path"]), root).replace("\\", "/")

def transitive_deps(start_id):
    seen = set()
    stack = list(nodes_by_id[start_id]["deps"])
    while stack:
        dep = stack.pop()
        dep_id = dep["pkg"]
        kinds = [dk.get("kind") for dk in dep.get("dep_kinds", [])]
        if kinds and all(k == "dev" for k in kinds):
            continue
        if dep_id not in seen:
            seen.add(dep_id)
            stack.extend(nodes_by_id[dep_id]["deps"])
    return seen

fail = 0
for pid in workspace_ids:
    pkg = pkg_by_id[pid]
    rel = rel_manifest(pkg)
    name = pkg["name"]
    tdeps = transitive_deps(pid)
    if rel.startswith("crates/"):
        for d in tdeps:
            if d in workspace_ids:
                drel = rel_manifest(pkg_by_id[d])
                if drel.startswith("apps/") or drel.startswith("ffi/"):
                    print(
                        f"FAIL: crate '{name}' ({rel}) depends on '{pkg_by_id[d]['name']}' ({drel}).",
                        file=sys.stderr,
                    )
                    fail = 1

WHITE, GRAY, BLACK = 0, 1, 2
color = {pid: WHITE for pid in workspace_ids}
def dfs(u):
    global fail
    color[u] = GRAY
    for dep in nodes_by_id[u]["deps"]:
        v = dep["pkg"]
        if v not in workspace_ids:
            continue
        if color[v] == GRAY:
            print(f"FAIL: dependency cycle involving {pkg_by_id[u]['name']} -> {pkg_by_id[v]['name']}.", file=sys.stderr)
            fail = 1
        elif color[v] == WHITE:
            dfs(v)
    color[u] = BLACK

for pid in workspace_ids:
    if color[pid] == WHITE:
        dfs(pid)

sys.exit(fail)
PY
    then
        fail=1
    fi
fi

echo "[7/12] Checking public-repo hygiene on git diff HEAD..."
if git rev-parse --verify HEAD >/dev/null 2>&1; then
    hygiene_re='[/]Users[/]|[/]private[/]var[/]|\.ts\.net'
    hygiene_hits="$(
        git -c core.quotepath=false diff --no-color --no-ext-diff -U0 HEAD -- \
            | awk '
                /^\+\+\+ b\// { file = substr($0, 7); sub(/\r$/, "", file); next }
                /^\+/ && !/^\+\+\+/ {
                    body = substr($0, 2)
                    gsub(/host\.example\.ts\.net/, "", body)
                    printf "%s: %s\n", file, body
                }
            ' \
            | grep -E -- "$hygiene_re" || true
    )"
    if [[ -n "$hygiene_hits" ]]; then
        echo "FAIL: Public-repo hygiene check found disallowed local paths or hostnames in diff:" >&2
        echo "$hygiene_hits" >&2
        fail=1
    fi
fi

if (( SKIP_TLA == 0 )); then
    resolve_everystate
    echo "[8/12] Running everystate formal verification on specs/*.tla (workers=${TLA_WORKERS})..."
    spec_count=0
    for tla in specs/*.tla; do
        [[ -f "$tla" ]] || continue
        cfg="${tla%.tla}.cfg"
        if [[ ! -f "$cfg" ]]; then
            echo "FAIL: Missing config $cfg for $tla." >&2
            fail=1
            continue
        fi
        spec_count=$((spec_count + 1))
        echo "  -> checking $tla"
        if ! "${EVERYSTATE_CMD[@]}" "$tla" -config "$cfg" -workers "$TLA_WORKERS"; then
            echo "FAIL: everystate failed on $tla." >&2
            fail=1
        fi
    done
    if (( spec_count == 0 )); then
        echo "FAIL: No specs/*.tla files found." >&2
        fail=1
    fi
else
    echo "[8/12] Skipping everystate (--skip-tla)."
fi

if (( SKIP_CARGO == 0 )); then
    echo "[9/12] Running cargo fmt --check..."
    if ! cargo fmt --check; then
        echo "FAIL: cargo fmt --check failed." >&2
        fail=1
    fi

    echo "[10/12] Running cargo clippy --workspace --all-targets -- -D warnings..."
    if ! cargo clippy --workspace --all-targets -- -D warnings; then
        echo "FAIL: cargo clippy failed." >&2
        fail=1
    fi

    echo "[11/12] Building and running verify_core, verify_cli, and live CLI checks..."
    target_dir="${CARGO_TARGET_DIR:-$ROOT/target}"
    traces_dir="$WORK_DIR/traces"
    mkdir -p "$traces_dir"
    if ! cargo build \
        -p jalur-core --example verify_core \
        -p jalur-cli --example verify_cli \
        -p jalur-cli --bin jalur \
        -p jalur-cdylib; then
        echo "FAIL: cargo build of verification binaries failed." >&2
        fail=1
    else
        if ! "$target_dir/debug/examples/verify_core" --traces "$traces_dir"; then
            echo "FAIL: jalur-core verify_core failed." >&2
            fail=1
        fi
        if ! "$target_dir/debug/examples/verify_cli"; then
            echo "FAIL: jalur-cli verify_cli failed." >&2
            fail=1
        fi
        if ! "$target_dir/debug/jalur" check examples/expense-sop.json >/dev/null \
            || ! "$target_dir/debug/jalur" check --json examples/iso5807-full.json >/dev/null \
            || ! "$target_dir/debug/jalur" check examples/loan-kyc-sop.json >/dev/null; then
            echo "FAIL: live CLI check on examples/*.json failed." >&2
            fail=1
        fi
    fi

    if (( SKIP_TLA == 0 )); then
        resolve_everystate
        echo "[12/12] Running everystate trace conformance on specs/*.tla..."
        for tla in specs/*.tla; do
            [[ -f "$tla" ]] || continue
            spec_name="$(basename "$tla" .tla)"
            cfg="${tla%.tla}.cfg"
            trace="$traces_dir/${spec_name}.jsonl"
            if [[ ! -s "$trace" ]]; then
                echo "FAIL: Missing conformance trace $trace for $tla." >&2
                fail=1
                continue
            fi
            echo "  -> conforming $spec_name against $tla"
            if ! "${EVERYSTATE_CMD[@]}" conform -noconstraints -trace "$trace" "$tla" -config "$cfg"; then
                echo "FAIL: everystate conform failed on $tla." >&2
                fail=1
            fi
        done
    else
        echo "[12/12] Skipping everystate trace conformance (--skip-tla)."
    fi

    if (( SKIP_WASM == 0 )) && rustup target list --installed 2>/dev/null | grep -q '^wasm32-unknown-unknown$'; then
        echo "[Wasm] Building jalur.wasm and running @jalur/wasm SDK check..."
        if cargo build -p jalur-cdylib --release --target wasm32-unknown-unknown; then
            cp "$target_dir/wasm32-unknown-unknown/release/jalur.wasm" "$WORK_DIR/jalur.wasm"
            if command -v bun >/dev/null 2>&1; then
                if ! JALUR_WASM_PATH="$WORK_DIR/jalur.wasm" bun sdk/js/test.mjs; then
                    echo "FAIL: @jalur/wasm SDK check failed." >&2
                    fail=1
                fi
            fi
        else
            echo "FAIL: wasm32-unknown-unknown build failed." >&2
            fail=1
        fi
    fi
else
    echo "[9/12] Skipping cargo fmt, clippy, live verification, and trace conformance (--skip-cargo)."
fi

exit "$fail"
