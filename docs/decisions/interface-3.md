# Decisions — Interface (part 3)

<!-- Agents: older decisions of this area, newest first. List the headings with scripts/doc-section.sh --toc docs/decisions/interface-3.md, then read one: scripts/doc-section.sh docs/decisions/interface-3.md 'heading'. -->

Part of the [decision record](../DECISIONS.md). The rules at the top of that file apply here.
The decisions of this area are in 3 files, newest first: [part 1](interface.md) · [part 2](interface-2.md) · part 3.

## nvim-style interface — 2026-10-31

**Defined:** the user asks for a prettier interface, close to nvim and an IDE.
The user approves these four points before the implementation.
The code already implements the four points.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Colors | `astrodark` theme in RGB with truecolor; ANSI theme in the other cases; `NO_COLOR` without color | ANSI only | Own backgrounds and tones separate the panels; the palette comes from the nvim theme of the user. This decision replaces "use the ANSI colors of the terminal" |
| Layout | No boxes: tabs over the whole width, navigator, panel title, status bar, and hint line | Box with border on each panel | Each box spends two rows and two columns, and 80 x 24 is the minimum |
| Icons | Unicode by default; `icons: "nerd"` in `config.json` | Nerd Font only | The Monaco font of the user does not have those symbols |
| Connection icon | With `icons: "nerd"`, the database logo comes before the name, unless the connection has a chosen icon. In the Unicode set, `⛁` comes before the name and `pg`, `my`, `sq`, or `rd` after. `NO_COLOR` has no icon | Emoji, which takes 2 columns and is not a logo; image in the terminal, unreadable at 1 or 2 cells | Unicode does not have those logos. In iTerm, the Nerd Font Bundle shows the logos and keeps Monaco in the text |
| Themes | Color schemes as data in `ui/schemes`, picked in `Settings > Appearance`, with a preview before saving. Details in "Themes — 2026-10-31" | One style function per theme | Each new theme becomes a color table, and the tests check the contrast |
| Features | `Ctrl+W` menu, command palette, welcome screen, scroll bars, current line, and row number in the grid | Visual changes only | The user also asks for a more intuitive interface |

These choices follow the rules above on the points the rules left open.

