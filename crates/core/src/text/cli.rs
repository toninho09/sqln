//! The text of the command line: the options, the help, and its topics.

/// Each option of the command line outside the connection options, which are
/// `OptionName`. The help lists each one, and the parser of the binary refuses an
/// option that is in neither list.
pub const OPTIONS: &[&str] = &[
    "-h",
    "--help",
    "-V",
    "--version",
    "--project",
    "--script",
    "--execute",
    "--output",
    "-c",
    "--connection",
    "--scope",
    "--schema",
    "--ddl",
    "--single-transaction",
    "--continue-on-error",
    "--yes",
    "--password-file",
    "--storage-key",
    "--storage-key-file",
    "--storage-region",
    "--storage-endpoint",
    "--log",
    "--dialect",
    "--interval",
    "--when",
    "--exec",
    "--exit-on-match",
    "--demo",
];

/// The words that name a command when they come first on the command line. The parser
/// of the binary, the completions, and a test of `tests/cli.rs` read this one list.
pub const COMMANDS: [&str; 7] = [
    "mcp",
    "connections",
    "completions",
    "describe",
    "watch",
    "help",
    "version",
];

/// The topics of `sqln help <topic>`. The last six are the guides of the query
/// languages of SQLN: Kafka, MongoDB, Elasticsearch, Cassandra, Prometheus, and Loki.
pub const HELP_TOPICS: [&str; 12] = [
    "describe",
    "execute",
    "watch",
    "connections",
    "completions",
    "mcp",
    "kafka",
    "mongodb",
    "elasticsearch",
    "cassandra",
    "prometheus",
    "loki",
];

pub const HELP: &str = "\
sqln: terminal database client

Usage: sqln [options] [target]
       sqln --demo
       sqln <target> --execute <SQL> [--output csv|json|markdown|parquet]
       sqln describe <target> [<object>] [options]
       sqln watch <target> --execute <SQL> [--interval <s>] [--when <condition>]
                  [--exec <command>] [--exit-on-match]
       sqln connections list [--project <folder>] [--output json]
       sqln connections test <name> [options]
       sqln completions bash|zsh|fish
       sqln mcp
       sqln help [topic]
       sqln version

Commands:
  describe              List the schemas and objects of a database, or show the
                         structure of one object.
  watch                 Run one read every few seconds and react when its result
                         meets a condition.
  connections list      Print the name, the scope, and the kind of each saved
                         connection. --output json adds readOnly and production.
  connections test      Open one session of a saved connection, then close it.
  completions <shell>   Print the completion script of bash, zsh, or fish.
  mcp                   Serve MCP over stdio for open SQLN instances. Select an
                         instance and approve access in its terminal interface.
  help [topic]          Show this text, or a topic: describe, execute, watch,
                         connections, completions, mcp, kafka, mongodb,
                         elasticsearch, cassandra, prometheus, or loki.
  version               Show the version.

Target:
  A SQLite file, a DuckDB target such as duckdb:file.duckdb or duckdb: (in
  memory), a CSV, TSV, JSON, or Parquet file, or a URI such as
  postgres://user@host/name. A data file opens as a view with the name of the
  file, in a DuckDB database in memory. Without a password in the URI, SQLN
  asks for it. A password in a URI stays in the shell history. The connection
  of a target lasts for this session, and SQLN saves nothing of it.

