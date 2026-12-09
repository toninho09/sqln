//! The execution manager: the console tasks, the pools, and the jobs. Only the `sqln`
//! crate depends on this crate, so a change here does not recompile `sqln-ui`.

pub mod exec;

pub(crate) use sqln_agent as agent;
pub(crate) use sqln_core::{catalog, grid, sink, text, wake};
pub(crate) use sqln_exec::{ai, command_log, compare, data_edit, dialect, import};
pub(crate) use sqln_export as export;
pub(crate) use sqln_session::{connector, pool};
pub(crate) use sqln_sql::{sql, structure};
