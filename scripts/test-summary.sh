#!/bin/sh
# Run cargo test and print a one-line summary. On failure, list the failing tests.
# Usage: scripts/test-summary.sh [cargo test target flags]
#
# Test binaries run in parallel, with one binary per two logical CPUs and
# four test threads each. This overlaps waits without excessive CPU load.
# A failure counts at once: there is no second run, so an unstable test shows.
#
# SQLN_TEST_PLAN selects the test targets: one line for each target, with the
# target name and then its test filters. Without it, all test targets run.
# With a plan, each filter must match a test, and a test that prints "skipped:"
# fails the run. Without a plan, the run checks the filters of the plan of
# scripts/test-integration.sh. SQLN_TEST_ALLOWED_SKIPS holds the variables that the run leaves
# out on purpose: a test can skip when its message names one of them.
# SQLN_TEST_PACKAGES holds the package arguments, for example "-p sqln-sql -p sqln";
# by default, --workspace.
# Other libtest arguments are not supported; run cargo test directly for those.
#
# Each failing test adds a line to target/test-failures.log: the time, the test
# binary, and the test name. The log outlives the run, so a test that fails only
# sometimes shows up: sort -k3 target/test-failures.log | uniq -c -f2.

set -eu

dir="$(mktemp -d)"
status=0
plan="${SQLN_TEST_PLAN:-}"
packages="${SQLN_TEST_PACKAGES:---workspace}"

# Build only; the binaries run separately below.
# shellcheck disable=SC2086 # the package arguments split on spaces
if ! cargo test $packages --no-run --message-format=json-render-diagnostics "$@" >"$dir/build.json" 2>"$dir/build.err"; then
  cat "$dir/build.err"
  rm -rf "$dir"
  exit 1
fi

# Collect the test executables: the artifacts built with the test profile flag.
# target/debug/sqln is the application binary, not a test harness, and its
# profile says "test":false. The flag does not depend on the build folder
# layout, which changed in Cargo 1.100. The largest binaries hold the longest
# waits, so they start first and their waits overlap with the rest.
# Each line of bins has the target name, a tab, and the executable. Only the
# integration test targets (kind "test") have a name; the plan selects by it.
awk '/"profile":[{][^}]*"test":true[}]/ && match($0, /"executable":"[^"]+"/) {
  bin = substr($0, RSTART + 14, RLENGTH - 15)
  name = "-"
  if (match($0, /"target":[{]"kind":\["test"\][^}]*/)) {
    target = substr($0, RSTART, RLENGTH)
    if (match(target, /"name":"[^"]+"/)) name = substr(target, RSTART + 8, RLENGTH - 9)
  }
  print name "\t" bin
}' "$dir/build.json" | sort -u | while IFS="$(printf '\t')" read -r name bin; do
  printf '%s\t%s\t%s\n' "$(wc -c <"$bin")" "$name" "$bin"
done | sort -rn | cut -f 2- >"$dir/bins"

# Each line of runs has the executable, a tab, and the test filters.
# Checks that each target and filter of a plan matches a test, and prints the
# executable and the filters of each line.
plan_runs() {
  printf '%s\n' "$1" | while read -r target filters; do
    [ -n "$target" ] || continue
    bin="$(awk -F '\t' -v t="$target" '$1 == t { print $2; exit }' "$dir/bins")"
    if [ -z "$bin" ]; then
      echo "no integration test target named $target; check SQLN_TEST_PLAN" >&2
      exit 1
    fi
    # An empty filter lists all the tests of a target without filters.
    for filter in ${filters:-""}; do
      if ! "$bin" --list "$filter" 2>/dev/null | grep -q ": test$"; then
        echo "no test of $target matches '$filter'; check SQLN_TEST_PLAN" >&2
        exit 1
      fi
    done
    printf '%s\t%s\n' "$bin" "$filters"
  done
}

if [ -n "$plan" ]; then
  if ! plan_runs "$plan" >"$dir/runs"; then
    rm -rf "$dir"
    exit 1
  fi
