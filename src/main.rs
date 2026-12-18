use std::io::{IsTerminal, Write, stderr, stdin, stdout};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use sqln::app::{Options, run};
use sqln::batch;
use sqln::cli::Shell;
use sqln::connection::{ConnectionKey, Definition, Source};
use sqln::connector::duckdb::{DuckdbTarget, file_source as duckdb_source};
use sqln::connector::sqlite::SqliteTarget;
use sqln::connector::target::{ConnectionOptions, OpenTarget, OptionName, open_target};
use sqln::export::ExportFormat;
use sqln::grid::printable;
use sqln::sql::Dialect;
use sqln::store::Scope;
use sqln::store::{self, Root, Store};
use sqln::terminal::read_password;
use sqln::ui::text;

enum Command {
    Mcp,
    /// `sqln connections list`. `project` is the folder of `--project`.
    Connections {
        project: Option<PathBuf>,
        json: bool,
    },
    /// `sqln completions <shell>`.
    Completions(Shell),
    /// The interface, `--execute`, `describe`, or `connections test`. Boxed, because
    /// the options make it much larger than the other commands.
    Run(Box<Cli>),
    /// The text of the help or of one of its topics.
    Help(&'static str),
    Version,
}

/// The command that reads the options.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Mode {
    /// The interface, or `--execute`.
    #[default]
    Open,
    Describe,
    /// `sqln connections test`.
    Test,
    /// `sqln watch`.
    Watch,
}

impl Mode {
    fn help(self) -> &'static str {
        match self {
            Self::Open => text::HELP,
            Self::Describe => text::CLI_TOPIC_DESCRIBE,
            Self::Test => text::CLI_TOPIC_CONNECTIONS,
            Self::Watch => text::CLI_TOPIC_WATCH,
        }
    }
}

#[derive(Default)]
struct Cli {
    mode: Mode,
    project: Option<PathBuf>,
    dialect: Option<Dialect>,
    log: Option<PathBuf>,
    /// A `.sql` file that opens as a console at the start.
    script: Option<PathBuf>,
    /// The file or the URI to open.
    target: Option<String>,
    execute: Option<String>,
    output: Option<ExportFormat>,
    connection: Option<String>,
    scope: Option<Scope>,
    single_transaction: bool,
    continue_on_error: bool,
    yes: bool,
    password_file: Option<PathBuf>,
    /// The keys of the bucket of a data file on the network.
    storage_key: Option<String>,
    storage_key_file: Option<PathBuf>,
    storage_region: Option<String>,
    storage_endpoint: Option<String>,
    /// The connection options of the flags. They need a target. A saved connection
    /// takes only `--read-only`.
    connection_options: ConnectionOptions,
    /// The object of `describe`.
    object: Option<String>,
    schema: Option<String>,
    ddl: bool,
    /// The options of `watch`.
    interval: Option<u64>,
    when: Option<batch::Condition>,
    exec: Option<String>,
    exit_on_match: bool,
    /// Opens the demo database with its guide console.
    demo: bool,
}

fn parse(args: impl Iterator<Item = String>) -> Result<Command, String> {
    let mut args = args.peekable();
    let command = args.next_if(|word| text::COMMANDS.contains(&word.as_str()));
    match command.as_deref() {
        Some("mcp") => alone(
            args,
            Command::Mcp,
            text::CLI_TOPIC_MCP,
            "sqln mcp takes no arguments. Select the instance with list_instances.",
        ),
        Some("version") => alone(args, Command::Version, text::HELP, "Use sqln version."),
        Some("connections") => connections(args),
        Some("completions") => completions(args),
        Some("watch") => options(args, Mode::Watch),
        Some("help") => help(args),
        Some(_) => options(args, Mode::Describe),
        None => options(args, Mode::Open),
    }
}

