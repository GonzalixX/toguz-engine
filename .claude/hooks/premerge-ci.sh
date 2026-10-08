#!/usr/bin/env bash
# PreToolUse hook: local check before a pull request is merged.
#
# Fires on GitHub merge calls (the MCP `merge_pull_request` and
# `enable_pr_auto_merge` tools, or `gh pr merge <N>`). It checks out the PR
# head, with `main` merged in, in one persistent worktree next to the main
# checkout (`<repo>.premerge`), reused across merges so Cargo builds
# incrementally and each Python project keeps its `.venv`, and runs
# `ci-local.sh` there. A conflict or a failing step denies the merge, with
# the tail of the log as the reason; success lets the call through.
set -u

input=$(cat)
PY=$(command -v python3 || command -v python) || exit 0

deny() {
    "$PY" -c 'import json,sys; print(json.dumps({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": sys.argv[1]}}))' "$1"
    exit 0
}

# Claude Code's `if` filter does not narrow compound Bash commands reliably,
# so a Bash call reaches this hook even when it is not a merge: let it pass.
is_merge=$(printf '%s' "$input" | "$PY" -c '
import json, re, sys
d = json.load(sys.stdin)
ti = d.get("tool_input", {})
cmd = ti.get("command")
# Only a `gh pr merge` in command position (start of the command or after a
# `;`, `&`, `|`, `(` or newline) is a merge; one quoted inside a heredoc or a
# message is text.
print("no" if cmd is not None and not re.search(r"(?:^|[;&|(\n])\s*gh\s+pr\s+merge\b", cmd) else "yes")')
[ "$is_merge" = "yes" ] || exit 0

pr=$(printf '%s' "$input" | "$PY" -c '
import json, re, sys
ti = json.load(sys.stdin).get("tool_input", {})
n = ti.get("pullNumber") or ti.get("pull_number")
if not n:
    m = re.search(r"gh\s+pr\s+merge\s+(\d+)", ti.get("command", ""))
    n = m.group(1) if m else ""
print(n)')
[ -n "$pr" ] || deny "premerge: no PR number in the merge call; merge with an explicit PR number."

common=$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null) || deny "premerge: not inside the repository."
main_root=$(dirname "$common")
wt="$main_root.premerge"
ref="refs/premerge/pr-$pr"

git -C "$main_root" fetch -q origin "+main:refs/remotes/origin/main" \
    || deny "premerge: could not fetch main from origin."
# GitHub sometimes publishes a new PR's `pull/N/merge` before its `pull/N/head`
# (seen on #58); the merge ref's second parent is the PR head itself.
if ! git -C "$main_root" fetch -q origin "+pull/$pr/head:$ref" 2>/dev/null; then
    git -C "$main_root" fetch -q origin "+pull/$pr/merge:$ref-merge" \
        && git -C "$main_root" update-ref "$ref" "$ref-merge^2" \
        || deny "premerge: could not fetch PR #$pr (neither pull/$pr/head nor pull/$pr/merge) from origin."
fi

# A PR that touches only Markdown cannot break the build (no crate includes a
# `.md`): skip the local CI, which would load a machine that may be running a
# clock-sensitive measurement. GitHub's required checks still gate the merge.
changed=$(git -C "$main_root" diff --name-only "refs/remotes/origin/main...$ref")
if [ -n "$changed" ] && ! printf '%s\n' "$changed" | grep -qv '\.md$'; then
    exit 0
fi

if [ ! -d "$wt" ]; then
    git -C "$main_root" worktree add -q --detach "$wt" "$ref" || deny "premerge: could not create $wt."
fi
git -C "$wt" merge --abort >/dev/null 2>&1
git -C "$wt" checkout -q -f --detach "$ref" || deny "premerge: could not check out PR #$pr in $wt."
git -C "$wt" -c user.name=premerge -c user.email=premerge@localhost merge -q --no-edit origin/main >/dev/null 2>&1 \
    || { git -C "$wt" merge --abort >/dev/null 2>&1
         deny "premerge: PR #$pr does not merge cleanly with main. Bring main into the branch, resolve, push, and merge again."; }

log="$wt.log"
script="$wt/ci-local.sh"
[ -f "$script" ] || script="$(cd "$(dirname "$0")/../.." && pwd)/ci-local.sh"
(cd "$wt" && bash "$script" rust python) >"$log" 2>&1 \
    || deny "premerge: local CI FAILED for PR #$pr (main merged in; full log: $log). Tail:
$(tail -n 30 "$log")"
exit 0
