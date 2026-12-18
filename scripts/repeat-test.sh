#!/bin/sh
# Runs a test many times and counts the failures, to prove that a test fails only
# sometimes, and that a fix removes the failures. It builds one time, then runs
# the selection N times and prints the output of the first failure.
#
# Usage: F=<test> [P=<package>] [T=<target>] [N=20] scripts/repeat-test.sh
#   (or make repeat-test F=... with the same variables)

set -u
cd "$(dirname "$0")/.."

F=${F:-}
P=${P:-}
T=${T:-}
N=${N:-20}
if [ -z "$F" ]; then
  echo "repeat-test: give F=<test name>" >&2
  exit 2
fi
case $N in
  '' | *[!0-9]* | 0) echo "repeat-test: N must be a number above 0" >&2; exit 2 ;;
esac

# The same selection as make test.
set -- ${P:+-p "$P"}
[ -n "$P" ] || set -- --workspace
[ -z "$T" ] || set -- "$@" --test "$T"

if ! output=$(cargo test "$@" --no-run 2>&1); then
  printf '%s\n' "$output"
  echo "repeat-test: the build failed" >&2
  exit 1
fi

failed=0
first=
run=1
while [ "$run" -le "$N" ]; do
  output=$(cargo test "$@" "$F" 2>&1)
  status=$?
  if [ "$run" -eq 1 ] && [ "$status" -eq 0 ] &&
    ! printf '%s\n' "$output" | grep -Eq '^running [1-9][0-9]* tests?$'; then
    echo "repeat-test: no test matched P='$P' T='$T' F='$F'" >&2
    exit 1
  fi
  if [ "$status" -ne 0 ]; then
    failed=$((failed + 1))
    [ -n "$first" ] || first=$output
  fi
  run=$((run + 1))
done

echo "repeat-test: $failed of $N runs failed"
if [ "$failed" -gt 0 ]; then
  echo "The output of the first failure:"
  printf '%s\n' "$first"
  exit 1
fi
