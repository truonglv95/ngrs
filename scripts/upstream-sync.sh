#!/usr/bin/env bash
# Upstream synchronization & diff helper for ngrs.
#
# Commands:
#   ./scripts/upstream-sync.sh ensure              Clone _submodules/{angular,angular-cli} at pinned commits if missing
#   ./scripts/upstream-sync.sh status              Fetch upstream and list new commits since UPSTREAM.json pinned SHAs
#   ./scripts/upstream-sync.sh diff [angular|angular-cli]
#                                                  Show upstream git diff on tracked compiler/build paths since pinned SHA
#   ./scripts/upstream-sync.sh pull                Pull latest origin/main in _submodules/* (ready to port changes)
#   ./scripts/upstream-sync.sh record              Update UPSTREAM.json with current HEAD SHAs in _submodules/*

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MANIFEST="$ROOT_DIR/UPSTREAM.json"

cmd="${1:-status}"
target_repo="${2:-all}"

read_field() {
  local repo="$1"
  local field="$2"
  node -e "
    const fs = require('fs');
    const data = JSON.parse(fs.readFileSync('$MANIFEST', 'utf8'));
    const val = data.repositories['$repo']['$field'];
    if (Array.isArray(val)) console.log(val.join(' '));
    else console.log(val);
  "
}

ensure_repo() {
  local repo="$1"
  local local_path="$ROOT_DIR/$(read_field "$repo" localPath)"
  local remote="$(read_field "$repo" remote)"
  local branch="$(read_field "$repo" branch)"
  local pinned="$(read_field "$repo" commit)"

  if [[ ! -d "$local_path/.git" ]]; then
    echo "Cloning $repo from $remote into $local_path..."
    mkdir -p "$(dirname "$local_path")"
    git clone --filter=blob:none "$remote" "$local_path"
    git -C "$local_path" checkout "$pinned" 2>/dev/null || git -C "$local_path" checkout "$branch"
  fi
}

repos_to_run() {
  if [[ "$target_repo" == "all" ]]; then
    echo "angular angular-cli"
  else
    echo "$target_repo"
  fi
}

case "$cmd" in
  ensure)
    for r in $(repos_to_run); do
      ensure_repo "$r"
      echo "[$r] Ready at $(git -C "$ROOT_DIR/$(read_field "$r" localPath)" rev-parse --short HEAD)"
    done
    ;;

  status)
    for r in $(repos_to_run); do
      ensure_repo "$r"
      local_path="$ROOT_DIR/$(read_field "$r" localPath)"
      branch="$(read_field "$r" branch)"
      pinned="$(read_field "$r" commit)"
      tracked="$(read_field "$r" trackedPaths)"

      echo "============================================================"
      echo "Repository : $r ($local_path)"
      echo "Pinned SHA : $pinned"
      git -C "$local_path" fetch --depth=200 origin "$branch" >/dev/null 2>&1 || git -C "$local_path" fetch origin "$branch" >/dev/null 2>&1
      upstream_sha="$(git -C "$local_path" rev-parse "origin/$branch")"
      echo "Upstream   : $upstream_sha (origin/$branch)"

      if [[ "$pinned" == "$upstream_sha" ]]; then
        echo "Status     : UP TO DATE (0 new commits)"
      elif git -C "$local_path" cat-file -e "${pinned}^{commit}" 2>/dev/null; then
        echo "New commits touching [$tracked]:"
        # shellcheck disable=SC2086
        git -C "$local_path" log --oneline "${pinned}..origin/${branch}" -- $tracked || true
      else
        echo "Note: shallow clone does not contain $pinned yet; run 'git -C $local_path fetch --unshallow' for full range log."
      fi
    done
    ;;

  diff)
    for r in $(repos_to_run); do
      ensure_repo "$r"
      local_path="$ROOT_DIR/$(read_field "$r" localPath)"
      branch="$(read_field "$r" branch)"
      pinned="$(read_field "$r" commit)"
      tracked="$(read_field "$r" trackedPaths)"
      git -C "$local_path" fetch --depth=200 origin "$branch" >/dev/null 2>&1 || true
      echo "=== Diff for $r ($pinned..origin/$branch) on [$tracked] ==="
      # shellcheck disable=SC2086
      git -C "$local_path" diff "${pinned}..origin/${branch}" -- $tracked
    done
    ;;

  pull)
    for r in $(repos_to_run); do
      ensure_repo "$r"
      local_path="$ROOT_DIR/$(read_field "$r" localPath)"
      branch="$(read_field "$r" branch)"
      echo "Pulling latest origin/$branch in $local_path..."
      git -C "$local_path" checkout "$branch"
      git -C "$local_path" pull --ff-only origin "$branch"
      git -C "$local_path" log -1 --oneline
    done
    ;;

  record)
    node -e "
      const fs = require('fs');
      const { execSync } = require('child_process');
      const manifest = JSON.parse(fs.readFileSync('$MANIFEST', 'utf8'));
      for (const [name, repo] of Object.entries(manifest.repositories)) {
        const dir = '$ROOT_DIR/' + repo.localPath;
        const out = execSync(\`git -C \"\${dir}\" log -1 --format=\"%H|%ci|%s\"\`, { encoding: 'utf8' }).trim();
        const [sha, date, subject] = out.split('|');
        repo.commit = sha;
        repo.commitDate = date;
        repo.commitSubject = subject;
        console.log(\`Recorded \${name} -> \${sha} (\${subject})\`);
      }
      fs.writeFileSync('$MANIFEST', JSON.stringify(manifest, null, 2) + '\n');
    "
    ;;

  *)
    echo "Usage: $0 {ensure|status|diff|pull|record} [angular|angular-cli]" >&2
    exit 1
    ;;
esac
