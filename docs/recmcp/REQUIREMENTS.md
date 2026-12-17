# recmcp Requirements

**Version:** 0.1.0 (draft)

**Last Updated:** 2026-12-14

recmcp is how a person and their agent use AcornOCI, the container system of the
LevitateOS family. It is an MCP server inside the container. Its tools are for
the agent, and its screens appear in the agent development environment (ADE) the
person already has open: Claude Code, Codex, OpenCode, Antigravity, Grok, Muse
and others. AcornOCI has no web console; recmcp is its interface. recweb, the web
console of EmberOS, LevitateOS and AcornOS, is built on the same parts.

The screens are in [`design/`](design), and how it gets built is in
[`PLAN.md`](PLAN.md). Where either disagrees with this document, this document
wins. Nothing here is built.

"Verified" means seen working on 2026-12-14. Those tests ran the real `recipe` in
the unpacked container image (built 2026-12-13) inside user namespaces laid out
like rootful and rootless engines. **They were not run under Docker or Podman**,
which are not installed on the development computer. "Unproven" means nobody has
seen it work.

## 1. What it is

**REQ-1. A front end, nothing more.** recmcp runs `recipe`, reads its JSON and
shows it. It holds no rule of its own about software. If it needs something
`recipe` cannot do, `recipe` learns it, and the desktop apps and recweb get it
too.

**REQ-2. Two readers, one server.** The agent gets short text. The person gets
screens. Both come from the same operations, so they never disagree.

**REQ-3. No AI inside.** recmcp never calls a model and never starts an agent.
MCP has a way for a server to ask the host's model ("sampling"); recmcp does not
use it. An agent calling recmcp is what it is for.

**REQ-4. Every tool works as plain text.** Many of the hosts below show no
screens today. Nothing can be done only in a screen, and no answer says "see the
screen" without also saying the thing ([TextOnly](design/TextOnly.html)).

**REQ-5. The same pages, parts and words as recweb and the desktop apps.**
Browse, a program's page, Installed, Storage, Sources and the page of a run are
recweb's, from one set of files (section 7).

## 2. What the hosts support

Looked up on 2026-12-14. "Unknown" means no page and no source code found says
it. Claims come from the vendor's own page or source unless the cell says
otherwise. These products change weekly, and nothing below was tried: PLAN
brief 1 asks every host itself.

### Reaching the server

| Host | Local program (stdio) | HTTP and sign-in | How a person adds it |
| --- | --- | --- | --- |
| Claude Code, command line and desktop Code tab | yes ([docs][cc-mcp]); the Code tab reads the same files ([docs][cc-desk]) | yes; OAuth or a header ([docs][cc-mcp]) | `claude mcp add NAME -- CMD` ([docs][cc-mcp]) |
| Claude Desktop, chat | yes, through its configuration file or a bundle ([docs][cc-desk]) | yes, as connectors ([blog][claude-apps]) | `claude_desktop_config.json` |
| Codex: command line, editor, ChatGPT desktop app | yes, one shared configuration ([docs][codex-mcp]) | yes; OAuth, bearer token or headers ([docs][codex-mcp]) | `codex mcp add NAME -- CMD` ([docs][codex-mcp]) |
| OpenCode, terminal and desktop | yes ([docs][oc-mcp]) | yes; OAuth or headers ([docs][oc-mcp]) | `opencode mcp add NAME --global -- CMD` ([docs][oc-mcp]) |
| Antigravity app and `agy` | yes ([docs][ag-mcp]) | yes; OAuth or headers ([docs][ag-mcp]) | `agy mcp add NAME CMD…` ([docs][ag-mcp]) |
| Grok Build, command line | yes ([docs][gk-cli]) | yes; OAuth or headers ([docs][gk-cli]) | `grok mcp add NAME -- CMD` ([docs][gk-cli]) |
| Grok Build, Agents Window | yes ([docs][gk-aw]) | yes; OAuth ([docs][gk-aw]) | `.cursor/mcp.json` ([docs][gk-aw]) |
| Muse Code | yes ([docs][mu-ext]) | yes; OAuth 2.1 or headers ([docs][mu-ext]) | `mcp_servers` in its settings file ([docs][mu-ext]); `muse mcp add` exists ([changes][mu-cl]), its form unknown |
| Dots | **unknown** | **unknown** | **unknown**; not in the first version (section 10) |
| VS Code, Cursor, Goose | not looked up; here as hosts that show screens | not looked up | not looked up |

### Screens and questions

