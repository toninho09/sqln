use std::io::{IsTerminal, Write, stderr, stdin, stdout};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sqln::app::{Options, run};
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
use sqln::ui::text::{self, HELP};

enum Command {
    Mcp,
    /// `sqln connections list`. `project` is the folder of `--project`.
    Connections {
        project: Option<PathBuf>,
    },
    /// `sqln completions <shell>`.
    Completions(Shell),
    /// Boxed, because the options make it much larger than the other commands.
    Run(Box<Cli>),
    Help,
    Version,
}

#[derive(Default)]
struct Cli {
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
    /// The connection options of the flags. They need a target.
    connection_options: ConnectionOptions,
}

fn parse(args: impl Iterator<Item = String>) -> Result<Command, String> {
    let mut args = args.peekable();
    if args.peek().is_some_and(|arg| arg == "mcp") {
        args.next();
        let next = args.next();
        return if next.is_none() {
            Ok(Command::Mcp)
        } else if matches!(next.as_deref(), Some("--help" | "-h")) && args.next().is_none() {
            Ok(Command::Help)
        } else {
            Err("sqln mcp takes no arguments. Select the instance with list_instances.".into())
        };
    }
    if args.peek().is_some_and(|arg| arg == "connections") {
        args.next();
        return connections(args);
    }
    if args.peek().is_some_and(|arg| arg == "completions") {
        args.next();
        return subcommand(args, "sqln completions bash|zsh|fish", |word| {
            Shell::parse(word).map(Command::Completions)
        });
    }
    let mut cli = Cli::default();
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
            "-h" | "--help" => return Ok(Command::Help),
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
                    _ => return Err("--output needs csv or json.".into()),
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
            "--yes" => cli.yes = true,
            "--single-transaction" => cli.single_transaction = true,
            "--continue-on-error" => cli.continue_on_error = true,
            "--password-file" => {
                let path = PathBuf::from(args.next().ok_or("--password-file needs a file.")?);
                if cli.password_file.replace(path).is_some() {
                    return Err("Use --password-file only once.".into());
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
            _ if cli.target.is_some() => return Err(text::ONE_TARGET.to_owned()),
            other => cli.target = Some(other.to_owned()),
        }
    }
    if !cli.connection_options.is_empty() && cli.target.is_none() {
        return Err(text::OPTIONS_NEED_TARGET.into());
    }
    if cli.scope.is_some() && cli.connection.is_none() {
        return Err("--scope needs --connection.".into());
    }
    if cli.execute.is_some() {
        if cli.script.is_some() || cli.dialect.is_some() {
            return Err("--execute cannot be combined with --script or --dialect.".into());
        }
        if cli.target.is_some() == cli.connection.is_some() {
            return Err("--execute needs exactly one target or --connection <name>.".into());
        }
    } else if cli.target.is_some() && cli.connection.is_some() {
        return Err("Give a target or --connection, not both.".into());
    } else if cli.output.is_some()
        || cli.yes
        || cli.password_file.is_some()
        || cli.single_transaction
        || cli.continue_on_error
    {
        return Err(
            "--output, --yes, --password-file, --single-transaction, and --continue-on-error need --execute."
                .into(),
        );
    }
    Ok(Command::Run(Box::new(cli)))
}

const CONNECTIONS_USAGE: &str = "sqln connections list [--project <folder>]";

/// Reads `sqln connections list`, with its optional `--project <folder>`.
fn connections(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let usage = || Err(format!("Use {CONNECTIONS_USAGE}."));
    let word = args.next().unwrap_or_default();
    if matches!(word.as_str(), "--help" | "-h") {
        return Ok(Command::Help);
    }
    if word != "list" {
        return usage();
    }
    let project = match args.next().as_deref() {
        None => None,
        Some("--project") => Some(PathBuf::from(
            args.next().ok_or("--project needs a folder.")?,
        )),
        Some(_) => return usage(),
    };
    match args.next() {
        None => Ok(Command::Connections { project }),
        Some(_) => usage(),
    }
}

