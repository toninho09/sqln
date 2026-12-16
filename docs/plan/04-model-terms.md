# 4. Model terms

Use these terms consistently in the architecture design:

| Term | Meaning |
|---|---|
| Connection definition | Access configuration of a source, with identity and scope |
| Physical connection | Active resource used by the driver to reach the database |
| Pool | Manager of the physical connections of a connection definition |
| Console | Working document with editor, execution, and results |
| Execution | Request to run a statement, a selection, or a script |
| Statement | Individual command identified in the editor text |
| Result | Data set or response produced by a statement |
| Global scope | Configuration and documents accessible outside a specific project |
| Local scope | Configuration and documents belonging to the found project |
| Session password | Password kept only in memory during the current run of the application |

Do not confuse a session password with a transaction or a database session.