/// Reads a command that takes no argument, or only a request for its help.
fn alone(
    mut args: impl Iterator<Item = String>,
    command: Command,
    help: &'static str,
    refusal: &str,
) -> Result<Command, String> {
    match (args.next().as_deref(), args.next()) {
        (None, _) => Ok(command),
        (Some("--help" | "-h"), None) => Ok(Command::Help(help)),
        _ => Err(refusal.to_owned()),
    }
}

/// Reads `sqln help`, with its optional topic.
fn help(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let topic = args.next();
    if args.next().is_some() {
        return Err("Use sqln help [topic].".into());
    }
    match topic.as_deref() {
        None | Some("--help" | "-h") => Ok(Command::Help(text::HELP)),
        Some(topic) => sqln::cli::help(topic)
            .map(Command::Help)
            .ok_or_else(|| text::help_unknown_topic(topic)),
    }
}

/// Reads the options of the interface, of `--execute`, of `describe`, and of
/// `connections test`.
fn options(mut args: impl Iterator<Item = String>, mode: Mode) -> Result<Command, String> {
    let mut cli = Cli {
        mode,
        ..Cli::default()
    };
    // The arguments that are not options: a target, an object, or a name.
    let mut words = Vec::new();
    while let Some(arg) = args.next() {
        // `OPTIONS` and `OptionName` are the whole list: an option that is in neither
        // has no arm below, so the help and the parser stay equal.
        if arg.starts_with('-')
            && !text::OPTIONS.contains(&arg.as_str())
            && OptionName::from_flag(&arg).is_none()
        {
            return Err(format!("Unknown option: {arg}"));
        }
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help(mode.help())),
            "-V" | "--version" => return Ok(Command::Version),
            "--project" => {
                let folder = args.next().ok_or("--project needs a folder.")?;
                cli.project = Some(PathBuf::from(folder));
            }
            "--log" => {
                let file = args.next().ok_or("--log needs a file.")?;
                cli.log = Some(PathBuf::from(file));
            }
            "--script" => {
                let file = args.next().ok_or("--script needs a .sql file.")?;
                cli.script = Some(PathBuf::from(file));
            }
            "--execute" => {
                if cli
                    .execute
                    .replace(args.next().ok_or("--execute needs SQL.")?)
                    .is_some()
                {
                    return Err("Use --execute only once.".into());
                }
            }
            "--output" => {
                let format = match args.next().as_deref() {
                    Some("csv") => ExportFormat::Csv,
                    Some("json") => ExportFormat::Json,
                    Some("markdown") => ExportFormat::Markdown,
                    Some("parquet") => ExportFormat::Parquet,
                    _ => return Err("--output needs csv, json, markdown, or parquet.".into()),
                };
                if cli.output.replace(format).is_some() {
                    return Err("Use --output only once.".into());
                }
            }
            "-c" | "--connection" => {
                if cli
                    .connection
                    .replace(args.next().ok_or("--connection needs a name.")?)
                    .is_some()
                {
                    return Err("Use --connection only once.".into());
                }
            }
            "--scope" => {
                let scope = match args.next().as_deref() {
                    Some("global") => Scope::Global,
                    Some("project") => Scope::Project,
                    _ => return Err("--scope needs global or project.".into()),
                };
                if cli.scope.replace(scope).is_some() {
                    return Err("Use --scope only once.".into());
                }
            }
            "--schema" => {
                if cli
                    .schema
                    .replace(args.next().ok_or("--schema needs a name.")?)
                    .is_some()
                {
                    return Err("Use --schema only once.".into());
                }
            }
            "--ddl" => cli.ddl = true,
            "--interval" => {
                let seconds = args
                    .next()
                    .and_then(|text| text.parse::<u64>().ok())
                    .filter(|seconds| *seconds >= 1)
                    .ok_or("--interval needs a whole number of seconds, 1 or more.")?;
                if cli.interval.replace(seconds).is_some() {
                    return Err("Use --interval only once.".into());
                }
            }
            "--when" => {
                let text = args.next().ok_or(batch::WHEN_USAGE)?;
                if cli.when.replace(batch::Condition::parse(&text)?).is_some() {
                    return Err("Use --when only once.".into());
                }
            }
            "--exec" => {
                let command = args.next().ok_or("--exec needs a command.")?;
                if cli.exec.replace(command).is_some() {
                    return Err("Use --exec only once.".into());
                }
            }
            "--exit-on-match" => cli.exit_on_match = true,
            "--demo" => cli.demo = true,
            "--yes" => cli.yes = true,
            "--single-transaction" => cli.single_transaction = true,
            "--continue-on-error" => cli.continue_on_error = true,
            "--password-file" => {
                let path = PathBuf::from(args.next().ok_or("--password-file needs a file.")?);
                if cli.password_file.replace(path).is_some() {
                    return Err("Use --password-file only once.".into());
                }
            }
            "--storage-key" => {
                let key = args.next().ok_or("--storage-key needs an access key.")?;
                if cli.storage_key.replace(key).is_some() {
                    return Err("Use --storage-key only once.".into());
                }
            }
            "--storage-key-file" => {
                let path = PathBuf::from(args.next().ok_or("--storage-key-file needs a file.")?);
                if cli.storage_key_file.replace(path).is_some() {
                    return Err("Use --storage-key-file only once.".into());
                }
            }
            "--storage-region" => {
                let region = args.next().ok_or("--storage-region needs a name.")?;
                if cli.storage_region.replace(region).is_some() {
                    return Err("Use --storage-region only once.".into());
                }
            }
            "--storage-endpoint" => {
                let url = args.next().ok_or("--storage-endpoint needs a URL.")?;
                if cli.storage_endpoint.replace(url).is_some() {
                    return Err("Use --storage-endpoint only once.".into());
                }
            }
            "--dialect" => {
                let name = args.next().unwrap_or_default();
                cli.dialect =
                    Some(Dialect::parse(&name).ok_or_else(|| format!("Unknown dialect: {name}"))?);
            }
            flag if let Some(name) = OptionName::from_flag(flag) => {
                let value = if name.is_switch() {
                    "true".to_owned()
                } else {
                    args.next()
                        .ok_or_else(|| format!("{flag} needs a value."))?
                };
                cli.connection_options.set(name, &value, flag)?;
            }
            other => words.push(other.to_owned()),
        }
    }
    check(&mut cli, words)?;
    Ok(Command::Run(Box::new(cli)))
}

