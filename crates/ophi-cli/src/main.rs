#![forbid(unsafe_code)]
#[cfg(feature = "dashboard")]
mod dashboard;

use clap::{Parser, Subcommand, ValueEnum};
use ophi_core::{
    CaseStatus, Error, HistoryOrder, KnowledgeIndex, MAX_RECORD_BYTES, NewCase, NewEntry,
    Repository, SqliteRepository,
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    io::{self, Read},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser)]
#[command(
    name = "ophi",
    version,
    about = "Local-first, append-only exploration history"
)]
struct Cli {
    #[arg(long, global = true, default_value = "ophi.db")]
    db: PathBuf,
    /// Open an existing database without creating or migrating it.
    #[arg(long, global = true)]
    read_only: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Serve a read-only web dashboard for an existing database.
    #[cfg(feature = "dashboard")]
    Dashboard {
        #[arg(long, default_value_t = 8787)]
        port: u16,
        /// Listen on all interfaces inside Docker. Publish only to host loopback.
        #[arg(long)]
        container: bool,
    },
    /// Write a portable JSON Lines snapshot to a new file.
    Export { path: PathBuf },
    /// Restore a snapshot to a new --db path.
    Restore { path: PathBuf },
    /// Maintain a disposable Case-local index.
    Index {
        #[arg(value_enum)]
        action: IndexAction,
        case_id: String,
    },

    Case {
        #[command(subcommand)]
        command: CaseCommand,
    },
    Entry {
        #[command(subcommand)]
        command: EntryCommand,
    },
}

#[derive(Subcommand)]
enum CaseCommand {
    /// Recall matching records and direct corrections (JSON on stdin).
    Recall,
    /// Atomically append a batch and optional status delta (JSON on stdin).
    Remember,
    /// Read a lesson and its later checks, counterexamples and revisions.
    Lesson {
        case_id: String,
        entry_id: String,
        #[arg(long)]
        allow_source: Vec<String>,
    },
    /// Append an evidence-backed lesson from JSON on stdin.
    PublishLesson {
        #[arg(long)]
        allow_source: Vec<String>,
    },
    /// Find a literal substring in Entry content, newest first.
    Search {
        case_id: String,
        #[arg(long)]
        query: String,
        #[arg(long)]
        kind: Option<String>,
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },

    /// Create a Case; omit --title to read {"title":"..."} from stdin.
    Create {
        #[arg(long)]
        title: Option<String>,
        /// Retry identifier for --title. JSON requests supply request_id directly.
        #[arg(long, requires = "title")]
        request_id: Option<String>,
    },
    /// Find Cases by literal title substring.
    List {
        #[arg(long)]
        query: Option<String>,
        #[arg(long)]
        after: Option<String>,
        #[arg(long, default_value_t = 100)]
        limit: usize,
    },
    Get {
        id: String,
        /// Include the latest published status and whether any entries follow it.
        #[arg(long)]
        include_status: bool,
    },
    /// Append a structured Case status from stdin.
    PublishStatus,
    History {
        case_id: String,
        #[arg(long)]
        after: Option<String>,
        #[arg(long, default_value_t = 100)]
        limit: usize,
        #[arg(long, value_enum, default_value = "oldest-first")]
        order: HistorySort,
    },
}

#[derive(Clone, ValueEnum)]
enum IndexAction {
    Status,
    Sync,
    Rebuild,
}

#[derive(Clone, ValueEnum)]
enum HistorySort {
    OldestFirst,
    NewestFirst,
}

#[derive(Subcommand)]
enum EntryCommand {
    /// Read a NewEntry JSON object from stdin.
    Append,
    Get {
        id: String,
    },
}