| Host | `ui://` screens | What a view may do there | Asks before a tool runs | Shows a server's own question (elicitation) |
| --- | --- | --- | --- | --- |
| Claude Code, command line | no: pages are "for a host application to render" ([docs][cc-mcp]) | nothing | yes, by default ([docs][cc-mcp]) | form and link ([docs][cc-mcp]) |
| Claude Code, desktop Code tab | yes, seen on 14 December 2026 with 2.1.345 ([HOSTS](HOSTS.md)) | nothing from the container: the app refused every call of the page. The page has the result of the agent's own call | always for a tool marked `anthropic/requiresUserInteraction` ([docs][cc-modes]), seen in auto mode ([HOSTS](HOSTS.md)) | **no, though it says it can**: it declines by itself, in 24 ms |
| Claude Desktop, chat | yes ([blog][claude-apps], [matrix][matrix]) | unknown in detail | unknown | unknown |
| Codex, command line | no drawing code found ([source][codex-src]) | nothing | by setting: `auto`, `prompt`, `writes`, `approve` ([docs][codex-mcp]) | yes ([source][codex-src]) |
| Codex in the ChatGPT desktop app | partly: OpenAI's page speaks of widgets from servers "configured directly in Codex Desktop" ([docs][codex-ui]), but the switch `enable_mcp_apps` is "under development" and off in the open source ([source][codex-flag]) | unknown | as above | unknown; the engine passes it on ([source][codex-src]) |
| OpenCode, desktop | yes, behind the switch `mcp_apps` ([source][oc-flag]); not for tools called from its Code Mode, which is the default ([change][oc-pr], [docs][oc-mcp]) | call this server's tools, with the same permission as the agent's call ([source][oc-app]). No message to the agent, no full screen ([change][oc-pr]) | **no: the base policy allows everything** ([docs][oc-perm]) | form and link ([docs][oc-mcp]) |
| OpenCode, terminal | no, text only ([change][oc-pr]) | nothing | no, as above | yes ([docs][oc-mcp]) |
| Antigravity app | yes: in the chat, side panel and full page ([docs][ag-apps]) | call tools, 4 at a time; message the agent in a chat; no stored data; 800 px high at most in the chat ([docs][ag-apps]) | yes, by default ([docs][ag-mcp]) | unknown |
| Antigravity `agy` | no. **It also shows the agent the tools meant only for views** ([docs][ag-apps]) | nothing | yes, by default ([docs][ag-mcp]) | unknown |
| Grok Build, Agents Window | yes ([docs][gk-aw]) | unknown in detail | yes, by default ([docs][gk-aw]) | yes ([docs][gk-aw]) |
| Grok Build, command line | unknown | unknown | unknown | unknown |
| Muse Code | unknown: no mention in its [extending][mu-ext] page or [changes][mu-cl] | unknown | a tool marked read-only runs without a prompt ([docs][mu-ext]), others ask | unknown |
| Dots | unknown | unknown | unknown | unknown |
| VS Code, Cursor, Goose | yes ([VS Code][vsc], [Cursor][cursor], [matrix][matrix]) | unknown in detail | unknown | unknown |

Time a tool call may take: Codex 60 seconds ([docs][codex-mcp]), Antigravity 3
minutes ([docs][ag-mcp]), Grok Build 6000 seconds ([docs][gk-cli]).

### What follows from the table

- Every named host except Dots, of which nothing is known, starts a local
  program. That is the widest way in, so it is the first one built.
- Screens are certain in Antigravity's app, Grok's Agents Window and, behind a
  switch, OpenCode's desktop app. Codex is working on them. For Claude Code's
  Code tab there are only hints. The text must be good enough alone.
- No single question works everywhere. A server's own question is known to work
  in Claude Code, Codex, OpenCode and Grok; the host's own prompt covers
  Antigravity and Muse. Section 6 uses both.
- Tools marked "only for views" reach the agent anyway in `agy`, and in OpenCode
  while its switch is off. They must be safe in the agent's hands.
- No tool call may take longer than 45 seconds.

### The two documents recmcp follows

- **MCP [2026-07-28][mcp]**, and beside it 2025-11-25 and 2025-06-18, because
  hosts are still changing over. The new one keeps no session: each request says
  who asks and what they support, and a question to the person is an answer
  ("input required") that the host sends back filled in.
