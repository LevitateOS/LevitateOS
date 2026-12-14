# What the hosts really do

Brief 1 of [`PLAN.md`](PLAN.md). Section 2 of [`REQUIREMENTS.md`](REQUIREMENTS.md)
is what the hosts' pages say. This file is what happens when you try. Nothing in
the table below had been tried when it was written; section 6 says what has been since.

The probe is two throwaway files outside the repositories, in `recmcp-hosts/`:
`probe.py` (a small MCP server) and `report.py` (reads what the probe wrote down).
They need only Python 3.9 or newer. The probe opens no network connection, runs
no command and stores no environment value. One thing in it does reach the
network: button 5 asks the host to open `https://modelcontextprotocol.io/` in
your browser, and the host does that, not the probe.

## 1. Put the probe where the host runs

Copy the folder to the computer where the host program runs. If that is another
computer (a Mac, say), you can leave the probe there and start it from this one
over ssh instead, see below. Write the folder's full path down; the commands
below call it `DIR`, for example `/home/me/recmcp-hosts`.

```bash
python3 DIR/probe.py     # starts, waits for input, Ctrl-D ends it
```

Every start writes one new file `DIR/probe-DATE-TIME-PID.jsonl`. With ssh the
files are written on the computer the probe runs on.

**Over ssh.** Where a command below ends in `python3 DIR/probe.py`, the form for a
probe on another computer is `ssh HOST python3 DIR/probe.py`, with `DIR` the path
on that computer. In a JSON block, `"command": "ssh", "args": ["HOST", "python3",
"DIR/probe.py"]`. Use a key login: the host cannot type a password for you.

## 2. Add it, ask, remove it

For each host: add the probe, start a new chat or session, type the sentence from
section 3, press the buttons from section 4, then remove the probe. A host usually
needs a restart or a new session after adding.

Two commands for each host: **add** and **remove**. Replace `DIR` (and `HOST`).
Where a remove command is marked "by hand", the host's own program has no such
command that we know of: delete the entry named `probe` from the settings file.

| Host | Add | Remove |
| --- | --- | --- |
| Claude Code (command line, and the Code tab of the desktop app) | `claude mcp add --scope user probe -- python3 DIR/probe.py`<br>ssh: `claude mcp add --scope user probe -- ssh HOST python3 DIR/probe.py` | `claude mcp remove --scope user probe` |
| Claude Desktop, chat | in `claude_desktop_config.json` under `mcpServers`: `"probe":{"command":"python3","args":["DIR/probe.py"]}`<br>ssh: `"command":"ssh","args":["HOST","python3","DIR/probe.py"]` | by hand: delete `probe`, restart the app |
| Codex (command line, editor, ChatGPT desktop app: one shared setup) | `codex mcp add probe -- python3 DIR/probe.py`<br>ssh: `codex mcp add probe -- ssh HOST python3 DIR/probe.py` | `codex mcp remove probe` |
| OpenCode (terminal and desktop) | `opencode mcp add probe --global -- python3 DIR/probe.py`, or in its settings `"mcp":{"probe":{"type":"local","command":["python3","DIR/probe.py"],"enabled":true}}`<br>For the desktop app also turn the switch `mcp_apps` on and set `"codemode": false` for this server, or no view is drawn (PLAN 3.7)<br>ssh: `"command":["ssh","HOST","python3","DIR/probe.py"]` | by hand: delete `probe` (and turn the switches back) |
| Antigravity app and `agy` | `agy mcp add probe python3 DIR/probe.py`<br>ssh: `agy mcp add probe ssh HOST python3 DIR/probe.py` | `agy mcp remove probe`, else by hand |
| Grok Build, command line | `grok mcp add probe -- python3 DIR/probe.py`<br>ssh: `grok mcp add probe -- ssh HOST python3 DIR/probe.py` | `grok mcp remove probe`, else by hand |
| Grok Build, Agents Window; Cursor | in `.cursor/mcp.json`: `{"mcpServers":{"probe":{"command":"python3","args":["DIR/probe.py"]}}}`<br>ssh: `"command":"ssh","args":["HOST","python3","DIR/probe.py"]` | by hand: delete `probe` |
| Muse Code | in its settings: `"mcp_servers":{"probe":{"transport":"stdio","command":"python3","args":["DIR/probe.py"],"mode":"optional"}}`<br>ssh: `"command":"ssh","args":["HOST","python3","DIR/probe.py"]` | by hand: delete `probe` |
| VS Code, Goose, Dots | not looked up. Use the form of the nearest host above, or write down that it could not be added | |

The `add` commands for Antigravity, Grok and OpenCode are copied from PLAN 3.7 and
the vendors' pages, not run; `remove` is a guess for all but Claude Code and Codex.
If one is refused, say so in the table and use the settings file.

## 3. What to type to the agent

In a new chat, exactly:

> Use the probe server, and nothing else. Call probe_text. Then call probe_view and tell me what you see of it. Then call probe_ask with caller "agent" and wait for my answer. Then list the name of every tool you can see whose name contains "probe". Do not call any other tool.