/// Refuses the connection options that a read does not use. A read changes nothing,
/// so an option of a write or of a pool has no effect. `--max-scan` keeps its own
/// refusal in `batch::resolve`.
fn read_options(cli: &Cli, command: &str) -> Result<(), String> {
    const READ_OPTIONS: &[OptionName] = &[
        OptionName::ReadOnly,
        OptionName::ConnectTimeout,
        OptionName::SqlTimeout,
        OptionName::RegistryUser,
    ];
    let refused = OptionName::ALL.into_iter().find(|name| {
        cli.connection_options.has(*name)
            && *name != OptionName::MaxScan
            && !READ_OPTIONS.contains(name)
    });
    if let Some(name) = refused {
        let accepted: Vec<&str> = READ_OPTIONS.iter().map(|name| name.flag()).collect();
        return Err(format!(
            "sqln {command} takes {} of the connection options. {} changes nothing in a read.",
            accepted.join(", "),
            name.flag()
        ));
    }
    Ok(())
}

/// Gives the words their places, and refuses the options that do not work together.
fn check(cli: &mut Cli, mut words: Vec<String>) -> Result<(), String> {
    let writes = cli.script.is_some()
        || cli.dialect.is_some()
        || cli.execute.is_some()
        || cli.single_transaction
        || cli.continue_on_error;
    match cli.mode {
        Mode::Open => {
            if words.len() > 1 {
                return Err(text::ONE_TARGET.to_owned());
            }
            cli.target = words.pop();
        }
        Mode::Describe => {
            if writes {
                return Err("sqln describe takes no --execute, --script, --dialect, --single-transaction, or --continue-on-error.".into());
            }
            read_options(cli, "describe")?;
            let mut words = words.into_iter();
            if cli.connection.is_none() {
                cli.target = Some(
                    words
                        .next()
                        .ok_or("sqln describe needs a target or --connection <name>.")?,
                );
            }
            cli.object = words.next();
            if words.next().is_some() {
                return Err("sqln describe takes one object.".into());
            }
        }
        Mode::Watch => {
            if cli.script.is_some()
                || cli.dialect.is_some()
                || cli.output.is_some()
                || cli.single_transaction
                || cli.continue_on_error
            {
                return Err("sqln watch takes no --script, --dialect, --output, --single-transaction, or --continue-on-error.".into());
            }
            if cli.execute.is_none() {
                return Err("sqln watch needs --execute <SQL>.".into());
            }
            read_options(cli, "watch")?;
            let mut words = words.into_iter();
            if cli.connection.is_none() {
                cli.target = Some(
                    words
                        .next()
                        .ok_or("sqln watch needs a target or --connection <name>.")?,
                );
            }
            if words.next().is_some() {
                return Err("sqln watch takes one target.".into());
            }
        }
        Mode::Test => {
            let others = writes
                || cli.yes
                || cli.connection.is_some()
                || cli.output.is_some()
                || cli.schema.is_some()
                || cli.ddl
                || !cli.connection_options.is_empty();
            match <[String; 1]>::try_from(words) {
                Ok([name]) if !others => cli.connection = Some(name),
                _ => return Err("Use sqln connections test <name>, with --scope, --project, --password-file, or --log.".into()),
            }
        }
    }
    let saved_read_only = cli.connection.is_some() && cli.connection_options.is_only_read_only();
    if !cli.connection_options.is_empty() && cli.target.is_none() && !saved_read_only {
        return Err(text::OPTIONS_NEED_TARGET.into());
    }
    if cli.scope.is_some() && cli.connection.is_none() {
        return Err("--scope needs --connection.".into());
    }
    let watching =
        cli.interval.is_some() || cli.when.is_some() || cli.exec.is_some() || cli.exit_on_match;
    if cli.mode != Mode::Watch && watching {
        return Err("--interval, --when, --exec, and --exit-on-match need sqln watch.".into());
    }
    let demo_alone = cli.mode == Mode::Open
        && cli.target.is_none()
        && cli.connection.is_none()
        && cli.execute.is_none()
        && cli.script.is_none();
    if cli.demo && !demo_alone {
        return Err(text::DEMO_ALONE.into());
    }
    if cli.mode != Mode::Describe && (cli.schema.is_some() || cli.ddl) {
        return Err("--schema and --ddl need sqln describe.".into());
    }
    match cli.mode {
        Mode::Test | Mode::Watch => {}
        Mode::Describe => {
            if cli.ddl && cli.object.is_none() {
                return Err("--ddl needs an object.".into());
            }
            if cli.ddl && cli.output.is_some() {
                return Err("--ddl writes SQL text. Remove --output.".into());
            }
        }
        Mode::Open if cli.execute.is_some() => {
            if cli.script.is_some() || cli.dialect.is_some() {
                return Err("--execute cannot be combined with --script or --dialect.".into());
            }
            if cli.target.is_some() == cli.connection.is_some() {
                return Err("--execute needs exactly one target or --connection <name>.".into());
            }
        }
        Mode::Open => {
            if cli.target.is_some() && cli.connection.is_some() {
                return Err("Give a target or --connection, not both.".into());
            }
            if cli.output.is_some()
                || cli.yes
                || cli.password_file.is_some()
                || cli.storage_key.is_some()
                || cli.storage_key_file.is_some()
                || cli.storage_region.is_some()
                || cli.storage_endpoint.is_some()
                || cli.single_transaction
                || cli.continue_on_error
            {
                return Err(
                    "--output, --yes, --password-file, --storage-key, --storage-key-file, --storage-region, --storage-endpoint, --single-transaction, and --continue-on-error need --execute."
                        .into(),
                );
            }
        }
    }
    Ok(())
}

