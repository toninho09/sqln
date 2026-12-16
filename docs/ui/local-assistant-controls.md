# Local assistant controls

The palette offers **Agent sessions: allow or revoke access**, **Review agent changes**, **Stop all agent tasks**, and per-console direct editing.
In an agent tab, it also offers the session dialog of that tab and the task list of that session.
The MCP row stays above the status line while an access request or an edit proposal waits, or an agent task runs.
It does not capture editor input, and typing or temporary status messages do not clear it.

```text
 MCP  1 access request · 2 edit proposals  F8: sessions             [Review]
 MCP  1 task running                                       [Stop]
```

- The row shows counts with text, the effective shortcut, **Review**, and **Stop** while a task runs.
- A narrow row drops the shortcut first, then uses short counts such as `1 access · 2 edits`.
- **Review** opens the oldest access request, then the oldest proposal. The row never decides access.

A card at the bottom right of the main area, above the MCP row, shows the most urgent agent item.
The card does not take the focus or capture typing, and the editor text stays visible. One card shows at a time, in this order:

| Card | Text | Buttons |
|---|---|---|
| `MCP access request` | `client asks for access to SQLN.` A new request also rings the terminal bell once | **Review**, **Later** |
| `Edit proposal` | `client edits console-1: +2 −1 lines.` | **Review**, **Later** |
| `Agent task running` | `client: Query 3f2a9c1e · 12s`, after 3 seconds of work, so a short query shows no card | **Stop**, **Hide** |

```text
 ╭ MCP access request ───────────────────────────────╮
 │ claude-code asks for access to SQLN.              │
 │ F8: sessions                    [Review]  [Later] │
 ╰───────────────────────────────────────────────────╯
```

- The border and title use the warning color. The title is a text label for terminals without colors.
- **Review** opens the access request or the proposal of the card. **Stop** cancels the task of the card only.
- **Later** and **Hide** hide that item's card; the MCP row keeps the item. The next item's card then shows.
- A new item shows a card again, with its place, such as `(2 of 2)`. A remembered client shows no card and does not ring.
- An area narrower than 36 columns or lower than 6 rows shows the MCP row only.

The access request shows the client, `(reported, not verified)`, the short session identifier, and the request age.
Its options are **Reject**, **Allow**, **Allow all**, and **Full access**. Reject has the initial focus, and `Esc` selects it.
After a decision, the next request opens, with `(1 of N)` in the title while more remain.
The session list shows `Waiting for you`, the option of an allowed session, and `Rejected`, with the running tasks.
It also lists clients with remembered access and no live session, as `client  remembered  option`. Select one to **Forget** it.

A risky write of a session with **Full access** opens the run confirmation of a user run.
Its text starts with `MCP client asks to run this SQL.` **Cancel** has the initial focus.

An edit proposal opens as an [inline review](inline-review.md) in its console. The tab of a console with a pending proposal starts with `± `.

