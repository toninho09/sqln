//! Explanations of a stop.

use super::*;

#[test]
fn a_refused_execution_returns_the_console_to_idle() {
    use sqln::editor::RunScope;
    use sqln::exec::{ExecEvent, ExecutionEnd, StatementStatus};
    use sqln::grid::Budget;

    let mut f = Fixture::new("refused-run");
    f.write("SELECT 1;");
    let budget = Budget::new(1024);
    let plan = f
        .app
        .console_mut()
        .editor
        .plan_run(RunScope::Script)
        .unwrap();
    let console = f.app.console_mut().id;
    f.app.console_mut().begin_execution(7, &plan, &budget);
    assert!(f.app.console().is_busy());
    let event = ExecEvent::ExecutionFinished {
        fix: None,
        console,
        execution: 7,
        end: ExecutionEnd::Refused,
        message: Some("The console already has an execution.".to_owned()),
    };
    f.app.console_mut().on_event(event, &budget);
    assert!(
        !f.app.console().is_busy(),
        "a refused execution leaves no wait for an end"
    );
    f.assert_sees("The console already has an execution.");
    // The console accepts a new execution after the refusal.
    f.app.console_mut().begin_execution(8, &plan, &budget);
    assert!(f.app.console().is_busy());
    let key = sqln::exec::StatementKey {
        console,
        execution: 8,
        index: 0,
    };
    let event = ExecEvent::StatementFinished {
        fix: None,
        key,
        status: StatementStatus::Success,
        end: Some(Default::default()),
        error_offset: None,
    };
    f.app.console_mut().on_event(event, &budget);
    let event = ExecEvent::ExecutionFinished {
        fix: None,
        console,
        execution: 8,
        end: ExecutionEnd::Completed,
        message: None,
    };
    f.app.console_mut().on_event(event, &budget);
    assert!(!f.app.console().is_busy());
}

#[test]
fn a_stop_between_statements_explains_the_end() {
    use sqln::exec::StatementStatus;
    let mut f = Fixture::new("stop-between");
    f.write("SELECT 1; SELECT 2; SELECT 3;");
    let statuses = vec![
        StatementStatus::Success,
        StatementStatus::NotExecuted,
        StatementStatus::NotExecuted,
    ];
    finish_with_stop(&mut f, statuses);
    f.assert_sees("Stopped before statement 2. The database did not receive it.");
}

#[test]
fn a_statement_that_ends_after_the_stop_request_explains_the_end() {
    let mut f = Fixture::new("stop-success");
    f.write("SELECT 1;");
    finish_with_stop(&mut f, vec![sqln::exec::StatementStatus::Success]);
    f.assert_sees("The last statement ended before the stop request.");
}

#[test]
fn a_stopped_statement_needs_no_second_message() {
    let mut f = Fixture::new("stop-once");
    f.write("SELECT 1; SELECT 2;");
    use sqln::exec::StatementStatus;
    finish_with_stop(
        &mut f,
        vec![StatementStatus::Stopped, StatementStatus::NotExecuted],
    );
    f.assert_sees("Statement 1: stopped.");
    assert!(!f.sees("Stopped before"));
}
