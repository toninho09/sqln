#!/bin/sh
# Print the cargo package arguments for the packages that the working tree
# changed and for the workspace packages that depend on them, for example
# "-p sqln-sql -p sqln-exec -p sqln". Print "--workspace" when a root Cargo
# file changed, and nothing when no package changed (documents and scripts).
#
# The changed files are the ones that differ from HEAD and the untracked ones.
# Usage: [BASE=<ref>] scripts/changed-packages.sh
#   BASE  compare with this ref instead of HEAD, for example BASE=main.

set -eu
cd "$(dirname "$0")/.."

files=$( {
  git diff --name-only "${BASE:-HEAD}"
  git ls-files --others --exclude-standard
} | sort -u)

changed=
for file in $files; do
  case "$file" in
    Cargo.toml | Cargo.lock) echo --workspace; exit 0 ;;
    crates/*/*)
      dir=${file#crates/}; dir=crates/${dir%%/*}
      [ -f "$dir/Cargo.toml" ] || continue
      name=$(awk -F '"' '/^\[package\]/ { on = 1; next } /^\[/ { on = 0 } on && /^name *=/ { print $2; exit }' "$dir/Cargo.toml")
      ;;
    src/* | tests/* | benches/* | build.rs) name=sqln ;;
    *) continue ;;
  esac
  case " $changed " in *" $name "*) ;; *) changed="$changed $name" ;; esac
done
[ -n "$changed" ] || exit 0

# Add the workspace packages that depend on a changed package.
root=$(pwd)
all=$(for name in $changed; do
  echo "$name"
  cargo tree --workspace --offline -i "$name" -e normal,dev --prefix none --format '{p}' 2>/dev/null |
    awk -v root="$root" 'index($0, "(" root) { print $1 }'
done | sort -u)

for name in $all; do printf -- '-p %s ' "$name"; done
echo
