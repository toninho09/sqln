#!/bin/sh
# Print the documents that can be stale after the change of the working tree:
# the documents that name a changed file, the section of docs/FEATURE-MAP.md
# whose "Files:" line names it, the documents of the rules below, and the
# decisions that name a changed action or setting. A document
# that the change already edits gets "(changed)". The script only advises and
# never fails; .agents/skills/deliver/references/documents.md lists the documents
# that depend on what the change does, not on its files.
#
# The changed files are the ones that differ from HEAD and the untracked ones.
# Usage: [BASE=<ref>] scripts/doc-impact.sh [--user-docs] [<path>...]
#   BASE         compare with this ref instead of HEAD, for example BASE=HEAD~1.
#   --user-docs  leave out the documents for agents: AGENTS.md,
#                docs/AGENT-REFERENCE.md, and .agents/skills/.
#   <path>       use only the changed files in these files or folders.

set -eu
cd "$(dirname "$0")/.."

user_docs=
if [ "${1:-}" = --user-docs ]; then
  user_docs=1
  shift
fi
case ${1:-} in
  -*) echo "usage: [BASE=<ref>] scripts/doc-impact.sh [--user-docs] [<path>...]" >&2; exit 2 ;;
esac

# Keeps the lines of standard input that are one of the paths of the arguments or
# under one of them. Without arguments it keeps all lines.
under() {
  awk -v paths="$*" '
    BEGIN { n = split(paths, list, " "); for (i = 1; i <= n; i++) sub(/\/+$/, "", list[i]) }
    n == 0 { print; next }
    { for (i = 1; i <= n; i++) if ($0 == list[i] || index($0, list[i] "/") == 1) { print; next } }
  '
}

base=${BASE:-HEAD}
untracked=$(git ls-files --others --exclude-standard)
# All the changed files: a document among them gets "(changed)".
changed=$(printf '%s\n%s\n' "$(git diff --name-only "$base")" "$untracked" | sed '/^$/d' | sort -u)
files=$(printf '%s\n' "$changed" | under "$@" | sed '/^$/d')
added=$(printf '%s\n%s\n' "$(git diff --name-only --diff-filter=A "$base")" "$untracked" | sed '/^$/d' | sort -u | under "$@")
if [ -z "$changed" ]; then
  echo "doc-impact: no file changed"
  exit 0
fi
if [ -z "$files" ]; then
  echo "doc-impact: no changed file in $*"
  exit 0
fi

out=$(mktemp)
trap 'rm -f "$out"' EXIT
# One line per finding: the document, the reason, and the file, with tabs.
add() { printf '%s\t%s\t%s\n' "$1" "$2" "$3" >> "$out"; }

code=$(printf '%s\n' "$files" | grep -E '^(src|crates|tests|benches|scripts)/' || true)

# 1. The sections of docs/FEATURE-MAP.md whose "Files:" line names a changed file
#    or one of its folders.
if [ -n "$code" ]; then
  printf '%s\n' "$code" | awk -F '`' '
    FNR == NR { changed[$0] = 1; next }
    /^## [0-9]+\. / { section = substr($0, 4); next }
    /^Files: / {
      for (i = 2; i <= NF; i += 2) {
        for (f in changed) {
          if (f == $i || (substr($i, length($i)) == "/" && index(f, $i) == 1)) {
            printf "docs/FEATURE-MAP.md \"%s\"\tits Files: line names\t%s\n", section, f
          }
        }
      }
    }
  ' - docs/FEATURE-MAP.md >> "$out"
fi

# 2. The documents that name a changed file. Dated records (decisions, plan) and
#    the map (above) are left out.
for file in $code; do
  pattern="(^|[^A-Za-z0-9_./-])$(printf '%s' "$file" | sed 's/[.[\*^$()+?{}|]/\\&/g')"
  git grep --untracked -l -E "$pattern" -- AGENTS.md README.md docs .agents/skills \
    ':!docs/decisions' ':!docs/DECISIONS.md' ':!docs/plan' ':!docs/FEATURE-MAP.md' 2>/dev/null |
    while read -r doc; do add "$doc" names "$file"; done
done