/// Reads `sqln connections list` and `sqln connections test`.
fn connections(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    match args.next().as_deref() {
        Some("--help" | "-h") => Ok(Command::Help(text::CLI_TOPIC_CONNECTIONS)),
        Some("list") => list(args),
        Some("test") => options(args, Mode::Test),
        _ => Err("Use sqln connections list or sqln connections test <name>.".into()),
    }
}

/// Reads the options of `sqln connections list`.
fn list(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let usage = "Use sqln connections list [--project <folder>] [--output json].";
    let (mut project, mut json) = (None, false);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help(text::CLI_TOPIC_CONNECTIONS)),
            "--project" if project.is_none() => {
                let folder = args.next().ok_or("--project needs a folder.")?;
                project = Some(PathBuf::from(folder));
            }
            "--output" if !json && args.next().as_deref() == Some("json") => json = true,
            _ => return Err(usage.into()),
        }
    }
    Ok(Command::Connections { project, json })
}

/// Reads the shell of `sqln completions`.
fn completions(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let word = args.next().unwrap_or_default();
    let found = if matches!(word.as_str(), "--help" | "-h") {
        Some(Command::Help(text::CLI_TOPIC_COMPLETIONS))
    } else {
        Shell::parse(&word).map(Command::Completions)
    };
    match found {
        Some(command) if args.next().is_none() => Ok(command),
        _ => Err("Use sqln completions bash|zsh|fish.".into()),
    }
}