/// Reads the one word of a subcommand that takes no option.
fn subcommand(
    mut args: impl Iterator<Item = String>,
    usage: &str,
    command: impl Fn(&str) -> Option<Command>,
) -> Result<Command, String> {
    let word = args.next().unwrap_or_default();
    let found = if matches!(word.as_str(), "--help" | "-h") {
        Some(Command::Help)
    } else {
        command(&word)
    };
    match found {
        Some(command) if args.next().is_none() => Ok(command),
        _ => Err(format!("Use {usage}.")),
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
                source: duckdb_source(&text),
                allow_create: true,
                read_only: false,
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
            if target.password.is_none() && target.engine.needs_password() && terminal {
                let prompt = if target.engine.uses_token() {
                    text::token_prompt(target.engine.label())
                } else {
                    text::password_prompt(&target.user)
                };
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
) -> Result<ConnectionKey, StartError> {
    let config = store::config::load(store)
        .config
        .map_err(|error| StartError::Failed(error.to_string()))?;
    let stored = store::config::find_connection(&config, name, scope)
        .map_err(|reason| StartError::Usage(reason.to_owned()))?;
    Ok(ConnectionKey {
        scope: stored.scope,
        id: stored.id.clone(),
    })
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
        options.start_connection = Some(named_connection(store, name, cli.scope)?);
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
    Ok(options)
}

/// Writes the output of a subcommand. A reader that closes early, such as `head`, ends
/// the write without an error.
fn print_all(text: &str) {
    let _ = stdout().write_all(text.as_bytes());
}

fn main() -> ExitCode {
    match parse(std::env::args().skip(1)) {
        Ok(Command::Mcp) => {
            if let Err(error) = sqln::mcp::run() {
                eprintln!("sqln: {error}");
                return ExitCode::FAILURE;
            }
        }
        Ok(Command::Help) => print!("{HELP}"),
        Ok(Command::Completions(shell)) => print_all(&shell.script()),
        Ok(Command::Connections { project }) => {
            let lines = store_of(project.as_deref()).and_then(|(store, _)| {
                sqln::cli::connection_lines(&store).map_err(|error| error.to_string())
            });
            match lines {
                Ok(lines) => print_all(&lines),
                Err(message) => {
                    eprintln!("sqln: {}", printable(&message));
                    return ExitCode::FAILURE;
                }
            }
        }
        Ok(Command::Version) => println!("sqln {}", env!("CARGO_PKG_VERSION")),
        Ok(Command::Run(cli)) if cli.execute.is_some() => {
            let store = match store_of(cli.project.as_deref()) {
                Ok((store, _)) => store,
                Err(message) => {
                    sqln::batch::report_error(&message);
                    return ExitCode::FAILURE;
                }
            };
            if let Some(file) = &cli.log
                && let Err(error) = sqln::log::open(file)
            {
                sqln::batch::report_error(&error.to_string());
                return ExitCode::FAILURE;
            }
            // The dash reads the script before SQLN resolves a connection, so no
            // password question comes before an input failure.
            let sql = match cli.execute.as_deref() {
                Some("-") => match sqln::batch::read_standard_input() {
                    Ok(text) => text,
                    Err(error) => {
                        sqln::batch::report_error(&error.message);
                        return ExitCode::from(if error.usage { 2 } else { 1 });
                    }
                },
                Some(sql) => sql.to_owned(),
                _ => unreachable!("The match checks --execute."),
            };
            let options = sqln::batch::Options {
                store,
                target: cli.target,
                connection: cli.connection,
                scope: cli.scope,
                sql,
                output: cli.output,
                single_transaction: cli.single_transaction,
                continue_on_error: cli.continue_on_error,
                yes: cli.yes,
                password_file: cli.password_file,
                connection_options: cli.connection_options,
            };
            if let Err(error) = sqln::batch::run(options) {
                sqln::batch::report_failure(&error.message, error.hint.as_deref());
                return ExitCode::from(if error.usage { 2 } else { 1 });
            }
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
                    eprintln!("sqln: {message}");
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
                return ExitCode::FAILURE;
            }
        }
        Err(message) => {
            eprintln!("sqln: {}\n\n{HELP}", printable(&message));
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}
