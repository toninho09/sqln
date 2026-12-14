#!/bin/sh
# Run the database tests with the Docker databases, one group at a time.
# Usage: scripts/test-integration.sh [--tls] [group ...]
#        scripts/test-integration.sh --running
#        scripts/test-integration.sh --plan
#
# Groups: sql, redis, kafka, http, mongodb, search, metrics, logs, cql. Without a group, all groups run.
# The script builds the tests before it starts a database. Each group starts
# only its services, runs only the tests that use them, and removes the services
# with their volumes.
# The variables of the other groups are not set, so their tests skip. Any other
# skip fails the run, and so does a filter of plan() that matches no test.
# With --tls, the script creates the test certificates, each group also starts its
# TLS services, and the TLS tests cannot skip. One group at a time needs less memory
# than the full TLS stack.
# With --running, the script runs the plan of all groups one time and starts no
# service. The caller starts all services first. With SQLN_TEST_TLS=1, no test can
# skip. The CI runs the groups one at a time with --tls.
# The tests without a database are not in a group: make test runs them.
# When you add a database test, add its target or module to plan(). A new TLS
# service goes in tls_services().

compose="docker compose -f compose.test.yaml"
all_groups="sql redis kafka http mongodb search metrics logs cql"

services() {
  case "$1" in
    sql) echo "postgres mysql cockroach tidb" ;;
    redis) echo "redis redis-open valkey" ;;
    kafka) echo "kafka schema-registry" ;;
    http) echo "clickhouse trino libsql" ;;
    mongodb) echo "mongodb" ;;
    search) echo "elasticsearch opensearch" ;;
    metrics) echo "prometheus" ;;
    logs) echo "loki" ;;
    cql) echo "cassandra scylla" ;;
  esac
}

# The services that --tls adds to a group.
tls_services() {
  case "$1" in
    sql) echo "postgres-tls mysql-tls" ;;
    redis) echo "redis-tls" ;;
    mongodb) echo "mongodb-tls" ;;
    search) echo "elasticsearch-tls" ;;
    metrics) echo "prometheus-tls" ;;
    logs) echo "loki-tls loki-tls-probe" ;;
    cql) echo "scylla-tls" ;;
  esac
}

# The connection variables of scripts/test-env.sh that the group keeps.
vars() {
  case "$1" in
    sql) echo "SQLN_TEST_POSTGRES SQLN_TEST_MYSQL SQLN_TEST_COCKROACH SQLN_TEST_TIDB" ;;
    redis) echo "SQLN_TEST_REDIS SQLN_TEST_REDIS_OPEN SQLN_TEST_VALKEY" ;;
    kafka) echo "SQLN_TEST_KAFKA SQLN_TEST_KAFKA_SASL SQLN_TEST_SCHEMA_REGISTRY" ;;
    http) echo "SQLN_TEST_CLICKHOUSE SQLN_TEST_TRINO SQLN_TEST_LIBSQL" ;;
    mongodb) echo "SQLN_TEST_MONGODB" ;;
    search) echo "SQLN_TEST_ELASTICSEARCH SQLN_TEST_OPENSEARCH" ;;
    metrics) echo "SQLN_TEST_PROMETHEUS SQLN_PROMETHEUS_TLS_PORT" ;;
    logs) echo "SQLN_TEST_LOKI SQLN_LOKI_TLS_PORT" ;;
    cql) echo "SQLN_TEST_CASSANDRA SQLN_TEST_SCYLLA" ;;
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
    http) printf '%s\n' "sqln data_edit_exec::" "sqln_http clickhouse::" "sqln_http trino::" "sqln_http libsql::" ;;
    mongodb) printf '%s\n' "sqln_mongodb" "sqln_runtime ai_schema::mongodb" ;;
    search) printf '%s\n' "sqln_http elasticsearch::" ;;
    metrics) printf '%s\n' "sqln_http prometheus::" "sqln_lang prometheus::" \
      "sqln_exec prometheus::" "sqln_ui prometheus::" "sqln prometheus::" ;;
    logs) printf '%s\n' "sqln_http loki::" "sqln_lang loki::" \
      "sqln_exec loki::" "sqln_ui loki::" "sqln loki::" ;;
    cql) printf '%s\n' "sqln_cassandra" "sqln batch::sources::cassandra_describe" \
      "sqln_runtime ai_schema::cassandra" ;;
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

# --plan prints the plan of all groups and runs nothing. make test and make check read
# it to check each filter without a database.
if [ "$1" = "--plan" ]; then
  full_plan
  exit 0
fi

if [ "$1" = "--running" ]; then
  . scripts/test-env.sh
  skips="SQLN_TEST_TLS"
  [ -n "$SQLN_TEST_TLS" ] && skips=""
  test_plan="$(full_plan)"
  # shellcheck disable=SC2046 # The targets are words without spaces.
  SQLN_TEST_PLAN="$test_plan" SQLN_TEST_ALLOWED_SKIPS="$skips" exec scripts/test-summary.sh \
    ${CI:+--locked} $(printf '%s\n' "$test_plan" | awk '{ print "--test", $1 }')
fi

tls=""
if [ "$1" = "--tls" ]; then
  tls=1
  compose="$compose --profile tls"
  shift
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

if [ -n "$tls" ]; then
  scripts/test-certs.sh || exit 1
  export SQLN_TEST_TLS=1
  tls_skip=""
else
  # No TLS service runs, so the TLS tests skip.
  unset SQLN_TEST_TLS
  tls_skip="SQLN_TEST_TLS"
fi

# The volumes hold only test data. Without --volumes, each run leaves new ones.
trap '$compose down --volumes >/dev/null 2>&1' EXIT
trap 'exit 130' INT TERM

status=0
for group in $groups; do
  up="$(services "$group")${tls:+ $(tls_services "$group")}"
  echo "== $group: $up"
  unset_args=""
  skips="$tls_skip"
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
  if $compose up -d --wait $up; then
    env $unset_args SQLN_TEST_PLAN="$(plan "$group")" \
      SQLN_TEST_ALLOWED_SKIPS="$skips" scripts/test-summary.sh --tests || status=1
  else
    $compose logs --no-color --tail 50 $up
    echo "the services of group $group did not start; see the logs above" >&2
    status=1
  fi
  $compose down --volumes
done

exit "$status"
