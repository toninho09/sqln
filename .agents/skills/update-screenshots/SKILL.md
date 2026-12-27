---
name: update-screenshots
description: Use when a change of sqln makes an image of docs/images stale (a screen, a text, a key, the version), or when you add a new image to a document.
---

# Update the screenshots

The full guide is `scripts/screenshots/README.md`. Read its table of scenarios first, and the section "Add or change an image" only for a new image.

## Steps

1. Find the scenario that writes the image in the table of `scripts/screenshots/README.md`.
2. Run `make screenshots S=<scenario>` (several: `S="a b"`). A change of all screens, such as the version, needs `make screenshots`.
3. Open each image that the command lists as changed, and check that the documents agree with it.

## A new or changed image

1. Change the scenario function in `scripts/screenshots/run.py`. Exemplar: `chart_view` (keys, `t.until`, `t.shot`).
2. Call `t.shot(name, expect)`. Make `expect` a text that shows only after the keys have their effect.
3. Before a key that needs a slow result (a run, a connection), call `t.until(text)`. Do not add a fixed pause.
4. A new scenario goes in `SCENARIOS` and in the table of `scripts/screenshots/README.md`.
5. Link the new image in a document. Remove an image that no scenario writes.

## The landing page

The terminals of the site are recorded screens, not images of `docs/images`. When a change makes one of them stale, run `make tapes S=<tape>`. The table of the tapes is in "Landing page" of `scripts/screenshots/README.md`.

## Known failures

- A failing scenario keeps its images; the other scenarios update theirs. The message names the scenario and its last shot: the failure is in the keys after that shot.
- An interface change can break a `t.until` or `expect` text. Read the screen that the failure prints and change the text.
- A new image fails with "No document shows these images" until a document links it.
- The Kafka and Cassandra scenarios need `docker compose -f compose.test.yaml up -d cassandra kafka`. Stop the services after the run.
- Do not type a full path of your computer in a scenario: it shows in the image.

Read nothing more unless a step fails.
