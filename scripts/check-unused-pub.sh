#!/bin/sh
# Fail if no production code uses a `pub` item, or builds a variant of a `pub`
# enum. The compiler reports such a private item, but not a `pub` item that no
# other crate uses.
#
# The check compares names, so it needs no build. Production code is src/ and
# crates/*/src/, without sqln-testkit, the `mod tests` blocks, and the files
# tests.rs. It reads the line format of rustfmt, so run `cargo fmt` first.
#
# Items: a declaration, an import, and a comment are not a use. An item whose
# name has another use, such as a field with the name of a method, passes.
#
# Variants: a pattern and a comparison do not build a variant. When a line is not
# clearly one of them, the variant passes. An enum with `Deserialize` passes,
# because a file or a message can give its values. A `#[default]` variant passes.
#
# scripts/unused-pub-allow.txt lists the items that only the tests use. An entry
# that the check does not need also fails, so the list stays short.

allow=scripts/unused-pub-allow.txt

find src crates/*/src crates/*/tests tests benches -name '*.rs' | LC_ALL=C sort |
  LC_ALL=C awk -v allow="$allow" '
function fail(message) {
  print "check-unused-pub: " message > "/dev/stderr"
  status = 1
}

# Counts the words of a line of code. A word after a declaration keyword is the
# name of the declaration, not a use.
function count_words(line,    words, n, i, word, last) {
  gsub(/[^A-Za-z0-9_]+/, " ", line)
  n = split(line, words, " ")
  last = ""
  for (i = 1; i <= n; i++) {
    word = words[i]
    if (last !~ /^(fn|const|static|struct|enum|type|trait|union)$/) {
      if (test) in_tests[word] = 1
      else used[word] = 1
    }
    # The name of `static mut NAME` is the third word.
    if (!(last == "static" && word == "mut")) last = word
  }
}

function add_item(item, file, number) {
  items++
  name[items] = item
  place[items] = file ":" number
  path[items] = file
}

# Records the item of a line that starts with plain `pub`.
function record(line, file, number,    words, n, i) {
  n = split(line, words, /[^A-Za-z0-9_]+/)
  for (i = 2; i < n; i++) {
    if (words[i] == "const" && words[i + 1] ~ /^(fn|async|unsafe|extern)$/) continue
    if (words[i] ~ /^(async|unsafe|extern|C)$/) continue
    if (words[i] !~ /^(fn|const|static|struct|enum|type|trait|union)$/) return
    if (words[i + 1] == "mut") i++
    add_item(words[i + 1], file, number)
    return
  }
}

