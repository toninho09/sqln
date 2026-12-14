#!/bin/sh
# Source this file before the server tests: . scripts/test-env.sh
ROOT="$(pwd)"
export SQLN_CERTS="$ROOT/.test-certs"
export SQLN_PG_TLS_PORT=54330
export SQLN_MYSQL_TLS_PORT=33070
# tests/servers.rs uses these connection texts.
export SQLN_TEST_POSTGRES='postgres://postgres:spike@127.0.0.1:54329/spike'
export SQLN_TEST_MYSQL='mysql://root:spike@127.0.0.1:33069/spike'
# Servers that speak the PostgreSQL or MySQL protocol.
export SQLN_TEST_COCKROACH='postgres://root@127.0.0.1:26259/defaultdb?sslmode=disable'
export SQLN_TEST_TIDB='mysql://root@127.0.0.1:40009/test'
# HTTP connectors.
export SQLN_TEST_CLICKHOUSE='clickhouse://sqln:spike@127.0.0.1:18123/default'
export SQLN_TEST_TRINO='trino://sqln@127.0.0.1:18088/memory'
export SQLN_TEST_LIBSQL='libsql://127.0.0.1:18080'
# crates/mongodb/tests uses these connection texts.
export SQLN_TEST_MONGODB='mongodb://sqln:spike@127.0.0.1:27018/sqln?authSource=admin'
export SQLN_MONGODB_TLS_PORT=27019
# crates/http/tests (elasticsearch) uses these connection texts.
export SQLN_TEST_ELASTICSEARCH='elasticsearch://elastic:spike@127.0.0.1:19200'
export SQLN_TEST_OPENSEARCH='opensearch://127.0.0.1:19201'
export SQLN_ELASTIC_TLS_PORT=19202
# crates/http/tests (prometheus) uses these connection texts.
export SQLN_TEST_PROMETHEUS='prometheus://127.0.0.1:19090'
export SQLN_PROMETHEUS_TLS_PORT=19443
# crates/http/tests (loki) and tests/loki.rs use these connection texts.
export SQLN_TEST_LOKI='loki://127.0.0.1:13100'
export SQLN_LOKI_TLS_PORT=13443
# crates/cassandra/tests uses these connection texts.
export SQLN_TEST_CASSANDRA='cassandra://127.0.0.1:19042'
export SQLN_TEST_SCYLLA='scylladb://cassandra:cassandra@127.0.0.1:19043'
export SQLN_SCYLLA_TLS_PORT=19044
# tests/redis.rs and tests/redis/ use these connection texts.
export SQLN_TEST_REDIS='redis://:spike@127.0.0.1:63799/0'
export SQLN_TEST_REDIS_OPEN='redis://127.0.0.1:63801/0'
export SQLN_TEST_VALKEY='valkey://:spike@127.0.0.1:63800/0'
export SQLN_REDIS_TLS_PORT=63802
# tests/kafka.rs and tests/kafka/ use these connection texts and the registry URL.
export SQLN_TEST_KAFKA='kafka://127.0.0.1:19092'
export SQLN_TEST_KAFKA_SASL='kafka://spike@127.0.0.1:19094?sasl=plain'
export SQLN_TEST_SCHEMA_REGISTRY='http://127.0.0.1:18081'
