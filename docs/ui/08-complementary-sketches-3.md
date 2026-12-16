# 8. Complementary sketches (part 3)

## Command palette

`Ctrl+P` opens this window. Each word can appear in the label, shortcut, action name, or technical aliases.
The list includes available functional editor, grid, diagram, compare, and application commands, without duplicate actions.
Stop and transaction actions take priority, then panel actions. Unavailable actions stay out of the list.
Navigator row actions require navigator focus. Add connection and scripts without a connection remain global.
Actions name their target where needed. A panel shortcut appears only where that shortcut works.
The palette includes Apply filters and Clear filters for table filters without adding default shortcuts.
After the commands, the palette lists each field of the current connection form as **Connection: <field> = <value> — <connection>**, and each field of the Settings dialog as **Setting: <field> = <value> — <section>**. A secret field shows no value.
The current connection is the explorer row while the explorer has the focus, else the connection of the open tab. A connection without a saved definition has no rows.
A field row opens its form on the section of the field, with the focus on the field. A connected connection opens the restricted form. When that form does not show the field, the focus goes to **Disconnect**, with the note "Disconnect to change <field>."
For example, `pool limit` finds **Connection: Pool limit = 5 — prod**.
After the fields, the palette lists each relation of the catalogs in memory, and each saved console. A relation opens its table tab, and a console opens or selects its tab. The palette connects nothing, so a connection without a loaded catalog shows only its consoles.

```text
╭─ Commands ───────────────────────────────────────────╮
│ > users                                              │
│ Table: public.users — prod                           │
│ Console: users-report — prod                         │
╰──────────────────────────────────────────────────────╯
```
The window has 64 columns and 12 list rows, and grows to 100 columns and 30 rows on a larger screen. It stays on top.

```text
╭─ Commands ───────────────────────────────────────────╮
│ > conn                                               │
│ Change the connection of the console        Ctrl+W a │
│ Add a connection                                     │
│ Scripts without a connection                         │
╰──────────────────────────────────────────────────────╯
```

## Home screen

The screen appears when no tab is open: after the close of the last tab, and at a start
without a connection, without a tab of the last session, and without a database on the
command line. With a connection, the start opens a console of the first connection.
The explorer gets the focus, so `a`, `n`, `s`, and `Enter` act at once.
The screen takes no text, and the commands of a tab have no effect. `Ctrl+W q` quits.

```text
 EXPLORER               │
 ▸ one  sq              │                          ____   ___  _     _   _
                        │                         / ___| / _ \| |   | \ | |
                        │                         \___ \| | | | |   |  \| |
                        │                          ___) | |_| | |___| |\  |
                        │                         |____/ \__\_\_____|_| \_|
                        │                                   0.7.2
                        │                            No console is open
                        │
                        │                 Ctrl+W h a  Add a connection
                        │                 Ctrl+W h n  Open a console
                        │                 Ctrl+W h s  Scripts without a connection
                        │                   Ctrl+W ,  Open the settings
                        │                     Ctrl+P  Show all commands
                        │                         F1  Show help
                        │                   Ctrl+W q  Quit SQLN
```

Without a connection, the screen shows **No connection yet**, without the **Open a console** row.
With the explorer hidden, the first row is `Ctrl+W b` **Show the explorer**, the status line shows `HOME`,
and `Ctrl+W b` gives the focus to the explorer again. An area too short for the logo shows `SQLN 0.7.2` instead.

## Welcome screen

The screen appears over an editor without text. It keeps no state and captures no keys.
The first typed character removes the screen.

```text
           SQLN 0.7.2
           Write SQL here

                   F5  Run the statement
             Shift+F5  Run the script
           Ctrl+Space  Show suggestions
               Ctrl+P  Show all commands
                   F1  Show help
```

Without a connection, the screen shows **No connection yet** and the path `Ctrl+W h a`.

## Small terminal

The application keeps the state and draws again when the size is enough.

```text
┌─ SQLN ───────────────────────────────────────────────────┐
│ Small terminal: 52 x 14                                  │
│ Minimum size: 80 x 24                                    │
│ Executions and transactions stay active.                 │
└──────────────────────────────────────────────────────────┘
```

## Batch external changes

Each row needs one choice. The saving of the listed files stays paused.

```text
┌─ Scripts changed outside SQLN ───────────────────────────┐
│ investigate-orders         [Reload] [Overwrite]          │
│ monthly-report             [Reload] [Overwrite]          │
│ console-1 (removed)        [Recreate] [Close]            │
│                                                          │
│ [Apply]  [Decide later]                                  │
└──────────────────────────────────────────────────────────┘
```

## Search and replace in the editor

`Ctrl+F` opens the bar. `Tab` moves to the replace field.
The bar keys are in [KEYMAP.md](../KEYMAP.md).

```text
┌─ console-1 ──────────────────────────────────────────────┐
│ Find:       [users            ]  3 of 12                 │
│ Replace:    [people           ]  [Replace] [All]         │
├──────────────────────────────────────────────────────────┤
│ 2 SELECT id FROM users;                                  │
│ 3 SELECT name FROM users;                                │
└──────────────────────────────────────────────────────────┘
```