# Follows the attributes and the body of each `pub enum`, and records its variants.
# Returns 1 for a line of an enum, because a declaration does not build a variant.
function read_enum(line, file, number,    indent, text) {
  match(line, /^ */)
  indent = RLENGTH
  text = substr(line, indent + 1)
  if (owner == "") {
    if (text ~ /^(pub(\([^)]*\))? )?enum [A-Za-z0-9_]+.*\{$/) {
      owner = text
      sub(/^.*enum /, "", owner)
      sub(/[^A-Za-z0-9_].*$/, "", owner)
      owner_indent = indent
      checked = !test && text ~ /^pub enum / && attributes !~ /Deserialize/
      attributes = ""
      is_default = 0
      return 1
    }
    # An attribute can have more than one line. Any other code ends the attributes.
    if (text ~ /^#\[/ || attribute_open) {
      attributes = attributes text
      attribute_open = text !~ /\]$/
    } else if (text != "") attributes = ""
    return 0
  }
  if (indent == owner_indent && text ~ /^\}/) {
    owner = ""
    return 1
  }
  if (indent == owner_indent + 4) {
    if (text ~ /^#\[default\]/) is_default = 1
    else if (text ~ /^[A-Z][A-Za-z0-9_]*(,|\(| \{| =|$)/) {
      sub(/[^A-Za-z0-9_].*$/, "", text)
      if (checked && !is_default) {
        variants++
        variant_owner[variants] = owner
        variant[variants] = text
        variant_place[variants] = file ":" number
        variant_path[variants] = file
      }
      is_default = 0
    }
  }
  return 1
}

# Removes the second argument of `matches!`, without its guard, when the call ends
# on the line.
function without_matches(line,    start, i, c, depth, comma, guard) {
  start = index(line, "matches!(")
  if (!start) return line
  depth = 0
  comma = 0
  for (i = start + 8; i <= length(line); i++) {
    c = substr(line, i, 1)
    if (index("([{", c)) depth++
    else if (index(")]}", c)) depth--
    else if (c == "," && depth == 1 && !comma) comma = i
    if (depth == 0) break
  }
  if (!comma || depth) return line
  guard = index(substr(line, comma, i - comma), " if ")
  return substr(line, 1, start - 1) substr(line, start + 9, comma - start - 9) " " \
    (guard ? substr(line, comma + guard) : substr(line, i)) " " without_matches(substr(line, i + 1))
}

# Removes the pattern of each `let`. A type after the pattern has no variant.
function without_lets(line,    out, equal) {
  out = ""
  while (match(line, /(^|[^A-Za-z0-9_])let /)) {
    out = out substr(line, 1, RSTART + RLENGTH - 1)
    line = substr(line, RSTART + RLENGTH)
    equal = index(line, " = ")
    if (!equal) break
    line = substr(line, equal)
  }
  return out line
}

# Removes the parts of a line that read a variant: patterns and comparisons. `after`
# is the next line of code.
function without_patterns(line, after,    arrow, arm, guard) {
  # The text of a string is not code. \047 is a single quote.
  gsub(/\047"\047/, "", line)
  gsub(/"([^"\\]|\\.)*"/, "", line)
  line = without_matches(without_lets(line))

  # An arm: the text before `=>` and before its guard. A call, an operator, or an
  # assignment says that the text is not only a pattern.
  arrow = index(line, "=>")
  arm = arrow ? substr(line, 1, arrow - 1) : ""
  if (match(arm, /(^|[ \t])if /)) {
    guard = substr(arm, RSTART)
    arm = substr(arm, 1, RSTART - 1)
  } else guard = ""
  if (arrow && arm !~ /&&|\|\||==|!=| = |!\(|\.[a-z]|(^|[^A-Za-z0-9_])[a-z_][A-Za-z0-9_]*\(/)
    line = guard substr(line, arrow)

  # The parts of an or-pattern. rustfmt starts each line after the first with `| `.
  gsub(/(^|[ \t])[ \t]*\| [A-Za-z0-9_:]+/, " | _", line)
  while (sub(/[A-Za-z0-9_:]*[A-Za-z0-9](\([^()]*\)| \{[^{}]*\})? \| /, "", line)) continue
  if (after ~ /^[ \t]*\| /) sub(/[A-Za-z0-9_:]+(\([^()]*\)| \{[^{}]*\})?$/, "", line)

  # The left side goes first and keeps the operator for the right side.
  gsub(/[A-Za-z0-9_:]+ (==|!=)/, "==", line)
  gsub(/== [&*]?[A-Za-z0-9_:]+/, "", line)
  return line
}

# Records the variants that a line can build: `Enum::Variant`, `Self::Variant` in an
# `impl` of the enum, and each single name, for the files that import variants.
function count_built(line, after, file,    rest, left, right, words, n, i) {
  if (line ~ /^[ \t]*(unsafe )?impl[ <]/) {
    impl_line = line
    gsub(/[^A-Za-z0-9_]+/, " ", impl_line)
  }
  if (line !~ /[A-Z]/) return
  if (line ~ /^[ \t]*(pub(\([^)]*\))? )?type [A-Za-z0-9_]+ = /) {
    right = line
    sub(/;.*$/, "", right)
    sub(/^.*::/, "", right)
    sub(/^.* = /, "", right)
    left = line
    sub(/ = .*$/, "", left)
    sub(/^.*type /, "", left)
    add_alias(right, left)
    return
  }
  if (!test) line = without_patterns(line, after)
  rest = line
  while (match(rest, /[A-Za-z0-9_]+::[A-Z][A-Za-z0-9_]*/)) {
    left = substr(rest, RSTART, RLENGTH)
    rest = substr(rest, RSTART + index(left, "::") + 1)
    right = substr(left, index(left, "::") + 2)
    sub(/::.*$/, "", left)
    if (left == "Self") {
      n = split(impl_line, words, " ")
      for (i = 1; i <= n; i++) built[test, words[i], right] = 1
    } else built[test, left, right] = 1
  }
  if (!imports_variants[file]) return
  gsub(/::[A-Za-z0-9_]+/, " ", line)
  gsub(/[^A-Za-z0-9_]+/, " ", line)
  n = split(line, words, " ")
  for (i = 1; i <= n; i++) if (words[i] ~ /^[A-Z]/) single[file, words[i]] = 1
}

function add_alias(target, other) {
  if (target ~ /^[A-Z]/ && other ~ /^[A-Z]/) aliases[target] = aliases[target] " " other
}

# Reads a complete `use` statement: the renames, and the enums whose variants it
# imports, as in `use Action::*` and `use Kind::{Table, View}`.
function read_import(text, file,    rest, word, other) {
  rest = text
  while (match(rest, /[A-Za-z0-9_]+ as [A-Za-z0-9_]+/)) {
    word = substr(rest, RSTART, RLENGTH)
    rest = substr(rest, RSTART + RLENGTH)
    other = word
    sub(/ as .*$/, "", word)
    sub(/^.* as /, "", other)
    # A rename hides the uses of the first name.
    if (test) in_tests[word] = 1
    else used[word] = 1
    add_alias(word, other)
  }
  rest = text
  while (match(rest, /[A-Z][A-Za-z0-9_]*::/)) {
    word = substr(rest, RSTART, RLENGTH - 2)
    rest = substr(rest, RSTART + RLENGTH)
    importers[test, word] = importers[test, word] " " file
    imports_variants[file] = 1
  }
}

# Returns 1 when the code of a mode (1 for the tests) can build a variant.
function builds(mode, enum_name, item,    files, n, i) {
  if ((mode, enum_name, item) in built) return 1
  n = split(importers[mode, enum_name], files, " ")
  for (i = 1; i <= n; i++) if ((files[i], item) in single) return 1
  return 0
}

function builds_any(mode, enum_name, item,    names, n, i) {
  if (builds(mode, enum_name, item)) return 1
  n = split(aliases[enum_name], names, " ")
  for (i = 1; i <= n; i++) if (builds(mode, names[i], item)) return 1
  return 0
}

# Reports an item without a use in production code.
function report(where, key, what, verb, tested) {
  if (!tested) {
    fail(where ": nothing " verb " `" what "`; remove it")
    if (key in allowed) needed[key] = 1
  } else if (key in allowed) {
    needed[key] = 1
  } else {
    fail(where ": only the tests " (verb == "uses" ? "use" : "build") " `" what \
      "`; remove it, or add \"" key "\" to " allow)
  }
}

BEGIN {
  while ((getline line < allow) > 0) {
    if (line ~ /^[ \t]*(#|$)/) continue
    split(line, entry, /[ \t]+/)
    allowed[entry[1] " " entry[2]] = 1
  }
  close(allow)
}

{
  file = $0
  test = file ~ /^(tests|benches)\// || file ~ /^crates\/[^\/]*\/tests\// ||
    file ~ /^crates\/testkit\// || file ~ /\/tests\.rs$/
  number = 0
  import = 0
  import_text = ""
  attribute = 0
  owner = ""
  attributes = ""
  attribute_open = 0
  impl_line = ""
  waiting = ""
  while ((getline line < file) > 0) {
    number++
    files_read = 1
    # A URL such as https://host is not a comment.
    sub(/^[ \t]*\/\/.*/, "", line)
    sub(/[ \t]+\/\/.*/, "", line)
    if (attribute && line ~ /^mod [a-z_]+ \{/) {
      count_built(waiting, "", file)
      waiting = ""
      test = 1
    }
    attribute = line ~ /^#\[cfg\(test\)\]/

    if (!import && line ~ /^[ \t]*(pub(\([^)]*\))? )?use /) import = 1
    if (import) {
      import_text = import_text " " line
      if (line ~ /;/) {
        read_import(import_text, file)
        import = 0
        import_text = ""
      }
      continue
    }

    if (!test && line ~ /^[ \t]*pub /) {
      code = line
      sub(/^[ \t]*/, "", code)
      record(code, file, number)
    }
    count_words(line)
    if (read_enum(line, file, number) || line ~ /^[ \t]*$/) continue
    # The next line of code can show that the end of this line is a pattern.
    count_built(waiting, line, file)
    waiting = line
  }
  count_built(waiting, "", file)
  close(file)
}

END {
  if (!files_read || !items || !variants) {
    fail("no source files found; run it from the repository root")
    exit 1
  }
  for (i = 1; i <= items; i++) {
    if (name[i] in used) continue
    report(place[i], path[i] " " name[i], name[i], "uses", (name[i] in in_tests))
  }
  for (i = 1; i <= variants; i++) {
    if (builds_any(0, variant_owner[i], variant[i])) continue
    what = variant_owner[i] "::" variant[i]
    report(variant_place[i], variant_path[i] " " what, what, "builds",
      builds_any(1, variant_owner[i], variant[i]))
  }
  for (key in allowed)
    if (!(key in needed)) fail(allow ": the entry \"" key "\" is not necessary; remove it")
  exit status
}
'