| Subject | Choice | Rejected | Reason |
|---|---|---|---|
| Page buttons in the table | **Previous** and **Next** move the cursor in the accumulated rows; **Next** loads the missing page | Replace the rows on each page, with a new query to go back | Keeps the rule of keeping the previous rows, the budget, and the query per page; going back does not repeat the query |
| Page buttons in the console | Do not offer | New query per page | The more-rows decision in the console applies: repeating the query changes the SQL and can show another result |
| Key that accepts a suggestion | `suggestionKeys` option: `tab` (default), `enter`, or `both`, in the editor and the table filter | Only `Tab`, as in the original plan | Reopened by the user on 2026-10-31; the default keeps the old rule, and `Enter` accepts only by explicit choice |
| Time precision | Three decimal places during the execution and in the last time, with an update every 100 ms | Whole seconds; 250 ms | User request; at 250 ms the last digits stay almost still |
| Execution state in the tabs | Badge with a colored background at the start of the tab, with the time during the execution | Symbol at the end of the tab, beside the name | At the end, `✗` would sit beside the closing `×`; a color block is hard to miss |
| End of the result badge | The badge leaves when the user leaves the tab, or with the next execution | Keep until the next execution; leave when entering the tab | A tab with a badge means a result the user has not seen yet |
| Start of the time | When the execution starts, without the password wait | From the run key | The time measures the database, not the password typing |
| Tabs of the last session | Reopen at startup, with the `reopenTabs` option and default on | Manual list only, as in the original plan; ask at startup | Reopened by the user on 2026-10-31: the text is already saved, and the reopening runs no SQL |
| Table of the last session | Load on the first selection; a tab that starts on screen waits for `Enter` or **Apply filters** | Load at startup | The connect-on-first-use rule stays: the opening does not connect and does not ask for a password |
| Tab list after a failure | Invalid configuration or a locked console keeps the file list | Write the list of the current session | A session that could not reopen the tabs cannot erase that list |
| Close tab with the mouse | `×` at the end of each tab, with the questions of `Ctrl+W c` | Close without questions; show `×` only on the active tab | A click cannot discard a transaction or a text; the `×` on each tab closes another tab without changing the screen |
| Hint line commands | Key with the menu key style, effect with the hint color, and two spaces between the commands | Separate with ` · ` | The color marks the start of each command; ` · ` passes 80 columns in the navigator, and two spaces fit in 80 |
| Message duration | 8 s; a key, a paste, or a click removes it before | Remove only with a key; the pointer and the wheel also remove | A message without a deadline stays frozen for a mouse user; moving the pointer is not an answer to the message |
| Credential wait | The message comes from the state of the attempt | Use the same deadline of the other messages | A long vault wait stays active after 8 s, and the end of the wait must remove the message |
| Height | Line under the tabs and panel title only with 30 lines or more | Always show | At 80 x 24, the editor and the grid keep the 18 rows of before |
| Theme without color | Keeps `[Run]`, without icons and without `○` | Same symbols as the other themes | Without color, the bracket identifies a button |
| ANSI theme | No background on the base, the panel, and the current line | Black background | The terminal profile can be light |
| Editor numbers | Own drawing, with `LineNumbers::None` in EdTUI | Change the fork | The fork must stay small until the release |
| Second palette key | `Ctrl+W :` | Only `Ctrl+P` | Rule 2 of `KEYMAP.md` asks for another path, and `Ctrl+P` is not in the `keytest` record |
| Keys in the palette | A navigator key appears only with the navigator in focus | Always show | Outside the navigator, that letter becomes text |
| Key label | `Ctrl+P`, with the uppercase letter | `Ctrl+p` | A lone letter keeps the case, because `n` and `N` are different keys |
| Connection form | Groups with four arrangements, from the most spaced to the compact, according to the screen. Reopened on 2026-11-03: a sidebar with sections | Scrolling inside the window | All the fields stay visible, and the 80 x 24 test stays valid |
| Form focus | Mark, highlighted label, and own background | Cursor only | The user could not see the selected field |
| SQLite file in the form | The typed text starts from the current directory, and the connection saves the full path; a saved and unchanged path stays as it is | Resolve the typed text by scope; convert a saved path too | The user asks for the path of the test. The test used the current directory, and the saved connection opened another file. Editing another field does not change a hand-written relative path |
| SQLite file in a project | Write the full path also into the project `config.json` | Write relative to the project root | It is the user request. Consequence: that path is valid only on this machine; a hand-written relative path stays valid |

## Themes — 2026-10-31

The user asked for themes, runtime switching, and the default theme choice in Settings.
The later subsection **Per-connection theme** records the implemented connection-specific theme.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| List | Tokyo Night, Catppuccin Mocha, Catppuccin Latte, Gruvbox, and Nord, besides Astrodark and `ansi` | More themes | The tones differ at first sight, which helps the per-connection theme. Latte covers those who prefer a light background |
| Definition | `Scheme` in `ui/schemes.rs`; `Theme::from_scheme` distributes the colors | Copy the styles for each theme | A new theme does not repeat the style list |
| Color adjustments | Latte, Nord, and Tokyo Night change some tones of the original palette | Original palette without changes | Some original tones do not pass the minimum contrast: 4.5 on text and 3 on marks and labels |
| Preview | The choice changes the colors before saving, and cancel restores the saved theme | Apply only on save | The theme name does not show the colors. The preview also limits the damage on a terminal without truecolor |
| Section | `Appearance`, last in the list | Field in `General` | The per-connection theme and the icons have a natural place in that section |
| File values | `kebab-case`, such as `tokyo-night` | `lowercase` | `auto`, `astrodark`, and `ansi` stay valid, and the new names stay readable |

### Per-connection theme

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Who decides | The connection of the open tab, in console or table, changes the whole screen | Selected connection in the navigator; only the status bar | The production alert needs to follow where the command runs. The selection in the navigator runs nothing |
| Without its own theme | The tab uses the default theme | Inherit the theme of the previous tab | The color of a tab does not depend on the path to it |
| Choice point | `App::draw` computes the theme each frame, in `theme_choice` | Change the theme on each tab change | There are many tab-change paths. The computation in one point forgets none, and the preview needs no own code |
| Active connection | The form allows changing name and theme (`display_only`), and the button goes from `Save name` to `Save` | Require a disconnect | The user needs to mark production with the session open. A theme does not change access, so no session closes |
| Reload | `update_stored` applies the theme even with the connection in use | Postpone until disconnect | The file and the screen stay equal, and the transaction continues |
| Settings with its own theme | The screen shows the chosen default theme while the dialog is open | Keep the connection theme | Without that, the preview would seem broken in a tab with its own theme |
| Place in the form | Last field of the options | Beside the name | It sits at the end of `Tab` and does not change the order of the access fields |

