# Getting started

This guide takes you from a new installation to your first query, table edit, and export.
Install SQLN first. See [Installation](../README.md#installation).

The screenshots use a small SQLite database and the Astrodark theme.
A virtual terminal captured the running application. The font in your terminal can differ.

## 1. Make a sample database

The examples use three tables. Run these commands if you have the `sqlite3` program:

```sh
sqlite3 store.db "
CREATE TABLE customers(id INTEGER PRIMARY KEY, name TEXT NOT NULL, city TEXT);
CREATE TABLE products(id INTEGER PRIMARY KEY, name TEXT NOT NULL, price REAL NOT NULL);
CREATE TABLE orders(id INTEGER PRIMARY KEY, customer_id INTEGER NOT NULL REFERENCES customers(id),
  product_id INTEGER NOT NULL REFERENCES products(id), quantity INTEGER NOT NULL,
  total REAL NOT NULL, status TEXT NOT NULL);
INSERT INTO customers VALUES(1,'Alex Morgan','London'),(2,'Sam Rivera','Lisbon');
INSERT INTO products VALUES(1,'Keyboard',89),(2,'Desk lamp',45);
INSERT INTO orders VALUES(1001,1,1,2,178,'paid'),(1002,2,2,1,45,'paid'),(1003,2,1,1,89,'pending');
"
```

Your data differs from the data in the screenshots. The steps are the same.

## 2. Start SQLN

```sh
sqln ./store.db
```

SQLN opens a console. The welcome text shows the main keys. It disappears when you type.

![SQLN start screen with the explorer, an empty console, and the main shortcuts](images/home.png)

### Parts of the screen

| Part | Place | What it does |
|---|---|---|
| Tabs | Top row | Consoles, tables, diagrams, and comparisons. `×` closes a tab. `Quit` closes SQLN. |
| Explorer | Left side | Connections, saved consoles, schemas, tables, and views. |
| Button row | Above the editor | **Run statement**, **Run script**, **Stop**, **Auto** (autocommit), **Commit**, **Rollback**. |
| Editor | Middle | The text of the console. |
| Results | Below the editor | One tab for each result, and the **Messages** tab. |
| Status line | Second row from the bottom | Focused panel, connection, transaction state, pool use, memory use, and cursor position. |
| Hint line | Last row | The keys that work now. |

## 3. Move around

`Ctrl+W e` means: press `Ctrl+W`, release it, then press `e`.
A menu shows the second keys. `Esc` cancels it.

![Menu of the Ctrl+W prefix, with the commands of the editor](images/panel-commands.png)

| You want to | Press |
|---|---|
| Move to another panel | `Ctrl+W` then `h`, `j`, `k`, `l`, or an arrow |
| Find any command | `Ctrl+P` |
| Read the built-in help | `F1` |
| Quit | `Ctrl+W q` |

The mouse also works: click to focus, and click a button or a tab.

The command palette finds commands, tables of loaded catalogs, saved consoles, and settings fields.

![Command palette with commands and their shortcuts](images/command-palette.png)

`F1` opens a guide with numbered steps for each task. Type a word to filter it.

![Help guide with topics on the left and numbered steps on the right](images/help.png)

## 4. Open the schema

1. Press `Ctrl+W h` to focus the explorer.
2. Press `Right` on the connection to expand it. SQLN connects at this moment.
3. Move to `main` and press `Right`.

To find a table in a long list, press `/`, type a part of its name, and press `Enter` on the result.

![Explorer filtered by the text `cust`](images/explorer-filter.png)

## 5. Run a query

1. Press `Ctrl+W l` to return to the editor.
2. Type a query:

   ```sql
   SELECT * FROM orders ORDER BY total DESC;
   ```

3. Press `F5`.

The result appears below the editor. A `✓` mark shows the statement that ran.

![Console with a join query and the result grid](images/query-console.png)

Suggestions open while you type. `Tab` accepts one.

![Autocomplete list with the columns of the customers table](images/autocomplete.png)

## 6. Browse a table

1. Press `Ctrl+W h` to focus the explorer.
2. Move to `orders` and press `Enter`.

![Table tab with the rows of the orders table](images/table-browser.png)

3. Press `f` to focus the `WHERE` field.
4. Type `status = 'paid'` and press `Enter`.

![Table tab with a WHERE filter applied](images/table-filter.png)

## 7. Change a value

1. Move to a cell that is not part of the primary key.
2. Press `F2`. The value editor opens.

   ![Value editor of one cell](images/value-editor.png)

3. Change the text and press `F2`. SQLN keeps the change in memory. A `*` marks the changed cell.
4. Move to another row and press `d`. A `-` marks the row for delete.

   ![Table with one changed cell and one row marked for delete](images/pending-edits.png)

5. Press `Ctrl+S` to review the SQL.

   ![Review window with the pending update and delete statements](images/review-changes.png)

6. Press `F2` to apply the changes, or `Esc` to cancel.

## 8. Export the result

Press `e` in a grid. Choose a format and a file, then select **Export**.

![Export window with the format list and the output options](images/export-dialog.png)

## 9. Run without the interface

The same database answers a command from a script or another program:

```sh
sqln ./store.db --execute "SELECT status, count(*) FROM orders GROUP BY status" --output csv
```

![Terminal with the command and its CSV result](images/cli-execute.png)

See [Command line](CLI.md) for the other commands.

## Where to go next

| Topic | Guide |
|---|---|
| Connections to servers, and each field of the form | [Connections](CONNECTIONS.md) |
| Editor, execution, parameters, history, and transactions | [Consoles and execution](CONSOLES.md) |
| Tables, results, edits, export, import, and analysis | [Data](DATA.md) |
| Preferences, themes, shortcuts, and files | [Settings](SETTINGS.md) |
| All keys | [Keyboard reference](KEYMAP.md) |