- **MCP Apps [2026-01-26][apps]**. A view is one HTML document in a closed
  frame. It may not fetch anything. It can only speak to its host, which may
  pass on calls of this server's tools. The host *may* ask the person before
  such a call but need not, and the server cannot tell a view's call from the
  agent's. The document's own scripts and styles must be inside it.

## 3. How it runs

**REQ-6. Inside the container, over standard input and output.** The host starts
`docker exec -i acornoci recmcp` (or `podman exec`). No port is opened, nothing is
installed on the person's computer, and there is no sign-in of its own: whoever
may use the engine may use the container already.

| Way | Verdict |
| --- | --- |
| **`exec -i` into a container that keeps running** | **Chosen.** Software, files and runs stay; several hosts can be connected at once |
| `run -i --rm IMAGE recmcp` | For trying it out. Each connection is a new container, and everything in it is gone afterwards. Offered as such, in one line |
| A server on the person's computer that manages containers | No. It needs the engine's socket, which is as good as root on that computer, and a program to install there |
| HTTP | Later (REQ-9) |

**REQ-7. Added in one step.** One line makes the container and adds it. For
Claude Code:

```bash
docker run -d --init --restart unless-stopped --name acornoci --hostname acornoci -v acornoci-home:/var/home/acorn ghcr.io/levitateos/acornoci sleep infinity && claude mcp add --scope user acornoci -- docker exec -i acornoci recmcp
```

The other hosts differ only after the `&&` (PLAN 3.7). `--init` cleans up after
runs whose starter is gone. Software and files live in the volume, so a newer
image is a new container on the same volume. Run with Podman without root; not yet
with Docker.

**REQ-8. One server per container.** A person with three containers adds three
entries, `acornoci`, `api`, `scratch`, and their agent sees which is which: recmcp
names its container, by its host name, in every answer and on every screen. Nothing manages several
containers from one place.

**REQ-9. HTTP is a later step, and has a reason to wait.** It is needed when the
host cannot start a program next to the container: cloud agents, and containers
on a service such as Railway. It then needs TLS, a token and a check of the
`Origin`. A container on another computer does not need it:
`ssh host docker exec -i acornoci recmcp` works with the sign-in the person has.

**REQ-10. Work outlives the connection.** Closing the host, or a host that
restarts recmcp, does not stop an install. The next connection finds the run
from its first line. This is recweb's REQ-12 with the same code.

## 4. What the agent gets

**REQ-11. Sixteen tools.** An agent reads all of them in every conversation, so
the list stays short. Anything rarer goes through `run_command`. Full inputs and
outputs are in PLAN 3.2.

| Tool | What it does | Changes? | Who confirms |
| --- | --- | --- | --- |
| `show` | Shows the person a page: overview, browse, a program, installed, a run, storage, sources, files, processes, new image | no | nobody |
| `container` | Facts: what this is, storage, sources, or processes | no | nobody |
| `find_recipes` | Searches recipes by words, category and kind | no | nobody |
| `read_recipe` | One recipe: what it does, what it may use, what it newly asks for; its source on request | no | nobody |
| `installed` | What is installed, what has an update, what each update newly asks for | no | nobody |
| `run_status` | One run's progress and result, or the list of runs; can wait for news | no | nobody |
| `read_file` | A file or a folder's list | no | nobody |
| `containerfile` | The text of a Containerfile that rebuilds what is installed here | no | nobody |
| `install` | Installs programs | yes | **the person** |
| `update` | Updates the named programs, or all that ask for nothing new | yes | **the person** |
| `remove` | Removes programs | yes, destructive | **the person** |
| `change_sources` | Adds, removes or refreshes a source | yes | **the person**; refreshing: nobody |
| `clean_up` | Deletes downloads, build leftovers or old logs | yes | the host's prompt; for one program **the person**, because its recipe's own cleanup runs |
| `run_command` | Runs a command in the container | yes, destructive | **the person**, once or for one hour |
| `write_file` | Writes a text file | yes, destructive | as `run_command` |
| `stop_run` | Stops a run | yes | nobody: stopping is always allowed |

**REQ-12. Quick answers.** A tool that starts work answers at once with a run
number and what happens next. `run_status` waits up to 45 seconds for news. An
install that takes ten minutes works in every host.

**REQ-13. Short answers.** `recipe list --json` alone is 124 KB. An answer to the
agent is at most 12 KB of text, says how much was left out, and how to get it.

