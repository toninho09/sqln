---
name: add-setting
description: Use when you add or change a user setting of sqln (a preference in config.json that the Settings screen shows), such as an on/off value or a choice from a list.
---

# Add a setting

## Exemplar

Copy one of these settings. Find every place with `git grep -n --untracked` on its names:

- On/off: `chart_auto_open`, field `Field::ChartAutoOpen`, JSON key `chartAutoOpen`, default `DEFAULT_CHART_AUTO_OPEN`.
- Choice: `chart_numbers`, field `Field::ChartNumbers`, JSON key `chartNumbers`, type `NumberFormat` (default from `Default`).

## Steps

1. `crates/store/src/store/config.rs`: add `Option<T>` to `Preferences` (with `#[serde(default, skip_serializing_if = "Option::is_none")]`) and `T` to `Config`. A choice is an enum with `#[serde(rename_all = …)]`. An on/off value gets a `DEFAULT_<NAME>` constant.
2. `crates/store/src/store/config/load.rs`: fill the `Config` field in `combine` with `layered!(<name>)` and the default.
3. `crates/core/src/text/settings.rs`: add `FIELD_<NAME>`, the label of the field.
4. `crates/ui/src/settings/fields.rs`: add the `Field` variant and put it in the `fields` of its `Section`.
5. `crates/ui/src/settings/draft.rs`: add the `Option<T>` field to `Draft` and fill it from the preferences.
6. `crates/ui/src/settings.rs`: add the getter on `SettingsForm`, the arm of `inherited`, the default text, the arm of `change` (`next_bool` or `next_choice`), and the copy to `Preferences` in `preferences`.
7. `crates/ui/src/ui/settings.rs`: add the arms of `label` and `choice`.
8. Apply the value in the application. Choose its place:
   - An interface value goes in `Preferences` of `src/app/state.rs`, as `chart_numbers`. It exists also when nothing loads or saves files.
   - A value that works with the files (the history, the audit log) goes in `Persist` of `src/app/persist.rs`, as `query_history`. `self.config.persist` is `None` when nothing loads or saves, so read it with a default (exemplar: `App::chart_auto_open` in `src/app/chart.rs`).
9. For a `Preferences` value, change each place of `chart_numbers`:
   - `src/app.rs`: the field of `Options`, its default, and the copy into `Preferences`;
   - `src/app/persist.rs`: `apply_preferences` (the value at start);
   - `src/app/persist/configuration.rs`: `apply_config` (the value after a save or a file change);
   - `src/app/draw.rs`: give it to the drawing (`BarData` of `crates/ui/src/ui/console.rs`), or give it to the flow that uses it.
   - The code that uses it gets it as a parameter. For `chart_numbers`: `BarData` gives it to `draw_chart` (`crates/ui/src/ui/chart.rs`), and `chart_svg` (`src/app/chart.rs`) gives it to `to_svg` (`crates/core/src/chart/svg.rs`). Update the tests that call these functions.
10. For a `Persist` value, change each place of `query_history`: the field of `Persist` and `Persist::start` in `src/app/persist.rs`, and `apply_config`.

## Tests

- Saved file: copy `the_settings_save_the_chart_opening` in `tests/persist/settings.rs` (`tab_to_setting`, change, `save_settings`, read the JSON key).
- Behavior: test the effect in the lowest crate. Example: `crates/ui/tests/sqln_ui/chart.rs` sets `console.chart_auto_open`.

## Documents

- Run `make doc-impact` and check each document that it lists.
- `docs/SETTINGS.md`: one row in the table of the section (label, values, default, JSON key, effect).
- The decision of the feature (skill `write-decision`).

## Decisions

Run `scripts/doc-section.sh --find '<feature word>' docs/decisions` and read only the matching heading.

Read nothing more unless a step fails or the code does not match the step. Then use skill `deliver` for checks.