Options:
  --project <folder>     Use the project in this folder. Without it, SQLN uses
                         the nearest .sqln folder above the working folder.
  --script <file>        Open a .sql file as a console at the start. It needs a
                         target or a saved connection.
  --demo                 Open a SQLite shop database with a guide console. The
                         file demo.db stays in the global folder; the connection
                         lasts for this session.
  --execute <SQL>       Run SQL without the terminal interface. Several
                         instructions run in order. Use - to read the script
                         from standard input, up to 10 MiB.
  --output csv|json|markdown|parquet     Set the result format of --execute and describe. Every
                         result set is written in order. Without it, --execute
                         keeps standard output empty, and describe writes TSV.
  -c, --connection <name> Open the interface on a saved connection, or use it
                         with --execute or describe.
  --scope global|project Select the scope of a saved connection name.
  --schema <name>       Read only this schema with describe.
  --ddl                 Write the DDL of one object with describe.
  --single-transaction  Run the whole script in one transaction that rolls
                         back on any failure. Redis, Kafka, MongoDB,
                         Elasticsearch, Cassandra, Prometheus, and Loki have
                         no support.
  --continue-on-error   Keep running after a failed instruction and report
                         every failure. The exit code still marks a failure.
  --yes                 Authorize protected execution, database creation,
                         DuckDB extension downloads and file copies, and a
                         connection without TLS to a remote server without
                         TLS. Execute takes it for all of them; describe and
                         watch take it for the last two. Without it, SQLN
                         asks on the terminal. Trust stays separate.
  --password-file <file> Read the password of a command without the interface.
                         Otherwise use SQLN_PASSWORD, then a saved credential,
                         then a terminal question.
  --storage-key <id>    Give the access key of an s3, gs, or azure data file.
  --storage-key-file <file>
                         Read the secret key of the bucket. Next come
                         SQLN_PASSWORD, a saved credential, and a terminal question.
  --storage-region <name>
                         Set the region of an s3 or gs data file.
  --storage-endpoint <url>
                         Set the endpoint of an s3, gs, or azure data file.
  --interval <seconds>   Wait this long between the runs of watch. 10 by default,
                         1 at least.
  --when <condition>     The condition of watch: rows>0 (default), rows=0,
                         changed, or <column> <op> <number> on the first row.
  --exec <command>       Run this command through the shell when the condition
                         of watch goes from false to true.
  --exit-on-match        End watch with exit code 0 at the first match.
  --log <file>           Write a log of events, without SQL or values.
  -h, --help             Show this text. After a command, show its topic.
  -V, --version          Show the version.

Connection options (they need a target and last for this session):
  --read-only            Refuse changes to data. Not for Kafka. It also works
                         with --connection, and it saves nothing.
  --production           Mark the connection and ask before a change.
  --pool <n>             Use at most n sessions.
  --connect-timeout <s>  Stop a connect attempt after s seconds. Network only.
  --sql-timeout <s>      Stop a statement after s seconds. 0 removes the limit.
  --idle-timeout <s>     Close an idle session after s seconds. 0 keeps it open.
  --foreign-keys on|off  Set the foreign key check of SQLite.
  --busy-timeout <s>     Wait s seconds for a locked SQLite file.
  --registry-user <user> Use this Schema Registry user. Kafka only. SQLN asks
                         for the password on the terminal.
  --max-scan <n>         Examine at most n messages in a Kafka read without its
                         own SCAN. Not with --execute or describe.
  --batch-messages <n>   Examine at most n messages of a Kafka read in one task.
                         Not with describe.
  --batch-bytes <n>      At most n bytes of a Kafka read in one task. 1 MiB by
                         default. Not with describe.
  A URI also takes read_only, production, pool, connect_timeout, sql_timeout,
  idle_timeout, registry_user, max_scan, batch_messages, and batch_bytes, such
  as ?pool=2&sql_timeout=0.
  Set each option in the URI or in its flag, not in both.

Development options:
  --dialect <name>       Use postgres, mysql, sqlite, duckdb, redis, kafka,
                         databricks, clickhouse, trino, mongodb,
                         elasticsearch, cassandra, prometheus, or loki for a
                         console without a connection.

Examples:
  sqln app.db --execute \"SELECT * FROM users\" --output json
  sqln describe app.db users --output json
  sqln describe -c shop --schema public
  sqln -c shop --read-only --execute \"SELECT count(*) FROM orders\" --output csv

Scripts and agents:
  Exit codes: 0 success, 1 failure or refusal, 2 invalid arguments.
  Without a terminal, SQLN refuses each question. A saved network connection
  asks for trust one time, and --yes does not give it. Run
  sqln connections test <name> in a terminal before a script or CI uses it.
  Kafka, MongoDB, Elasticsearch, Cassandra, Prometheus, and Loki have their
  own query language. Read it with sqln help kafka, sqln help mongodb, sqln
  help elasticsearch, sqln help cassandra, sqln help prometheus, or sqln help
  loki.

Environment:
  SQLN_PASSWORD         The password of a command without the interface, after
                         --password-file.
  XDG_CONFIG_HOME       The base of the global folder. The default is ~/.config.
  NO_COLOR              The interface uses no colors.

The settings and the connections are in config.json, in the global folder
(~/.config/sqln, or $XDG_CONFIG_HOME/sqln) and in the .sqln folder of the project.
";

pub const CLI_TOPIC_DESCRIBE: &str = "\
sqln describe: read the schema without the terminal interface

Usage: sqln describe <target> [<object>] [options]
       sqln describe -c <name> [<object>] [options]