fn input<T: DeserializeOwned>() -> Result<T, Error> {
    let mut bytes = Vec::new();
    io::stdin()
        .lock()
        .take((MAX_RECORD_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| Error::Validation(format!("cannot read stdin: {e}")))?;
    if bytes.len() > MAX_RECORD_BYTES {
        return Err(Error::Validation("input exceeds 1 MiB".into()));
    }
    Ok(serde_json::from_slice(&bytes)?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateCaseRequest {
    title: String,
    request_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AppendEntryRequest {
    case_id: String,
    kind: String,
    content: String,
    author: String,
    #[serde(default)]
    references: Vec<ophi_core::Reference>,
    request_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PublishLessonRequest {
    case_id: String,
    author: String,
    lesson: ophi_core::Lesson,
    request_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PublishStatusRequest {
    case_id: String,
    author: String,
    status: CaseStatus,
    request_id: Option<String>,
}

fn require_writable(read_only: bool) -> Result<(), Error> {
    if read_only {
        return Err(Error::Validation(
            "write commands are unavailable in read-only mode".into(),
        ));
    }
    Ok(())
}

fn run(cli: Cli) -> Result<Value, Error> {
    // Parse write requests before opening or initializing the database.
    match cli.command {
        #[cfg(feature = "dashboard")]
        Command::Dashboard { port, container } => dashboard::serve(cli.db, port, container),
        Command::Case {
            command: CaseCommand::Recall,
        } => {
            let query = input()?;
            Ok(serde_json::to_value(
                SqliteRepository::open_read_only(cli.db)?.recall(query)?,
            )?)
        }
        Command::Case {
            command: CaseCommand::Remember,
        } => {
            require_writable(cli.read_only)?;
            let request = input()?;
            Ok(serde_json::to_value(
                SqliteRepository::open(cli.db)?.remember(request)?,
            )?)
        }
        Command::Case {
            command:
                CaseCommand::Lesson {
                    case_id,
                    entry_id,
                    allow_source,
                },
        } => Ok(serde_json::to_value(
            SqliteRepository::open_read_only(cli.db)?.get_lesson(
                &case_id,
                &entry_id,
                &allow_source,
            )?,
        )?),
        Command::Case {
            command: CaseCommand::PublishLesson { allow_source },
        } => {
            require_writable(cli.read_only)?;
            let req: PublishLessonRequest = input()?;
            Ok(serde_json::to_value(
                SqliteRepository::open(cli.db)?.publish_lesson(
                    req.case_id,
                    req.author,
                    req.lesson,
                    req.request_id.as_deref(),
                    &allow_source,
                )?,
            )?)
        }
        Command::Export { path } => {
            require_writable(cli.read_only)?;
            Ok(serde_json::to_value(
                SqliteRepository::open_read_only(cli.db)?.export_archive(&path)?,
            )?)
        }
        Command::Restore { path } => {
            require_writable(cli.read_only)?;
            Ok(serde_json::to_value(SqliteRepository::restore_archive(
                &path, &cli.db,
            )?)?)
        }
        Command::Index { action, case_id } => {
            let repo = SqliteRepository::open_read_only(cli.db)?;
            let status = match action {
                IndexAction::Status => repo.index_status(&case_id)?,
                IndexAction::Sync | IndexAction::Rebuild => {
                    require_writable(cli.read_only)?;
                    repo.sync_index(&case_id, matches!(action, IndexAction::Rebuild))?
                }
            };
            Ok(serde_json::to_value(status)?)
        }
        Command::Case {
            command:
                CaseCommand::Search {
                    case_id,
                    query,
                    kind,
                    limit,
                },
        } => Ok(serde_json::to_value(
            SqliteRepository::open_read_only(cli.db)?.search(
                &case_id,
                &query,
                kind.as_deref(),
                limit,
            )?,
        )?),
        Command::Case {
            command: CaseCommand::Create { title, request_id },
        } => {
            require_writable(cli.read_only)?;
            let request = match title {
                Some(title) => CreateCaseRequest { title, request_id },
                None => input()?,
            };
            Ok(serde_json::to_value(
                SqliteRepository::open(cli.db)?.create_case_with_request_id(
                    NewCase {
                        title: request.title,
                    },
                    request.request_id.as_deref(),
                )?,
            )?)
        }
        Command::Entry {
            command: EntryCommand::Append,
        } => {
            require_writable(cli.read_only)?;
            let request: AppendEntryRequest = input()?;
            Ok(serde_json::to_value(
                SqliteRepository::open(cli.db)?.append_with_request_id(
                    NewEntry {
                        case_id: request.case_id,
                        kind: request.kind,
                        content: request.content,
                        author: request.author,
                        references: request.references,
                    },
                    request.request_id.as_deref(),
                )?,
            )?)
        }
        Command::Case {
            command: CaseCommand::PublishStatus,
        } => {
            require_writable(cli.read_only)?;
            let request: PublishStatusRequest = input()?;
            Ok(serde_json::to_value(
                SqliteRepository::open(cli.db)?.publish_status(
                    request.case_id,
                    request.author,
                    request.status,
                    request.request_id.as_deref(),
                )?,
            )?)
        }
        command => {
            let repo = if cli.read_only {
                SqliteRepository::open_read_only(cli.db)?
            } else {
                SqliteRepository::open(cli.db)?
            };
            match command {
                Command::Case {
                    command:
                        CaseCommand::List {
                            query,
                            after,
                            limit,
                        },
                } => Ok(serde_json::to_value(repo.list_cases(
                    query.as_deref(),
                    after.as_deref(),
                    limit,
                )?)?),
                Command::Case {
                    command:
                        CaseCommand::Get {
                            id,
                            include_status: true,
                        },
                } => Ok(serde_json::to_value(
                    repo.get_case_with_status(&id)?
                        .ok_or(Error::NotFound { entity: "case", id })?,
                )?),
                Command::Case {
                    command:
                        CaseCommand::Get {
                            id,
                            include_status: false,
                        },
                } => Ok(serde_json::to_value(
                    repo.get_case(&id)?
                        .ok_or(Error::NotFound { entity: "case", id })?,
                )?),
                Command::Case {
                    command:
                        CaseCommand::History {
                            case_id,
                            after,
                            limit,
                            order,
                        },
                } => Ok(serde_json::to_value(repo.history_with_order(
                    &case_id,
                    after.as_deref(),
                    limit,
                    match order {
                        HistorySort::OldestFirst => HistoryOrder::OldestFirst,
                        HistorySort::NewestFirst => HistoryOrder::NewestFirst,
                    },
                )?)?),
                Command::Entry {
                    command: EntryCommand::Get { id },
                } => Ok(serde_json::to_value(repo.get(&id)?.ok_or(
                    Error::NotFound {
                        entity: "entry",
                        id,
                    },
                )?)?),
                _ => unreachable!(),
            }
        }
    }
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error)
            if matches!(
                error.kind(),
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            ) =>
        {
            print!("{error}");
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            eprintln!(
                "{}",
                json!({"protocol_version":1,"error":{"code":"invalid_arguments","message":error.to_string()}})
            );
            return ExitCode::from(2);
        }
    };
    match run(cli) {
        Ok(data) => {
            println!("{}", json!({"protocol_version":1,"data":data}));
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!(
                "{}",
                json!({"protocol_version":1,"error":{"code":error.code(),"message":error.to_string()}})
            );
            ExitCode::FAILURE
        }
    }
}
