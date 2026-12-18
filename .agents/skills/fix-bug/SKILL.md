---
name: fix-bug
description: Use when you fix a bug in sqln (a wrong result, a crash, a wrong screen, a wrong text) or a test that fails only sometimes.
---

# Fix a bug

For a test that fails only sometimes, go to "A test that fails only sometimes".

## Steps

1. Find the code. Search with exact names from the report: the text on the screen (`git grep -n --untracked '<text>' crates/core/src/text/`), the key, the setting, the error, or the test. To read the committed version of a file, use `git show HEAD:<file>`. Read `docs/WHERE-TO-START.md` only when the search finds nothing.
2. Make sure that it is a bug. When the report names a setting, a key, an action, or a feature word, run `scripts/decisions-for.sh <it>` and read the sections that it lists with `scripts/doc-section.sh`. When a decision approves the current behavior, the fix is a change of behavior: ask the owner first. When the report names none of them, skip this step.
3. Write the regression test first (`../deliver/references/tests.md` tells where). Test what the user sees: the result, the screen, the text. Run `make test P=<package> T=<target> F=<test>` and see it fail for the reason of the bug.
4. Fix the cause where the code is, not in each caller. Keep the contracts of "Rules" in `AGENTS.md`: no wait for the database on the interface thread, stale events rejected, no SQL or secrets in logs.
5. Run the test again and see it pass. Run the tests of the same file: a fix can break a near behavior.
6. When the same mistake can be in other places (a copy of the code, another dialect, the other grid), search for it with exact names and fix it there too, with a test.

## A test that fails only sometimes

The test exists, so it is the regression test. Find the cause before you change it.

1. Prove it: `make repeat-test F=<test> P=<package> T=<target> N=50`. It prints `<k> of 50 runs failed` and the first failure. The target is `sqln` for `tests/`: `tests/persist/themes.rs` is a module of `tests/persist.rs`, and its helpers are in that file.
2. Read the screen or the values that the failure prints. They tell the cause:
   - The text comes later (a load, a connection, a run): an assert that reads the screen once, such as `assert_sees`, runs before the event. Wait with `pump_sees` or `pump_until` of the same harness.
   - The text is there, but cut or moved: a column width or a suffix that changes with time, such as `(loading)`. Assert a text that the width always shows, and write why in a comment.
   - Other causes: the order of results, a shared file or port, the clock.
3. Fix that cause. Do not add a sleep or a retry. Do not shorten an assert without a cause from step 2.
4. Prove the fix: run `make repeat-test` again with the same `N`, and see `0 of 50 runs failed`.

## Documents and decisions

- A fix that makes the code agree with a decision or a document changes no document.
- A fix that the owner approved as a new behavior gets a decision (skill `write-decision`) and the documents that `make doc-impact` lists.
- Report each conflict between code, tests, and documents that you found.

Then use skill `deliver`. Read nothing more unless a step fails or the code does not match the step.