Without an object, describe writes one row for each relation and object, with the
columns schema, name, kind, and detail. A saved connection with visible schemas
gives those schemas and the current schema.

With an object, describe writes the sections of the object, one result set for each
section, in this order: columns, indexes, foreign keys, and statistics. A source
without a section leaves it out. The error stream names each section. A Kafka topic
gives its fields. Redis and MongoDB have no structure.

  --schema <name>        Read only this schema, or find the object in it.
  --ddl                  Write the DDL of the object. PostgreSQL, MySQL, SQLite,
                         and libSQL give it.
  --output csv|json|markdown|parquet      Set the format. The default is TSV with a header.
  --scope global|project Select the scope of a saved connection name.
  --project <folder>     Use the project in this folder.
  --password-file <file> Read the password. Next come SQLN_PASSWORD, a saved
                         credential, and a terminal question.
  --storage-key <id>    Give the access key of an s3, gs, or azure data file.
  --storage-key-file <file>
                         Read the secret key of the bucket, with the same rules.
  --storage-region <name>
                         Set the region of an s3 or gs data file.
  --storage-endpoint <url>
                         Set the endpoint of an s3, gs, or azure data file.
  --log <file>           Write a log of events, without SQL or values.

describe opens a read-only session and creates no file. It uses the password and
trust rules of --execute. Of the connection options, it takes --read-only,
--connect-timeout, --sql-timeout, and --registry-user. The others change nothing in a
read, and describe refuses them.

Examples:
  sqln describe app.db
  sqln describe -c shop users --schema public --output json
  sqln describe -c shop users --ddl

Exit codes: 0 success, 1 failure or refusal, 2 invalid arguments.
";

pub const CLI_TOPIC_EXECUTE: &str = "\
sqln --execute: run SQL without the terminal interface

Usage: sqln <target> --execute <SQL> [options]
       sqln -c <name> --execute <SQL> [options]
       sqln -c <name> --execute - [options] < script.sql

Standard output holds only the results, in the format of --output. Without
--output it stays empty, and the error stream gets the row counts. Several
instructions run in order on one session.

  --output csv|json|markdown|parquet      Set the result format. JSON writes one array for each set.
  --read-only            Refuse changes to data. Not for Kafka.
  --single-transaction   Run all instructions in one transaction.
  --continue-on-error    Keep running after a failed instruction.
  --yes                  Authorize a protected execution and a missing database.
  --password-file <file> Read the password. Next come SQLN_PASSWORD, a saved
                         credential, and a terminal question.
  --storage-key <id>    Give the access key of an s3, gs, or azure data file.
  --storage-key-file <file>
                         Read the secret key of the bucket, with the same rules.
  --storage-region <name>
                         Set the region of an s3 or gs data file.
  --storage-endpoint <url>
                         Set the endpoint of an s3, gs, or azure data file.

Examples:
  sqln app.db --execute \"SELECT * FROM users\" --output json
  sqln -c shop --read-only --execute \"SELECT count(*) FROM orders\" --output csv
  sqln app.db --execute - --single-transaction < migration.sql

Exit codes: 0 success, 1 failure or refusal, 2 invalid arguments.
";

pub const CLI_TOPIC_WATCH: &str = "\
sqln watch: run one read again and again, and react to its result

Usage: sqln watch <target> --execute <SQL> [--interval <seconds>] [--when <condition>]
                  [--exec <command>] [--exit-on-match] [options]
       sqln watch -c <name> --execute <SQL> [--interval <seconds>] [--when <condition>]
                  [--exec <command>] [--exit-on-match] [options]

The session is read-only, and the text holds one statement that reads. SQLN keeps
one session open and runs the statement every interval. Each run writes one line to
standard output: the time in UTC, the number of rows, and match or no match. The
rows are never stored.

  --interval <seconds>   Wait this long between runs. 10 by default, 1 at least.
  --when <condition>     rows>0 (default), rows=0, changed, or
                         <column> <op> <number>, with op one of >, >=, <, <=, =,
                         or !=. The comparison reads the first row. changed
                         compares with the previous run, so the first run does
                         not match.
  --exec <command>       Run the command through the shell when the condition
                         goes from false to true, not at each run. The values
                         go in SQLN_WATCH_CONNECTION, SQLN_WATCH_ROWS, and
                         SQLN_WATCH_VALUE (the first value of the first row),
                         never inside the text of the command.
  --exit-on-match        End with exit code 0 at the first match.
  --read-only, --password-file, --storage-key, --storage-key-file,
  --storage-region, --storage-endpoint, --connect-timeout, --sql-timeout,
  --registry-user, --log, --project, --scope    As in --execute.

