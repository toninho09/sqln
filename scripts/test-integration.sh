#!/bin/sh
# Run the database tests with the Docker databases, one group at a time.
# Usage: scripts/test-integration.sh [group ...]
#        scripts/test-integration.sh --running
#
# Groups: sql, redis, kafka, http, mongodb, search. Without a group, all groups run.
# The script builds the tests before it starts a database. Each group starts
# only its services, runs only the tests that use them, and stops the services.
# The variables of the other groups are not set, so their tests skip. Any other
# skip fails the run, and so does a filter of plan() that matches no test.
# With --running, the script runs the plan of all groups one time and starts no
# service. The caller starts all services first. With SQLN_TEST_TLS=1, no test can
# skip. The CI uses this form.
# The tests without a database are not in a group: make test runs them.
# When you add a database test, add its target or module to plan().

compose="docker compose -f compose.test.yaml"
all_groups="sql redis kafka http mongodb search"

services() {
  case "$1" in
    sql) echo "postgres mysql cockroach tidb" ;;
    redis) echo "redis redis-open valkey" ;;
    kafka) echo "kafka schema-registry" ;;
    http) echo "clickhouse libsql" ;;
    mongodb) echo "mongodb" ;;
    search) echo "elasticsearch opensearch" ;;
  esac
}

# The connection variables of scripts/test-env.sh that the group keeps.
vars() {
  case "$1" in
    sql) echo "SQLN_TEST_POSTGRES SQLN_TEST_MYSQL SQLN_TEST_COCKROACH SQLN_TEST_TIDB" ;;
    redis) echo "SQLN_TEST_REDIS SQLN_TEST_REDIS_OPEN SQLN_TEST_VALKEY" ;;
    kafka) echo "SQLN_TEST_KAFKA SQLN_TEST_KAFKA_SASL SQLN_TEST_SCHEMA_REGISTRY" ;;
    http) echo "SQLN_TEST_CLICKHOUSE SQLN_TEST_LIBSQL" ;;
    mongodb) echo "SQLN_TEST_MONGODB" ;;
    search) echo "SQLN_TEST_ELASTICSEARCH SQLN_TEST_OPENSEARCH" ;;
  esac
}

# One line for each test target: the target name, then its test filters.
# A filter selects the tests whose path contains it. No filter runs all tests.
plan() {
  case "$1" in
    sql) printf '%s\n' \
      "sqln servers:: auth:: refused:: batch:: query_parameters:: data_edit_exec:: agent::" \
      "sqln_postgres" \
      "sqln_mysql" \
      "sqln_runtime ai_schema::" ;;
    redis) printf '%s\n' "sqln redis:: agent::" ;;
    kafka) printf '%s\n' "sqln kafka:: ai_explain::" ;;
    http) printf '%s\n' "sqln data_edit_exec::" "sqln_clickhouse" "sqln_libsql" ;;
    mongodb) printf '%s\n' "sqln_mongodb" "sqln_runtime ai_schema::mongodb" ;;
    search) printf '%s\n' "sqln_elasticsearch" ;;
  esac
}

# The plan of all groups, with one line for each target. Two lines of one target
# would run the same test binary two times at the same time.
full_plan() {
  for group in $all_groups; do plan "$group"; done | awk '
    !($1 in seen) { seen[$1] = 1; order[++count] = $1 }
    NF == 1 { whole[$1] = 1 }
    {
      for (i = 2; i <= NF; i++)
        if (!(($1, $i) in known)) { known[$1, $i] = 1; filters[$1] = filters[$1] " " $i }
    }
    END {
      for (i = 1; i <= count; i++)
        print order[i] (order[i] in whole ? "" : filters[order[i]])
    }
  '
}

if [ "$1" = "--running" ]; then
  . scripts/test-env.sh
  skips="SQLN_TEST_TLS"
  [ -n "$SQLN_TEST_TLS" ] && skips=""
  test_plan="$(full_plan)"
  # shellcheck disable=SC2046 # The targets are words without spaces.
  SQLN_TEST_PLAN="$test_plan" SQLN_TEST_ALLOWED_SKIPS="$skips" exec scripts/test-summary.sh \
    ${CI:+--locked} $(printf '%s\n' "$test_plan" | awk '{ print "--test", $1 }')
fi

groups="${*:-$all_groups}"
for group in $groups; do
  if [ -z "$(services "$group")" ]; then
    echo "unknown group: $group. Use one or more of: $all_groups" >&2
    exit 2
  fi
done

# Build first, so that the databases do not wait for the compiler.
echo "building the tests"
cargo test --workspace --tests --no-run --quiet || exit 1

. scripts/test-env.sh
db_vars="$(grep -o 'SQLN_TEST_[A-Z_]*' scripts/test-env.sh | sort -u)"

trap '$compose down >/dev/null 2>&1' EXIT
trap 'exit 130' INT TERM

status=0
for group in $groups; do
  echo "== $group: $(services "$group")"
  # The TLS services are not in a group, so the TLS tests skip.
  unset_args="-u SQLN_TEST_TLS"
  skips="SQLN_TEST_TLS"
  for var in $db_vars; do
    case " $(vars "$group") " in
      *" $var "*) ;;
      *)
        unset_args="$unset_args -u $var"
        skips="$skips $var"
        ;;
    esac
  done
  # shellcheck disable=SC2046,SC2086 # The lists are words without spaces.
  if $compose up -d --wait $(services "$group"); then
    env $unset_args SQLN_TEST_PLAN="$(plan "$group")" \
      SQLN_TEST_ALLOWED_SKIPS="$skips" scripts/test-summary.sh --tests || status=1
  else
    $compose logs --no-color --tail 50 $(services "$group")
    echo "the services of group $group did not start; see the logs above" >&2
    status=1
  fi
  $compose down
done

exit "$status"