else
  # The full suite also checks the plan of make test-integration, so that a moved or
  # renamed database test fails here and not only when its group runs. A run of
  # some packages builds only some targets, so it skips this check.
  if [ -z "${SQLN_TEST_PACKAGES:-}" ] && { [ $# -eq 0 ] || [ "$*" = "--tests" ]; }; then
    if ! plan_runs "$(scripts/test-integration.sh --plan)" >/dev/null; then
      echo "fix plan() in scripts/test-integration.sh" >&2
      rm -rf "$dir"
      exit 1
    fi
  fi
  awk -F '\t' '{ print $2 "\t" }' "$dir/bins" >"$dir/runs"
fi

cpus="$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 2)"
jobs="$(( (cpus + 1) / 2 ))"
if [ "$jobs" -lt 1 ]; then jobs=1; fi
threads=4
# The skip messages are in the output of the tests that pass.
output=""
if [ -n "$plan" ]; then output="--show-output"; fi
tr '\n' '\0' <"$dir/runs" | DIR="$dir" THREADS="$threads" OUTPUT="$output" xargs -0 -P "$jobs" -n 1 sh -c '
  tab="$(printf "\t")"
  bin="${1%%"$tab"*}"
  filters="${1#*"$tab"}"
  name="$(printf "%s" "$bin" | cksum | cut -d " " -f 1)"
  # The filters are words without spaces; each one is an argument.
  # shellcheck disable=SC2086
  if "$bin" --quiet --test-threads="$THREADS" $OUTPUT $filters >"$DIR/log-$name" 2>&1; then
    :
  else
    printf "%s\n" "$bin" >>"$DIR/failed"
  fi
' sh


if [ -f "$dir/failed" ]; then
  status=1
fi

awk '
  /^test result:/ {
    for (i = 1; i <= NF; i++) {
      if ($i == "passed;") passed += $(i - 1)
      if ($i == "failed;") failed += $(i - 1)
      if ($i == "ignored;") ignored += $(i - 1)
    }
  }
  END { printf "tests: %d passed, %d failed, %d ignored\n", passed, failed, ignored }
' "$dir"/log-* 2>/dev/null || echo "tests: 0 passed, 0 failed, 0 ignored"

if [ "$status" -ne 0 ]; then
  echo "failing tests:"
  printed=0
  while IFS= read -r bin; do
    name="$(printf "%s" "$bin" | cksum | cut -d " " -f 1)"
    log="$dir/log-$name"
    if grep -q "^failures:" "$log"; then
      sed -n "/^failures:/,\$p" "$log"
    else
      cat "$log"
    fi
    printed=1
  done <"$dir/failed"
  if [ "$printed" -eq 0 ]; then
    echo "no test output; see the build or run logs"
  fi
  # Keep the failures for later: one line per failing test, or per binary when
  # its output names no test.
  history="target/test-failures.log"
  mkdir -p target
  when="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  while IFS= read -r bin; do
    name="$(printf "%s" "$bin" | cksum | cut -d " " -f 1)"
    base="$(basename "$bin")"
    tests="$(sed -n 's/^---- \(.*\) stdout ----$/\1/p' "$dir/log-$name")"
    printf '%s\n' "${tests:--}" | while IFS= read -r test; do
      printf '%s\t%s\t%s\n' "$when" "${base%-*}" "$test"
    done
  done <"$dir/failed" >>"$history"
  echo "failures recorded in $history"
fi

if [ -n "$plan" ]; then
  cat "$dir"/log-* | awk -v allowed="${SQLN_TEST_ALLOWED_SKIPS:-}" '
    BEGIN { count = split(allowed, names, " ") }
    /^skipped:/ {
      line = $0
      gsub(/[^A-Z0-9_]+/, " ", line)
      for (i = 1; i <= count; i++) if (index(" " line " ", " " names[i] " ")) next
      print
    }
  ' | sort | uniq -c >"$dir/skips"
  if [ -s "$dir/skips" ]; then
    echo "tests that must not skip:"
    cat "$dir/skips"
    status=1
  fi
fi

rm -rf "$dir"
exit "$status"