A run that fails prints its reason on the error stream. Three failures in a row end
the command with exit code 1. SIGINT and SIGTERM end it with exit code 0. The audit
log of a production connection records each run with the source watch.

Examples:
  sqln watch -c shop --execute \"SELECT count(*) AS n FROM jobs WHERE state = 'failed'\" --when \"n > 0\" --exec 'notify-send \"failed jobs: $SQLN_WATCH_VALUE\"'
  sqln watch app.db --execute \"SELECT max(id) FROM events\" --when changed --interval 2
  sqln watch -c shop --execute \"SELECT 1 FROM orders WHERE status = 'paid'\" --exit-on-match

Exit codes: 0 stop by signal or --exit-on-match, 1 failure, 2 invalid arguments.
";

pub const CLI_TOPIC_CONNECTIONS: &str = "\
sqln connections: the saved connections

Usage: sqln connections list [--project <folder>] [--output json]
       sqln connections test <name> [--scope global|project] [--project <folder>]
                             [--password-file <file>] [--log <file>]

list writes one line for each connection: name, scope, and kind, with a tab between
them. --output json writes one array with name, scope, kind, readOnly, and
production. The list holds no address and no password.

test opens one session of the connection, then closes it. It runs no SQL. In a
terminal, it asks for the trust of a new destination, project, or command.

Examples:
  sqln connections list --output json
  sqln connections test shop --scope project

Exit codes: 0 success, 1 failure or refusal, 2 invalid arguments.
";

pub const CLI_TOPIC_COMPLETIONS: &str = "\
sqln completions: the completion script of a shell

Usage: sqln completions bash|zsh|fish

bash: add  eval \"$(sqln completions bash)\"  to ~/.bashrc
zsh:  add  source <(sqln completions zsh)  to ~/.zshrc, after compinit
fish: sqln completions fish > ~/.config/fish/completions/sqln.fish
";

pub const CLI_TOPIC_MCP: &str = "\
sqln mcp: the MCP server of open SQLN instances

Usage: sqln mcp

Keep the SQLN interface open, and configure the client to start sqln mcp with the
stdio transport. The assistant calls request_access, and you approve it in SQLN.
Without an open interface, a script or an agent uses sqln describe and --execute.

Claude Code: claude mcp add --transport stdio --scope user sqln -- sqln mcp
";

/// The last line of a refusal of the command line.
pub const USAGE_HINT: &str = "Run sqln --help for the usage.";

/// The next line of a start that fails without a terminal.
pub const NEEDS_TERMINAL: &str =
    "The interface needs a terminal. Without one, use --execute or sqln describe. See sqln help.";

pub const DESCRIBE_NO_STRUCTURE: &str =
    "Redis and MongoDB have no structure of an object. Read its data with --execute.";
pub const DESCRIBE_NO_DDL: &str = "SQLN has no DDL for this object. Run describe without --ddl.";

pub fn describe_no_schema(schema: &str) -> String {
    format!("Schema {schema} is not in the database. Run sqln describe without --schema.")
}

pub fn describe_no_object(name: &str) -> String {
    format!(
        "{name} is not in the database. Run sqln describe without an object to list the names. \
         Only --ddl reads an object that is not a table or a view."
    )
}

/// The refusal of `--ddl` for a name that is neither a relation nor an object.
pub fn describe_no_ddl_object(name: &str) -> String {
    format!("{name} is not in the database. Run sqln describe without an object to list the names.")
}

/// The refusal of the sections of a Kafka name that is not a topic.
pub fn describe_no_topic(name: &str) -> String {
    format!("{name} is not a topic. Run sqln describe without an object to list the topics.")
}

/// The note of a schema whose catalog read stopped at a limit.
pub fn describe_partial(schema: &str) -> String {
    format!("The list of schema {schema} holds only a part of its relations.")
}

pub fn help_unknown_topic(topic: &str) -> String {
    format!(
        "Unknown help topic: {topic}. Use one of: {}.",
        HELP_TOPICS.join(", ")
    )
}

/// The refusal of `--single-transaction` for a language that is not SQL.
pub const SINGLE_TRANSACTION_UNSUPPORTED: &str = "--single-transaction does not support Redis, Kafka, MongoDB, Elasticsearch, Cassandra, Prometheus, or Loki.";
