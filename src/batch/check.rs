//! `sqln connections test`: one session of a saved connection, without SQL.

use std::io::{self, Write};

use super::{Access, Error, Executor, auth, resolve};
use crate::connector::Failure;
use crate::exec::ExecEvent;
use crate::grid::printable;
use crate::ui::text;

/// Opens one session inside the connect limit of the connection, and closes it. It
/// saves nothing and creates no database.
pub fn test_connection(access: Access) -> Result<(), Error> {
    let (mut definition, stored, _) = resolve(&access)?;
    auth::authenticate(&mut definition, stored.as_ref(), &access)?;
    let _copy = super::url::prepare(&mut definition, stored.as_ref(), &access, false)?;
    let mut executor = Executor::new()?;
    crate::log::event("connections test started");
    executor.manager.test_connection(
        0,
        crate::connector::open(&definition),
        definition.connect_timeout,
        false,
    );
    let answer = executor.answer(|event| match event {
        ExecEvent::ConnectionTested { result, .. } => Some(result),
        _ => None,
    });
    executor.manager.shutdown();
    answer?.map_err(Failure::from)?;
    writeln!(
        io::stderr(),
        "sqln: {}: {}",
        printable(&definition.name),
        text::FORM_TEST_OK
    )?;
    Ok(())
}