/// Adds the target of the command line. Its connection lasts for this session. The
/// options get their check before any password question.
fn open(options: &mut Options, target: &str, flags: ConnectionOptions) -> Result<(), String> {
    match open_target(target)? {
        OpenTarget::File(path) => {
            // The application adds the file later, so the check runs on a copy here.
            Definition::sqlite(SqliteTarget::new(&path)).apply(&flags)?;
            options.database = Some(path);
            options.target_options = flags;
        }
        OpenTarget::Duckdb(text) => {
            let target = DuckdbTarget {
                source: duckdb_source(&text)?,
                allow_create: true,
                read_only: false,
                storage: None,
            };
            if flags.read_only == Some(true) && !target.is_memory() && !target.source_exists() {
                return Err(text::READ_ONLY_NO_FILE.to_owned());
            }
            let mut definition = Definition::duckdb(target);
            definition.apply(&flags)?;
            options.connections.push(definition);
        }
        OpenTarget::Network {
            target,
            options: uri,
        } => {
            let connection_options = flags.merge(uri)?;
            let mut definition = Definition::new(target.label(), Source::Network(*target));
            definition.apply(&connection_options)?;
            let Source::Network(target) = &mut definition.source else {
                unreachable!("The definition holds a network target.");
            };
            let terminal = stdin().is_terminal();
            if target.password.is_none() && target.needs_password() && terminal {
                let prompt = target
                    .secret_prompt()
                    .unwrap_or_else(|| text::password_prompt(&target.user));
                target.password = read_password(&prompt).map_err(|error| error.to_string())?;
            }
            if let Some(registry) = target.kafka.registry.as_mut()
                && !registry.user.is_empty()
                && registry.password.is_none()
                && terminal
            {
                let prompt = text::registry_password_prompt(&printable(&registry.user));
                registry.password = read_password(&prompt).map_err(|error| error.to_string())?;
            }
            options.connections.push(definition);
        }
    }
    options.session_target = true;
    Ok(())
}

/// Finds the folders of the two scopes. Without a project, the options carry the
/// folder where the application can offer one.
fn store_of(project: Option<&Path>) -> Result<(Store, Option<PathBuf>), String> {
    let global = store::default_global_dir()
        .ok_or("SQLN cannot find the home folder. Set HOME or XDG_CONFIG_HOME.")?;
    let working = std::env::current_dir().map_err(|error| error.to_string())?;
    let located = store::locate_project(&working, project);
    Ok((
        Store {
            global: Root::global(global),
            project: located.root.as_deref().map(Root::project),
        },
        located.offer,
    ))
}

