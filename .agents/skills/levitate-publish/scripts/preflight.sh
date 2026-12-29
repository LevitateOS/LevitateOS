#!/usr/bin/env bash
# Read-only preflight checker for LevitateOS publishing workflows.
# Usage:
#   preflight.sh --repo tools/<name>
#   preflight.sh --release
set -euo pipefail

PASS=0
WARN=0
FAIL=0

ok()   { printf '[ok]   %s\n' "$1"; PASS=$((PASS + 1)); }
warn() { printf '[warn] %s\n' "$1"; WARN=$((WARN + 1)); }
fail() { printf '[fail] %s\n' "$1"; FAIL=$((FAIL + 1)); }

check_repo() {
    local dir="$1"
    local root
    root="$(git rev-parse --show-toplevel)"
    local abs="$root/$dir"
    local name
    name="$(basename "$abs")"

    printf '=== Preflight repo: %s ===\n' "$dir"
    if [[ ! -d "$abs" ]]; then
        fail "directory does not exist: $abs"
        return
    fi

    # Git state & remote
    if [[ -e "$abs/.git" ]]; then
        local dirty branch
        dirty="$(git -C "$abs" status --porcelain)"
        if [[ -z "$dirty" ]]; then
            ok "git working tree is clean"
        else
            warn "git working tree has uncommitted changes"
        fi
        branch="$(git -C "$abs" branch --show-current || true)"
        if [[ -n "$branch" ]]; then
            ok "on branch: $branch"
        else
            warn "detached HEAD (verify push target branch)"
        fi
    else
        fail "$dir is not a git submodule/repository"
    fi

    # .gitmodules registration
    if grep -q "path = $dir" "$root/.gitmodules"; then
        ok "registered in .gitmodules"
    else
        fail "missing from .gitmodules"
    fi

    # Licences
    for lic in LICENSE-MIT LICENSE-APACHE; do
        if [[ -s "$abs/$lic" ]]; then
            ok "has $lic"
        else
            fail "missing or empty $lic"
        fi
    done

    # README
    if [[ -s "$abs/README.md" ]]; then
        local lines
        lines="$(wc -l < "$abs/README.md")"
        if (( lines >= 25 )); then
            ok "README.md present ($lines lines)"
        else
            warn "README.md is very short ($lines lines)"
        fi
    else
        fail "missing or empty README.md"
    fi

    # Cargo.toml metadata
    if [[ -f "$abs/Cargo.toml" ]]; then
        for field in 'edition.workspace = true' 'license.workspace = true' 'authors.workspace = true' 'repository = "https://github.com/LevitateOS/' 'description = "'; do
            if grep -q "$field" "$abs/Cargo.toml"; then
                ok "Cargo.toml has $field"
            else
                fail "Cargo.toml missing $field"
            fi
        done
        if grep -qi 'placeholder' "$abs/Cargo.toml"; then
            warn "Cargo.toml description contains 'placeholder'"
        fi
    else
        warn "no Cargo.toml at repo root"
    fi

    # Sub-crate placeholder check (e.g., pam/Cargo.toml)
    while IFS= read -r sub; do
        if grep -qi 'placeholder' "$sub"; then
            warn "$sub contains 'placeholder'"
        fi
    done < <(find "$abs" -mindepth 2 -maxdepth 3 -name Cargo.toml -not -path '*/target/*' 2>/dev/null)

    # UPDATE-NEEDS (optional)
    if [[ -f "$abs/UPDATE-NEEDS" ]]; then
        ok "UPDATE-NEEDS present"
    else
        ok "no UPDATE-NEEDS (none required unless depending on newer core program)"
    fi

    # GitHub visibility check (read-only)
    if command -v gh >/dev/null 2>&1; then
        local vis
        if vis="$(gh repo view "LevitateOS/$name" --json visibility -q .visibility 2>/dev/null)"; then
            if [[ "$vis" == "PUBLIC" ]]; then
                ok "GitHub repo LevitateOS/$name is PUBLIC"
            else
                warn "GitHub repo LevitateOS/$name visibility is $vis"
            fi
        else
            warn "could not query GitHub repo LevitateOS/$name (check gh auth or repo name)"
        fi
    else
        warn "gh CLI not installed; skipped GitHub visibility check"
    fi
}

check_release() {
    printf '=== Preflight release environment ===\n'
    local dirty
    dirty="$(git status --porcelain)"
    if [[ -z "$dirty" ]]; then
        ok "superproject tree is clean"
    else
        warn "superproject has uncommitted changes (build/publish require clean tree unless waived)"
    fi

    if [[ -x /usr/local/bin/levitate-release-key ]]; then
        local owner_mode ver
        owner_mode="$(stat -c '%U:%a' /usr/local/bin/levitate-release-key)"
        ver="$(/usr/local/bin/levitate-release-key --version 2>&1 || true)"
        if [[ "$owner_mode" == root:* ]]; then
            ok "levitate-release-key ($owner_mode): $ver"
        else
            fail "levitate-release-key should be root-owned (found $owner_mode)"
        fi
    else
        warn "/usr/local/bin/levitate-release-key not installed"
    fi

    if command -v gh >/dev/null 2>&1; then
        if gh auth status >/dev/null 2>&1; then
            ok "gh authentication active"
        else
            warn "gh authentication not active"
        fi
    else
        warn "gh CLI not installed"
    fi

    if command -v cargo >/dev/null 2>&1; then
        if cargo xtask release status all; then
            ok "release channels checked"
        else
            warn "cargo xtask release status all reported an issue (see above)"
        fi
    fi
}

if [[ $# -eq 0 ]]; then
    echo "usage: $0 --repo <path> | --release" >&2
    exit 2
fi

case "$1" in
    --repo)
        [[ $# -eq 2 ]] || { echo "usage: $0 --repo <path>" >&2; exit 2; }
        check_repo "$2"
        ;;
    --release)
        check_release
        ;;
    *)
        echo "usage: $0 --repo <path> | --release" >&2
        exit 2
        ;;
esac

printf '\nSummary: %d ok, %d warn, %d fail\n' "$PASS" "$WARN" "$FAIL"
(( FAIL == 0 ))