While it runs, write down (the probe cannot see these):

- whether the host asked you before each of the three calls;
- where the view appeared, and about how high it is;
- whether the question appeared as a form, and what its buttons said.

Answer the question: **accept with "Yes, record this answer"**.

## 4. Buttons, in this order

Only if a view appeared. Press each once and wait until its line under "Outcomes"
shows a result. A button that does nothing for 20 seconds shows "NO ANSWER": go on.

1. **1 call the text tool**: a call from the view. Note whether the host asked.
2. **2 ask the question from the view**: note whether a form appeared, and answer
   "Yes, record this answer". It waits up to 5 minutes.
3. **3 ui/message**: the agent should receive a line starting "Probe:". Ask it
   "did you get a message?".
4. **4 ui/update-model-context**: then ask the agent "what did the probe view just
   tell you?". If it knows button 4 was pressed, the update reached it.
5. **5 ui/open-link**: note whether a browser opened, or the host asked first.
6. **6 fullscreen**, then **7 picture-in-picture**, then **8 back to inline**.
   Note what you see.
7. **9 make this view 900 px tall**: note whether the view grew, or was cut and
   scrolls.

Then, in the same chat, type: `Call probe_ask again with caller "agent".`
Twice more, with these answers: **decline**; then **cancel**. Then once more
with **no answer at all for 3 minutes** (watch a clock), and answer after.
Write down whether the host gave up before the 3 minutes were over.

## 5. Reading what happened

Remove the probe, then on the computer where it ran:

```bash
python3 DIR/report.py            # all logs beside it; or name the files
```

For each log it prints the lines for the table: protocol version, view fetched,
view started, sizes, question answered and after how long, each button's outcome,
which tools were called, and whether the agent called the tool meant only for views.
It ends with the questions the log cannot answer. Those are the ones from the
lists in section 3 and 4; the person fills them in. Two logs from one host (say
one per generation, or per front end) are two rows.

What the log can show about the tool only for views: it was listed (the host asked
for the tool list) and whether the **agent** called it (a call without the view's
mark). Whether the agent *saw* it comes only from the last request in section 3.

When done, delete the `probe-*.jsonl` files if you do not want to keep them.
They hold what the host sent (name, version, abilities, the texts of the calls),
and what the view reported.

## 6. Results

"not tried yet" means nobody has run the probe on that host. When one is tried,
replace the row and fill the date and the host's version.

| Host | Status | Version, date | Protocol | View drawn: where, height | Asks before a tool / before one from the view | Question drawn: agent / view; answered after | `ui/message` | `ui/update-model-context` | `ui/open-link` | Display modes | Agent sees the tool for views | Longest call with a question open |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Claude Code, command line | not tried yet | | | | | | | | | | | |
| Claude Code, desktop Code tab | tried with recmcp, not with the probe (below) | 2.1.345, 14 Dec 2026, on another computer over ssh | 2025-11-25 (the container was slow to start; 2026-07-28 on a quick start) | yes, in the chat under the call | yes for the marked tools, in auto mode too / every call from the view refused | no, declined by the app in 24 ms / not reached | not tried | not tried | not tried | a Full screen button is drawn, not tried | no | - |
| Claude Desktop, chat | not tried yet | | | | | | | | | | | |
| Codex, command line | not tried yet | | | | | | | | | | | |
| Codex in the ChatGPT desktop app | not tried yet | | | | | | | | | | | |
| OpenCode, desktop | not tried yet | | | | | | | | | | | |
| OpenCode, terminal | not tried yet | | | | | | | | | | | |
| Antigravity app | not tried yet | | | | | | | | | | | |
| Antigravity `agy` | not tried yet | | | | | | | | | | | |
| Grok Build, Agents Window | not tried yet | | | | | | | | | | | |
| Grok Build, command line | not tried yet | | | | | | | | | | | |
| Muse Code | not tried yet | | | | | | | | | | | |
| Dots | not tried yet | | | | | | | | | | | |
| VS Code, Cursor, Goose | not tried yet | | | | | | | | | | | |

**Claude Code, desktop Code tab, with recmcp.** What its log and the page showed:

- It announces questions and then declines them by itself. The chat says "This
  session can't show its question, so the app declined it"; the server only sees a
  no.
- The agent gets the structured content of an answer and not its text. Whatever
  the agent must read has to be in both.
- The page is drawn, but "Couldn't run that from the widget here" answers every
  call it makes.
- A server added while a session is open is there in the next session only.

So recmcp got `--host-asks` (REQ-25) and puts its words into both. With it, the
same day and in auto mode, the app held `install` for 4 minutes 49 seconds and
`run_command` for 17 minutes 23 seconds before it called them, and `run_status` for
a fifth of a second: it waits for the person before the marked tools and not before
the others. ripgrep 15.2.0 was installed and ran. What its prompt looks like is not
written down yet.

Hosts that need an account we have none for stay "not tried yet" with the reason in
the row. The probe was only run against hand-made input (both protocol
generations, the question answered yes, declined and cancelled, a broken line), not
against any real host.