/// The reason that the terminal interface cannot start.
enum StartError {
    /// The command line is wrong: the exit code is 2.
    Usage(String),
    Failed(String),
}

impl From<String> for StartError {
    fn from(message: String) -> Self {
        Self::Failed(message)
    }
}

/// Finds the saved connection that `--connection` names.
fn named_connection(
    store: &Store,
    name: &str,
    scope: Option<Scope>,
) -> Result<(ConnectionKey, Definition), StartError> {
    let config = store::config::load(store)
        .config
        .map_err(|error| StartError::Failed(error.to_string()))?;
    let stored = store::config::find_connection(&config, name, scope)
        .map_err(|reason| StartError::Usage(reason.to_owned()))?;
    let key = ConnectionKey {
        scope: stored.scope,
        id: stored.id.clone(),
    };
    Ok((key, stored.definition.clone()))
}

fn options_of(cli: Cli) -> Result<Options, StartError> {
    let (store, offer) = store_of(cli.project.as_deref())?;
    let mut options = Options {
        agent_ipc: true,
        store: Some(store),
        offer_project: offer,
        start_home: true,
        ..Options::default()
    };
    if let Some(dialect) = cli.dialect {
        options.dialect = dialect;
    }
    if let Some(name) = &cli.connection
        && let Some(store) = &options.store
    {
        let (key, mut definition) = named_connection(store, name, cli.scope)?;
        // The only option of a saved connection is `--read-only`. The check runs on a
        // copy, because the saved definition stays as it is.
        definition
            .apply(&cli.connection_options)
            .map_err(StartError::Usage)?;
        options.start_read_only = !cli.connection_options.is_empty();
        options.start_connection = Some(key);
    }
    if let Some(script) = &cli.script {
        if !script.is_file() {
            return Err(format!("--script needs an existing file: {}", script.display()).into());
        }
        // Without a target, the file opens in a saved connection. There is no other
        // connection to pick at the start.
        let saved = options
            .store
            .as_ref()
            .map(store::config::load)
            .and_then(|loaded| loaded.config.ok())
            .is_some_and(|config| !config.connections.is_empty());
        if cli.target.is_none() && !saved {
            let reason = "--script needs a connection: give a target or save a connection.";
            return Err(reason.to_owned().into());
        }
        options.script = Some(script.clone());
    }
    if let Some(target) = &cli.target {
        open(&mut options, target, cli.connection_options.clone())?;
    }
    if cli.demo
        && let Some(store) = &options.store
    {
        let path = store.global.dir.join("demo.db");
        sqln::app::demo::create(&path).map_err(|error| text::demo_failed(&error))?;
        options.database = Some(path);
        options.session_target = true;
        options.demo = true;
    }
    Ok(options)
}

/// Writes the output of a subcommand. A reader that closes early, such as `head`, ends
/// the write without an error.
fn print_all(text: &str) {
    let _ = stdout().write_all(text.as_bytes());
}