# 3. The rules for documents that describe a file without its name.
for file in $files; do
  case $file in
    crates/core/src/input/catalog.rs | crates/core/src/input/action.rs)
      add docs/KEYMAP.md "a key or a command" "$file" ;;
    crates/ui/src/settings/fields.rs | crates/store/src/store/config.rs)
      add docs/SETTINGS.md "a setting" "$file"
      add "docs/images/settings-*.png (skill update-screenshots)" "a setting" "$file" ;;
    crates/core/src/text/cli.rs | src/main.rs | src/batch.rs | src/batch/*)
      add docs/CLI.md "the command line" "$file" ;;
    crates/ui/src/ui/*.rs)
      add "docs/ui/ (the sketch of the screen)" "the drawing" "$file"
      add "docs/images/ (skill update-screenshots)" "the drawing" "$file"
      add "site/landing/ (make tapes)" "the drawing" "$file" ;;
    crates/lang/src/*/guide.md | crates/sql/src/sql/cql/guide.md) ;;
    crates/lang/src/*/*)
      lang=${file#crates/lang/src/}; lang=${lang%%/*}
      [ -f "crates/lang/src/$lang/guide.md" ] && add "crates/lang/src/$lang/guide.md" "the language" "$file" ;;
    crates/sql/src/sql/cql/*)
      add crates/sql/src/sql/cql/guide.md "the language" "$file" ;;
    Cargo.toml)
      if git diff "$base" -- Cargo.toml | grep -q '^[-+]version *='; then
        add "docs/ui/ (the version in the sketches)" "the version" Cargo.toml
        add "docs/images/ (make screenshots)" "the version" Cargo.toml
      fi ;;
  esac
done
for file in $added; do
  case $file in
    src/*.rs | crates/*/src/*.rs)
      add "docs/FEATURE-MAP.md (the Files: line of its feature)" "a new file" "$file"
      add "docs/architecture/02-crates-and-modules.md (the module list)" "a new file" "$file" ;;
    .agents/skills/*/SKILL.md)
      add "AGENTS.md (the Skills table)" "a new skill" "$file" ;;
  esac
done

# 4. The decisions that name an action or a setting that the diff changes: the
#    rules to read before a change of behavior. The names come from the changed
#    lines: the action names of the key catalog (not the keys in &[...]), and the
#    fields of the configuration as their camelCase JSON keys.
names=
for file in $files; do
  case $file in
    crates/core/src/input/catalog.rs)
      names="$names $(git diff -U0 "$base" -- "$file" | grep -E '^[-+][^-+]' |
        sed 's/&\[[^]]*\]//g' | grep -o -E '"[a-z][A-Za-z]*"' | tr -d '"' || true)" ;;
    crates/store/src/store/config.rs)
      names="$names $(git diff -U0 "$base" -- "$file" | grep -E '^[-+][^-+]' |
        sed -n 's/^[-+][[:space:]]*pub \([a-z][a-z0-9_]*\):.*/\1/p' |
        awk -F _ '{ s = $1; for (i = 2; i <= NF; i++) s = s toupper(substr($i, 1, 1)) substr($i, 2); print s }' || true)" ;;
  esac
done
for name in $(printf '%s\n' $names | sort -u); do
  scripts/decisions-for.sh --list "$name" | while IFS="$(printf '\t')" read -r doc heading text; do
    add "$doc \"$heading\"" "read: names" "$text"
  done
done

if [ -n "$user_docs" ]; then
  grep -v -E '^(AGENTS\.md|docs/AGENT-REFERENCE\.md|\.agents/)' "$out" > "$out.user" || true
  mv "$out.user" "$out"
fi

if [ ! -s "$out" ]; then
  echo "doc-impact: no document names or describes the changed files"
  exit 0
fi

# Group the files of each document and reason; show three files and count the rest.
printf '%s\n' "$changed" | awk -F '\t' '
  FNR == NR { changed[$0] = 1; next }
  !(($1, $2, $3) in seen) {
    seen[$1, $2, $3] = 1
    if (!($1 in docs)) { docs[$1] = 1; order[++n] = $1 }
    key = $1 SUBSEP $2
    if (!(key in count)) { reasons[$1] = reasons[$1] SUBSEP $2 }
    count[key]++
    if (count[key] <= 3) list[key] = list[key] (count[key] > 1 ? ", " : "") $3
  }
  END {
    for (i = 1; i <= n; i++) {
      doc = order[i]; path = doc; sub(/ .*/, "", path)
      line = doc
      edited = path in changed
      if (!edited && substr(path, length(path)) == "/")
        for (f in changed) if (index(f, path) == 1) { edited = 1; break }
      if (edited) line = line " (changed)"
      line = line ":"
      m = split(substr(reasons[doc], 2), names, SUBSEP)
      for (j = 1; j <= m; j++) {
        key = doc SUBSEP names[j]
        line = line (j > 1 ? ";" : "") " " names[j] " " list[key]
        if (count[key] > 3) line = line " (+" count[key] - 3 " more)"
      }
      print line
    }
  }
' - "$out" | sort