With the **Theme** and **Icon** fields, the form uses the compact mode up to 31 rows. The mode with spaces between groups now needs 32 rows.

### Per-connection icon

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Choice | Fixed list of 14 icons in the form | Text field to paste a symbol | SQLN cannot ask the terminal font. The list guarantees an existing symbol, and a pasted symbol could become an empty box |
| Symbols | Unicode of 1 column, checked with Monaco on macOS, equal in all sets | Nerd Font symbols | Nerd Font is optional, and without it those symbols become an empty box. These symbols exist with or without it |
| Outside the list | `⚡`, which becomes a 2-column emoji, and `⛨` and `⚿`, wider than the cell | Accept any Unicode symbol | A wide symbol misaligns the navigator line |
| `NO_COLOR` | Shows the chosen icon | Hide, like the other icons | The choice belongs to the user, and the theme does not identify production in that mode |
| Database mark | Stays after the name, in all sets | Disappear, because the logo left its place | The chosen icon does not say which the database is |

### Known limitations

- An RGB theme on a terminal without truecolor can show wrong colors. The explicit choice wins, because `COLORTERM` is missing in some terminals with support, such as an SSH session.
- With `NO_COLOR`, the field changes the file but not the colors. The per-connection theme does not identify production in that mode.
- On a disconnect with the form open, it reloads the saved definition. A name or theme not yet saved goes back to the saved value.

### Pending items

- Validate the themes and the icons in a real terminal. The visual check used the screens drawn with the Monaco font, outside the terminal.

## UI kit — 2026-11-07

The user asked for a shared UI kit: easier screen creation, one visual language, and only slight differences between modals, fields, and buttons. The migration moved the shared pieces to `src/ui/kit` in phases that preserved the screen first, then applied the variation contract.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Structure | `ui/kit` holds geometry, semantic styles, modal chrome, form rows, buttons, inputs, lists, prompts, feedback, measurement, and panel titles | Keep the helpers in `widgets.rs` and each screen | One place for the base look; a screen declares fields and rows |
| Modal | One rounded chrome with title, sidebar, content, note, and buttons; only size, placement, sidebar, heading, body, and bottom title vary | One border or footer per screen | The position of the title, note, and buttons stays the same on every screen |
| Field | One row with the focus mark, label, value padding, and `field`/`field_focus`; labels use `Narrow` (16) or `Wide` (24) | A magic label width per dialog | A new field inherits the focus and padding rules |
| Button | `Dialog`, `Toolbar`, and `Inline` variants over one row; height 1, gap 2 | A manual loop per screen | Focus, disabled, and click areas stay equal |
| Note | `Info`/`Hint` use `hint`, `Success` uses `mark_good`, `Warning` uses `mark_neutral`, `Error` uses `error` | One mapping per screen | The same message looks the same on every screen |
| List | Selected `list_selected`, normal `list`; trees use `tree_selected`/`tree_cursor` | `dialog_focus` for list selection | Lists, trees, and fields keep different meanings |
| Visual changes | Form label 25 → 24; `Info` notes from `status` to `hint`; list normal rows from `dialog` to `list`; picker/conflicts selection from `dialog_focus` to `list_selected` | Keep every current value | The user asked for fewer variations; these are the only pixels that change |
| Exceptions | The parameters panel keeps its byte cursor and display-width renderer; the editor review keeps its key/label degradation above the kit | Force every renderer into the kit at once | Both have rules that the form row does not share |

## Custom themes — 2026-11-08