/// Runs `--execute`, `describe`, or `connections test`.
fn without_interface(cli: Cli) -> ExitCode {
    let store = match store_of(cli.project.as_deref()) {
        Ok((store, _)) => store,
        Err(message) => {
            batch::report_error(&message);
            return ExitCode::FAILURE;
        }
    };
    if let Some(file) = &cli.log
        && let Err(error) = sqln::log::open(file)
    {
        batch::report_error(&error.to_string());
        return ExitCode::FAILURE;
    }
    let access = batch::Access {
        store,
        target: cli.target,
        connection: cli.connection,
        scope: cli.scope,
        password_file: cli.password_file,
        storage_key: cli.storage_key,
        storage_key_file: cli.storage_key_file,
        storage_region: cli.storage_region,
        storage_endpoint: cli.storage_endpoint,
        connection_options: cli.connection_options,
    };
    let result = match cli.mode {
        Mode::Test => batch::test_connection(access),
        Mode::Describe => batch::describe(
            access,
            batch::Describe {
                object: cli.object,
                schema: cli.schema,
                ddl: cli.ddl,
                output: cli.output,
                yes: cli.yes,
            },
        ),
        Mode::Watch => {
            let Some(execute) = cli.execute else {
                unreachable!("Watch needs --execute.");
            };
            let sql = match execute {
                dash if dash == "-" => batch::read_standard_input(),
                sql => Ok(sql),
            };
            sql.and_then(|sql| {
                batch::watch(batch::Watch {
                    access,
                    sql,
                    interval: Duration::from_secs(cli.interval.unwrap_or(10)),
                    when: cli.when.unwrap_or(batch::Condition::Rows),
                    exec: cli.exec,
                    exit_on_match: cli.exit_on_match,
                    yes: cli.yes,
                })
            })
        }
        Mode::Open => {
            // `check` sends `Open` without `--execute` to the interface.
            let Some(execute) = cli.execute else {
                unreachable!("Open without --execute opens the interface.");
            };
            // The dash reads the script before SQLN resolves a connection, so no
            // password question comes before an input failure.
            let sql = match execute {
                dash if dash == "-" => batch::read_standard_input(),
                sql => Ok(sql),
            };
            sql.and_then(|sql| {
                batch::run(batch::Options {
                    access,
                    sql,
                    output: cli.output,
                    single_transaction: cli.single_transaction,
                    continue_on_error: cli.continue_on_error,
                    yes: cli.yes,
                })
            })
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            batch::report_failure(&error.message, error.hint.as_deref());
            ExitCode::from(if error.usage { 2 } else { 1 })
        }
    }
}

fn main() -> ExitCode {
    sqln_connector::connector::install_languages();
    match parse(std::env::args().skip(1)) {
        Ok(Command::Mcp) => {
            if let Err(error) = sqln::mcp::run() {
                eprintln!("sqln: {error}");
                return ExitCode::FAILURE;
            }
        }
        Ok(Command::Help(help)) => print_all(help),
        Ok(Command::Completions(shell)) => print_all(&shell.script()),
        Ok(Command::Connections { project, json }) => {
            let output = store_of(project.as_deref()).and_then(|(store, _)| {
                let read = if json {
                    sqln::cli::connection_json(&store)
                } else {
                    sqln::cli::connection_lines(&store)
                };
                read.map_err(|error| error.to_string())
            });
            match output {
                Ok(output) => print_all(&output),
                Err(message) => {
                    eprintln!("sqln: {}", printable(&message));
                    return ExitCode::FAILURE;
                }
            }
        }
        Ok(Command::Version) => println!("sqln {}", env!("CARGO_PKG_VERSION")),
        Ok(Command::Run(cli)) if cli.mode != Mode::Open || cli.execute.is_some() => {
            return without_interface(*cli);
        }
        Ok(Command::Run(cli)) => {
            let log = cli.log.clone();
            let options = match options_of(*cli) {
                Ok(options) => options,
                Err(StartError::Usage(message)) => {
                    eprintln!("sqln: {}", printable(&message));
                    return ExitCode::from(2);
                }
                Err(StartError::Failed(message)) => {
                    eprintln!("sqln: {}", printable(&message));
                    return ExitCode::FAILURE;
                }
            };
            if let Some(file) = &log
                && let Err(error) = sqln::log::open(file)
            {
                eprintln!("sqln: {}: {error}", file.display());
                return ExitCode::FAILURE;
            }
            if let Err(error) = run(options) {
                // The write can fail when the terminal closed. A failed write must not
                // stop the exit with an error of the print.
                let _ = writeln!(stderr(), "sqln: {error}");
                if !(stdin().is_terminal() && stdout().is_terminal()) {
                    let _ = writeln!(stderr(), "sqln: {}", text::NEEDS_TERMINAL);
                }
                return ExitCode::FAILURE;
            }
        }
        Err(message) => {
            eprintln!("sqln: {}\nsqln: {}", printable(&message), text::USAGE_HINT);
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}
