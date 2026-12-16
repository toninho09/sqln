# 11. Global and project settings

## Defined

Global settings and project settings exist.

Those scopes cover:

- Connection definitions.
- Consoles and their scripts.
- Configurable preferences of the application.

## Project identification

Look for the `.sqln/` folder in the current directory and the upper directories.
Use the found folder closest to the current directory.

Do not use the presence of `.git/` as a replacement for that rule.

**Defined:** if `.sqln/` is not found, ask whether the user wants to create a project in the current directory.

- If accepted, create `.sqln/` in the current directory.
- If refused, continue only with the global settings.
- Do not create the project folder without confirmation.
- Do not replace that question with a silent choice of the global scope.

**Defined:** offer the option `--project <folder>` to indicate the project on the command line.
That option replaces the search in the upper directories.

**Defined:** also offer `--log <file>`, `--version`, and `--help`.

## Visible connections

Show global and local connections together.

When the names collide, add the origin mark:

```text
analytics
production (local)
production (global)
```

The annotation in the name is needed when a collision exists.
A local connection does not silently replace a global connection with the same name.

Each console references the identity and the scope of the connection, not only its visible name.

## Global path and format

**Defined:** use `~/.config/sqln/` as the default global folder on macOS and Linux.
Respect `XDG_CONFIG_HOME` when it is absolute: use its `sqln/` subfolder. Ignore a relative value.

Use **JSON** for the settings, both global and project.
The SQL console scripts stay in `.sql` files.
Include a `version` field in each JSON file.

## File path resolution

**Defined:** resolve relative paths according to the scope of the connection, not according to the current directory of the terminal.

| Scope | Resolution base |
|---|---|
| Project | Project root, which contains `.sqln/` |
| Global | Global settings folder, respecting `XDG_CONFIG_HOME` |

That rule applies to SQLite files and certificate files.
Absolute paths stay absolute.

**Defined on 2026-10-31:** the rule above applies to a relative path saved in `config.json`.
In the form, a typed SQLite file starts from the current directory, and the connection saves the full path.
A saved and unchanged path keeps its text and the base of the scope, in the test and in use.
The test and the saved connection always open the same file.

Example: `data/app.db` in a project connection points to `<project>/data/app.db`.
The base is not `<project>/.sqln/`.
A global connection keeps its global base even when used inside a project.

## File organization

Use `config.json` as the name of the settings file of each scope.
**Defined:** keep the metadata of each console in a `.json` beside its `.sql`.
Allow versioning those two files.
Keep cursor and scroll in the local state, ignored by Git.

**Defined:** use this organization of the subfolders and of the interface state:

```text
~/.config/sqln/           ← or $XDG_CONFIG_HOME/sqln/
├── config.json
├── consoles/
│   ├── <console-id>.sql
│   └── <console-id>.json
└── workspace.json

<project>/.sqln/
├── config.json
├── consoles/
│   ├── <console-id>.sql
│   └── <console-id>.json
└── workspace.json
```

Separate the data according to its purpose:

| Item | Content |
|---|---|
| Configuration | Preferences, shortcuts, and connection definitions in JSON |
| Consoles | Editor texts in `.sql` files |
| Console metadata | Identity, visible name, connection ID, and selected database or schema |
| Working state | Cursor position, scroll, and other interface data |

The JSON schema is in [docs/ARCHITECTURE.md](../ARCHITECTURE.md).
The name and the content of `workspace.json` do not represent a final contract.

## Project files and Git

**Defined:** allow versioning the project settings and scripts.
Ignore the local interface state in Git.

- Do not ignore the whole `.sqln/` folder by default.
- Separate versionable files from the state specific to the machine or the session.
- Do not add files to Git or create commits automatically.
- Do not save connection passwords in the project configuration.

The scripts can hold sensitive data typed by the user.
The user controls which versionable files enter Git.

**Defined:** create `.sqln/.gitignore` when creating the project, with the local state files.
Do not run Git commands in that creation.

## Preference precedence

**Defined:** apply this precedence:

```text
Application defaults → global configuration → project configuration
```

The project overrides only the values it declares.
The others keep the global values or the application defaults.

Example: if the global uses the conventional mode and the project declares Vim, the interface uses Vim in that project.
That precedence does not change the scope of the connections or the storage of the consoles.

The combination of connections is already defined: show both scopes, without replacement by name.

**Defined levels:** configure the SQL timeout per connection.
Configure the page size and the row cap at the global and project levels.

## Configuration write and reload

**Defined:** when writing `config.json`, take the lock, reread the file, and write atomically.
On an external change of the configuration, ask before reloading.
Do not change active connections because of that reload.

## Invalid configuration

**Defined:** if the load of a JSON configuration fails, report the file and the error position.
Block database connections until the configuration is fixed.
Do not load only the valid scopes as a silent alternative to the failed configuration.
Do not start queries while the configuration error stays unresolved.

**Defined:** the user fixes the file outside the application and uses the **Reload** action.
The messages must not reveal passwords or other secret values.

## Settings dialog

**Defined for the first version:** open **Settings** with `Ctrl+W ,`.
Offer the global or project scope and the keyboard, page size, row cap, and data budget fields.
Show when a value comes from the global scope.
Allow removing a project definition to use the global value.
Write only after **Save**. **Cancel** changes nothing.
Use **Shortcuts** to record, remove, and restore bindings per keyboard mode and scope.
Settings checks conflicts before Save. Direct edits of `preferences.keymap` remain supported.

**Defined for the keyboard mode change:** keep text, cursor, and scroll.
If the change erases a selection or the history, warn before applying it.
That rule also applies to a change through a configuration reload.
The code switches the mode in the editor itself, so the selection and the history continue, and no warning is needed.

## File schema

The JSON schema and the local state list are defined in [docs/ARCHITECTURE.md](../ARCHITECTURE.md).