**REQ-14. Only what makes sense here.** The image lists 75 recipes, and most are
parts of a desktop, hardware support or graphical apps. 23 are tools or libraries
that Recipe says run here, two of them (`go`, `gxx`) only with Ginux.
`find_recipes` and Browse show those; "Show all" shows the rest with Recipe's own
reason why not. The kinds are Recipe's data, not a list in recmcp.
**This catalog is the weak point:** no database, no web server, no Node.js.
*Needs:* recipes.

**REQ-15. Refusals with a way on.** Every failure says what stopped, what is
unchanged, and what to do next, in Recipe's own words where it has any.

## 5. What the person sees

**REQ-16. One document with pages, not many widgets.** `ui://recmcp/app` holds
every page. `show` opens the page that was asked for, and from there the person
can go anywhere, in the chat or in a side panel.

**REQ-17. The chat is not filled with frames.** Only `show`, `install`, `update`
and `remove` draw something. Reading tools and commands answer in text only, or a
conversation with forty commands would have forty frames.

| Page | Shows | Drawing |
| --- | --- | --- |
| Overview | What this container is, what needs attention, what runs | [Main](design/Main.html) |
| Browse | Search, categories, what is installed | [Browse](design/Browse.html) |
| A program | What it does, what its recipe may use, what is new, its source | [Program](design/Program.html), [AsksMore](design/AsksMore.html) |
| Installed | Versions, updates, "Update all" | [Installed](design/Installed.html) |
| A run | Steps, progress, Stop, output, result | [Running](design/Running.html), [Failed](design/Failed.html) |
| Storage | What takes space, what can go | [Storage](design/Storage.html) |
| Sources | Where recipes come from | [Sources](design/Sources.html) |
| Files | Folders and text files, read only | [Files](design/Files.html) |
| Processes | What runs in the container, and the agent's commands | [Processes](design/Processes.html) |
| New image | The Containerfile, and the commands to build it | [NewImage](design/NewImage.html) |

**REQ-18. No terminal page.** Hosts have one, and `docker exec -it acornoci sh`
works in it. A shell inside a view would let a person's keys and an agent's
commands meet in one place.

**REQ-19. Fits its host.** Works from 320 pixels wide, inside 800 pixels of
height, by keyboard and with a screen reader. Light or dark follows the host. The
colours are AcornOS's, the letters are the host's, because a view may not bring
its own fonts. No state is told by colour alone.

**REQ-20. The agent knows what the person did.** When a person installs something
from a page, the view tells the agent in one fixed sentence, where the host
allows it. Nothing a recipe wrote goes into that sentence.

## 6. Safety

Who is who: the agent is the caller and may have been misled by something it
read. Recipes, upstream text, files and command output are written by strangers.
A view is our own code, but it shows strangers' text and the server cannot tell
its calls from the agent's.

**REQ-21. recmcp does not run as root.** `docker exec` gives it root. The first
thing it does is become the ordinary account `acorn` (uid 1000), for good, and
everything it starts is that account too. Software goes into that account's own
store, and every command in the container finds it on its path. Nothing in section
4 needs root.
*Verified* with the real `recipe` as an ordinary account, under a rootless id
map: install, remove, upstream versions, storage, history, sources with a folder
of one's own.
*Why not for the whole system (`recipe --system`):* it **fails under a rootless
id map** ("Invalid argument"), has no storage page or upstream check, would be
lost with the container, and needs root.

**REQ-22. The person's yes comes from the host, never from a page or the agent.**
Before a change that needs one, recmcp asks through the host's own question
(elicitation). The host draws it, says which server asks, and neither the agent
nor a view can fill it in. One question covers one call, with every program it
names. See [Question](design/Question.html) and [Command](design/Command.html).

**REQ-23. The question holds facts, not stories.** Names, versions, the source,
sizes, hosts the recipe may reach, what is newly asked for, and the exact command.
A recipe's own description is not in it: that would let a recipe argue for
itself.

**REQ-24. A yes fits only what was asked.** It is bound to the tool, the programs
and the exact text of their recipes, works once, and ends after ten minutes. If a
recipe changed in between, recmcp asks again.

**REQ-25. Where the host cannot show a question:**
- A change the agent asks for depends on the host's own prompt. Its result says
  so. `recmcp --strict` refuses instead.
- A host may say that it shows questions and decline them itself. A no that comes
  in less than a second is reported as "most likely never shown", and stays a no.
  For such a host recmcp is added with `--host-asks`: it asks nothing itself, and
  marks every tool that can need a yes, so that Claude Code asks the person before
  each of them, in auto mode too. Nobody but the person who adds recmcp can set it.
