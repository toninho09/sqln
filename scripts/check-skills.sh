#!/bin/sh
# Fail if an agent skill of .agents/skills/ breaks the portable format, so pi,
# Claude Code, and the other harnesses find and load each skill.
#
# Each folder must hold a SKILL.md of at most 4096 bytes. Its frontmatter holds
# only `name` (the name of the folder: lower case letters, digits, hyphens) and
# `description` (at most 300 characters). .claude/skills must be a symlink to
# ../.agents/skills, because Claude Code reads only that folder. The Skills table
# of AGENTS.md must list each skill, and each "skill `name`" of AGENTS.md,
# docs/AGENT-REFERENCE.md, and the skills must name a skill that exists. Each
# symbol in backticks of a skill must be in the code, and no skill uses grep -r.
# Usage: scripts/check-skills.sh

cd "$(dirname "$0")/.." || exit 1
status=0
fail() {
  echo "check-skills: $1" >&2
  status=1
}

[ "$(readlink .claude/skills)" = "../.agents/skills" ] ||
  fail ".claude/skills is not a symlink to ../.agents/skills"

for dir in .agents/skills/*/; do
  dir=${dir%/}
  folder=${dir##*/}
  file="$dir/SKILL.md"
  if [ ! -f "$file" ]; then
    fail "$dir has no SKILL.md"
    continue
  fi
  [ "$(wc -c < "$file")" -le 4096 ] || fail "$file is larger than 4096 bytes"
  # The lines between the first two --- lines.
  front=$(awk 'NR == 1 && $0 != "---" { exit } NR > 1 && $0 == "---" { exit } NR > 1 { print }' "$file")
  [ -n "$front" ] || fail "$file has no frontmatter"
  name=$(printf '%s\n' "$front" | sed -n 's/^name: *//p')
  description=$(printf '%s\n' "$front" | sed -n 's/^description: *//p')
  [ "$name" = "$folder" ] || fail "$file: name '$name' is not the folder name '$folder'"
  printf '%s' "$name" | grep -Eq '^[a-z0-9-]+$' || fail "$file: name '$name' has characters other than a-z, 0-9, and -"
  [ -n "$description" ] || fail "$file has no description"
  [ "$(printf '%s' "$description" | wc -m)" -le 300 ] || fail "$file: description is longer than 300 characters"
  other=$(printf '%s\n' "$front" | grep -Ev '^(name|description):' | head -1)
  [ -z "$other" ] || fail "$file: field other than name and description: $other"
  # The Skills table of AGENTS.md has one row for each skill.
  grep -q "^| \`$folder\` |" AGENTS.md || fail "the Skills table of AGENTS.md has no row for $folder"
done

# Each "skill `name`" of AGENTS.md, docs/AGENT-REFERENCE.md, docs/WHERE-TO-START.md,
# and the skills names a skill that exists.
for name in $(grep -rhoi 'skill `[a-z0-9-]*`' AGENTS.md docs/AGENT-REFERENCE.md docs/WHERE-TO-START.md .agents/skills |
  sed 's/.*`\(.*\)`/\1/' | sort -u); do
  [ -f ".agents/skills/$name/SKILL.md" ] || fail "skill '$name' is named but .agents/skills/$name/SKILL.md does not exist"
done

# A skill searches with git grep, because grep -r also reads the generated files of
# target/ and book/. Only a command with arguments counts, not the name `grep -r`.
grep -n -E 'grep -[A-Za-z]*[rR][A-Za-z]* [^`]' .agents/skills/*/SKILL.md .agents/skills/*/references/*.md |
  grep -v -E 'git grep -[A-Za-z]*[rR]' |
  while IFS=: read -r file line _; do
    echo "check-skills: $file:$line uses grep -r; use git grep -n --untracked" >&2
  done 2>&1 | grep . >&2 && status=1

# Each symbol in backticks of the skills is in the code. A symbol has `_`, an
# upper case letter after a lower case letter, or two upper case words
# (`perform_chart`, `ExportFormat`, `Modal::ALL`). A camelCase JSON key such as
# `chartNumbers` can come from the snake_case field `chart_numbers`.
work=$(mktemp -d) || exit 1
trap 'rm -rf "$work"' EXIT
grep -oh '`[^`]*`' .agents/skills/*/SKILL.md .agents/skills/*/references/*.md | tr -d '`' |
  sed 's/()$//' | grep -E '^[A-Za-z_][A-Za-z0-9_]*(::[A-Za-z_][A-Za-z0-9_]*)*$' |
  tr ':' '\n' | grep -E '_|[a-z][A-Z]|^[A-Z][a-z0-9]+[A-Z]' | sort -u > "$work/names"
sed 's/\([a-z0-9]\)\([A-Z]\)/\1_\2/g' "$work/names" | tr '[:upper:]' '[:lower:]' > "$work/snake"
git grep --untracked -o -h -w -F -f "$work/names" -f "$work/snake" -- \
  src crates tests scripts benches ':!*.md' | sort -u > "$work/found"
paste -d ' ' "$work/names" "$work/snake" | while read -r name snake; do
  grep -qxF "$name" "$work/found" || grep -qxF "$snake" "$work/found" ||
    echo "check-skills: a skill names \`$name\`, but the code has no such symbol" >&2
done > /dev/null 2> "$work/missing"
[ -s "$work/missing" ] && cat "$work/missing" >&2 && status=1

exit "$status"