The user asked for theme creation in Settings, with a full palette editor, both scopes, a live preview, and no write before the dialog save.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Storage | One file per theme, `themes/<id>.json`, in the folder of each scope | Colors inside `config.json` | A palette of 30 colors would bloat the file, and a project theme becomes versionable and shareable |
| File format | `version`, `name`, and `colors` with every palette color as `#RRGGBB`, `denyUnknownFields` | A base plus overrides | One file stands alone, and a typo in a key names its file. The conversions between `Colors` and `Scheme` list every field, so the compiler checks the sync |
| Precedence | A project id wins over a global id, as the preferences do | Namespaces such as `project/x` | One rule for the whole configuration, and the list marks the origin |
| Name | The display name is free; the file id comes from the name, slug to `[a-z0-9-]`, and a reserved built-in name refuses the theme | A free id field | The user thinks in names, not ids. The reserved names keep a file from shadowing a built-in theme |
| Editor | A sub-mode of the Appearance section, as the shortcuts: name, base, and one hex input per color with a swatch | A separate dialog window | The settings modal already has sub-modes, and the focus, the mouse, and the keyboard stay in one place |
| Base | Only for a new theme; changing it replaces the whole palette | Merging the changes over the base | The palette is complete data, not a diff, so the base is only a starting point |
| Live preview | The editor draft resolves in `App::choose_theme` each frame, before the loaded catalog | A preview pane inside the editor | The theme of the whole screen is the preview, and the existing choice point needs no new code. A draft without a name resolves to the placeholder `draft` |
| Contrast | The editor warns with the count of places below the WCAG minima, shared with the tests of the built-in schemes | Block the save | The user owns the palette, and a terminal can be light or dark; the warning informs, the file is valid |
| Save | The dialog save writes new or edited themes, then `config.json`, then removes deleted themes; nothing before it | Write each theme file at the editor exit | The dialog keeps its contract "writes nothing before the save". Each file write is atomic, but the group is not: on failure, the dialog reports the error and retains the draft for retry |
| Delete | Refuse while in use, by the effective draft of the dialog or by a connection; otherwise the removal joins the save | Ask first with a dialog | The removal is reversible until the save, and the refusal explains the reason and the way out |
| Conflicts | Each write carries the hash of its load, under `locks/themes.lock` | Replace without a check | The rule of `config.json` applies: another program's change never goes away silently |
| Preferences conflict | The save of the preferences carries the hash of `config.json` when the dialog opened. A file that another program changed refuses the save, and the note asks to close and open the dialog again | Write the snapshot of the dialog over the file | User choice, 2026-11-27. The snapshot removed the change of another instance or of a hand edit without a message |
| Damage | A file that cannot load gives a note at the start, in Settings, and at each reload; the other files load | Block the configuration | A theme is not critical data, and one damaged file cannot stop the connections |
| Missing theme | The choice falls back to `auto`, with a note in the status bar | Keep the last colors or quit | The data is not critical, and the note names the theme and the fallback |
| External change | The poll hashes a manifest of the folder names and contents, and the existing reload question covers the themes | Reload without a question | The rule of `config.json` applies, and `ReloadConfig` already reloads both |
| Per-connection theme | The connection form cycles the built-in themes and the customs of both scopes | The connection picks its own scope only | The resolution is the merged catalog, and a project can share a theme that a global connection uses |

## Getting-started guide in the help — 2026-11-13

The user asked for a help screen for users who are lost. `F1` already showed only the key reference.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Kind | A getting-started guide with topics, short texts, and steps | Context help per panel; an interactive tour | User choice |
| Place | Guide pages inside `F1`, with no new shortcut | A new command; a link on the home screen only | User choice |
| Topics | Connect and open a console; run SQL and results; explorer and tables; Kafka SELECT; scripts, palette, and settings | More topics, such as AI | User choice. The Kafka topic was added later on the same day |
| First page | `F1` always opens on the first topic | Open on **All keys**; guide only without a connection | User choice |
| Sidebar | The window has a sidebar with one row per page: each topic, **All keys**, then each key group. It replaces the `Group:` row | Only the topics in the sidebar | User choice. One list for all pages. `Tab`, `Shift+Tab`, and a click open a page |
| Search | The filter acts on the open page. On a topic, it keeps the matching steps and examples, and the title and text stay | The filter hides the sidebar pages without a match | User choice. A key page never shows the guide text |
| Kafka topic | Always shown. It covers basic SELECT (`LIMIT`, `SCAN`, `PARTITION`, `START AT`), `WHERE` filters, `EMIT CHANGES`, and `TOPICS` and `PARTITIONS` | Only with a saved Kafka connection | User choice |
| Divider and title | The sidebar divider joins the border only where the border line shows | Cut the title | The help title is longer than the sidebar, and the join hid one letter |
| Keys of the steps | The effective key of the mode and the custom shortcuts. An explorer step starts with the focus key. A command without a key shows the palette path | Fixed key texts | The guide must stay correct with Vim mode and custom shortcuts |
| Labels | The title is `Help · <mode> · <panel>`. The hint row shows `F1 help`, and the welcome screen shows **Show help** | Keep `Keys` and `F1 keys` | `F1` no longer opens on the keys. The width does not change |