- A change from a page that would need a question is refused, always: the host
  need not have asked anybody ([AskAgent](design/AskAgent.html)).
  The page then hands a fixed sentence to the agent ("Install ripgrep in
  acornoci"), and the agent's call meets the host's prompt. Where that is not
  possible either, the page shows the sentence to copy.

**REQ-26. A command is as strong as everything else.** Whoever may run commands
as `acorn` can also run `recipe install`. The question for `run_command` therefore
offers "this one" and "every command for one hour", and the second says that this
includes installing and removing software. The hour belongs to a pass that only
this conversation's agent was given, not to the connection: a host may send
several conversations through one.

**REQ-27. Strangers' text stays text.** Pages show it as plain characters, never
as HTML. Escape codes, hidden characters and direction marks are removed.
Towards the agent it is marked as coming from a recipe or a command, and cut at a
stated length. A link opens only after the host shows its address.

**REQ-28. No secrets on the way.** recmcp starts with a small environment; the
container's other variables reach neither answers nor the agent's commands unless
the person names them at the start (`--pass-env NAME`). It never asks for a
password: MCP forbids it in a form.

**REQ-29. What this does not protect.** An agent with a shell on the person's
computer can run `docker exec` itself and pass all of this. The container is the
real wall: no folder of the computer, no engine socket and no extra rights are in
the line of REQ-7. A person who mounts a project folder lets the agent change
that folder, and the website says so next to the option. The container has
network access, which Recipe needs.

## 7. recweb and recmcp

"recweb needs recmcp" can mean two things. They differ in who depends on whom:

| | A. recweb is built on recmcp | B. recweb also offers an MCP address |
| --- | --- | --- |
| What it is | The operations, runs and screens live in recmcp. recweb adds the browser's part: HTTPS, sign-in, administrator access, server pages | recweb stays as it is and answers MCP on port 9090 for agents |
| Screens | One set | Two, one in recweb and one in recmcp |
| New surface on the network | None | An agent's way in on the server's port, with tokens |
| Administrator access | Unchanged | The password cannot be asked through MCP. Agents could change nothing for the server, or would need standing rights |

**REQ-30. Recommended: A, and agents reach a server through SSH.** recweb uses
recmcp as a library. As a result `recweb mcp` costs a few lines, and
`ssh basalt recweb mcp` gives an agent the same tools on EmberOS with SSH as the
sign-in. So both readings are met, without B's open port.

**REQ-31. recmcp knows the system where it runs.** On LevitateOS, EmberOS
and AcornOS an install built with its `system` feature reads the two roots,
releases, software, services, logs, disks and network, and changes the
person's own software after a question. AcornOCI's build leaves that feature
out: its recmcp stays the container's program. The two roots, recab,
recupdate and recweb are not in AcornOCI.

**REQ-32. A change to the system needs the person's grant.** A person gives an
agent's account a level: `look` is always there, `prepare` and `change` are
given with `sudo recmcp allow prepare` or `sudo recmcp allow change` (8 hours
unless the person says otherwise), `allow` lists it and `allow none` takes it
back. A root-owned helper, started through a sudo or doas rule for that
account, enforces the fixed list of operations; it reads the grant right
before each operation and knows no arbitrary command lines. A change to the
running system also asks the person in the chat where one can be asked, and
the answer names the command where nobody is there. No password passes
through a host or an agent. A one-root installation has no `prepare`, because
a change there touches the running system. AcornOCI has no grant.

**REQ-33. One list of runs.** On a system, what an agent started through
recmcp is visible through recweb in the browser, and the other way round.
recweb uses recmcp's operations and pages as a library, so its own separate
`recweb mcp` is gone (it was never released). In recweb a click by the
signed-in person stays enough; there, the browser is the person, and recweb's
administrator access stays as it is.

## 8. What is missing elsewhere

Work for Recipe and for the image, not a reason to bring in another tool.

**Recipe**, built on 2026-12-14 (Recipe `d8a59fc`)

| What was missing | Now | Needed for |
| --- | --- | --- |
| A way to say "only if the recipe and the files it reads are still these" | `--approve NAME=DIGEST`, with `approval` of `recipe info --json` | REQ-24, completely |
| `recipe list --json` gave no hint that this account cannot use Ginux; `go` then failed at the start | `account_reason`, and `runs_in` | REQ-14 |
| `recipe info --json` without `schema_version`, and not whether the recipe runs on the host or in Ginux | both there | Program page |
| `recipe install` for one's own store with several names | `recipe install A B`, each with its own outcome | one run per question |
| `recipe --system` under a rootless id map | **still not possible**: no id can be shown to be free there. The error says so, and that an ordinary account can install for itself | Containerfiles that install for the whole system |

**The image**

| Missing | Seen | Change |
| --- | --- | --- |
| 1.3 of 1.4 GB is Recipe's compiler image. Four of 75 recipes need it, and none can use it in a container so far | verified by reading all recipes | Left out in the builder since 2026-12-14. Recipe downloads it on first use when it is not there; the one the image names, 39aa16d2, is published |
| No ordinary account | verified | `acorn`, uid 1000, home `/var/home/acorn` |
| `docker exec acornoci rg` does not find what Recipe installed: the path is set only for login shells | verified | Add the account's programs at the end of the image's `PATH` |
| recmcp | | Add it |
| `recupdate`, `recboot`, `recguest`, wallpapers and keyboard maps are still inside | verified | Remove them |
| `effects.rhai` rebuilds caches of desktop programs, in Ginux, after every `--system` change, and that fails in a container: the change is written but ends with exit 1 | verified; without the file the same install ends well | Remove it |

**Unproven, all of it:** Ginux inside a container, and so `go`, `gxx`,
`antigravity` and `desktop-runtime`. The first version offers none of them and
says why.

## 9. Not in recmcp

- No AI of any kind, and no request to the host's model.
- No management of containers: starting, stopping and building belong to the
  engine. recmcp writes the Containerfile and shows the commands.
- No other package manager, app store or sandbox.
- No two roots, `recab`, `recupdate` or recweb on AcornOCI. A newer AcornOCI is a
  newer image.
- No graphical programs: a container has no screen.
- No port and no web page of its own in the first version.

## 10. Decided by the owner, 2026-12-14

1. **Dots is not in the first version.** Which product is meant is not settled;
   the likeliest is OpenAI's always-on cloud agent, shown in September 2026
   ([article][dots]). A cloud agent cannot start a container on the person's
   computer, so it needs the HTTP step (REQ-9), which comes right after.
2. **The image leaves out the 1.3 GB compiler image.** The image is then about
   140 MB. Building `go` or C++ programs in the container waits until Ginux is
   proven there.
3. **Every install asks.** Each call asks once, with all its programs together.
   There is no choice that covers later installs. Looked at again when people
   have used it.

[mcp]: https://modelcontextprotocol.io/specification/2026-07-28/changelog
[apps]: https://github.com/modelcontextprotocol/ext-apps/blob/main/specification/2026-01-26/apps.mdx
[matrix]: https://modelcontextprotocol.io/extensions/client-matrix
[cc-mcp]: https://code.claude.com/docs/en/mcp
[cc-modes]: https://code.claude.com/docs/en/permission-modes
[cc-desk]: https://code.claude.com/docs/en/desktop
[claude-apps]: https://claude.com/blog/interactive-tools-in-claude
[codex-mcp]: https://learn.chatgpt.com/docs/extend/mcp
[codex-ui]: https://developers.openai.com/plugins/build/chatgpt-ui.md
[codex-src]: https://github.com/openai/codex/tree/main/codex-rs/codex-mcp/src
[codex-flag]: https://github.com/openai/codex/blob/main/codex-rs/features/src/lib.rs
[oc-mcp]: https://opencode.ai/docs/mcp-servers/
[oc-perm]: https://opencode.ai/docs/permissions/
[oc-flag]: https://github.com/anomalyco/opencode/blob/246406ac/packages/schema/src/config/flag.ts
[oc-app]: https://github.com/anomalyco/opencode/blob/246406ac/packages/protocol/src/groups/mcp.ts
[oc-pr]: https://github.com/anomalyco/opencode/pull/68890
[ag-mcp]: https://antigravity.google/docs/mcp
[ag-apps]: https://antigravity.google/docs/mcp-apps
[gk-cli]: https://docs.grok.com/build/features/mcp-servers
[gk-aw]: https://docs.grok.com/build/agents-window/mcp
[mu-ext]: https://dev.meta.ai/docs/muse-code/extending
[mu-cl]: https://dev.meta.ai/docs/muse-code/changelog
[vsc]: https://code.visualstudio.com/blogs/2026/01/26/mcp-apps-support
[cursor]: https://cursor.com/changelog/2-6
[dots]: https://techcrunch.com/2026/09/29/openai-launches-dots-its-bubbly-agentic-avatar/
