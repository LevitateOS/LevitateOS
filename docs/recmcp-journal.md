# The system log for agents: journald through recmcp

Status: **built, 2026-12-29 (recmcp 0.10.0, `distro/builder` `persistent_journal` rate limit).** Local checks and read-only MCP checks on systemd 257 passed; the mutating LevitateOS 1.3 VM tests on `infra` are pending because `levitate-vm` was held by the `recsecret` overlay. AcornOS OpenRC runtime, EmberOS runtime, BLOODLOSS `mcp`, and the next image build have not run yet. The owner's wish: journald, "but then for something that is purely for agents
to read and manage", as capabilities of recmcp and not as a new program. journald itself stays: systemd and every service
write to it. This is about what an agent gets to see of it and may do with it.

## 1. In short

1. **An agent first gets a summary, not lines:** each kind of message once, with how often, since when and from whom.
2. **It can ask the question it really has:** "what is new since my change?"
3. **It can manage the log:** how much is kept, and how much one program may write.
4. **It is told** when a program floods the log or says something new and serious.
5. A person's screen changes nothing. The web console may use the same answers later.

## 2. Why: one real computer

Measured on `infra` (LevitateOS 1.3) on 2026-12-29, about 25 hours after its last start:

| Fact | Number |
| --- | --- |
| Lines since the start | 1,028,078 |
| Written by one program (`obexd`, Bluetooth file sharing) | 691,256, two thirds. "obex_server_init failed" alone: 345,613 |
| Lines with importance 0 to 4 | 639,826 |
| Different messages among those, when numbers are ignored | **424** |
| How far the log goes back | 24 hours: its limit of 500 MB was full, so everything older was deleted |
| Restarts of the login prompt on a serial port that is not there | over 9,000, one every 10 seconds, still going on |

Today an agent gets at most 200 lines, and at most 8,000 bytes of them. At the time of the flood those would have been the
same line, over and over. It would not see that this is a flood, that it pushed older days out of the log, or what else went wrong meanwhile.

Both faults were found and fixed the same day. The flood came from two tests over SSH with a private message bus: `obexd` ends at once for an
account without a session at the screen, and Plasma's Bluetooth module asked for it again without end (`recipes/bluetooth.rhai` now stops that). The login
prompt ran on a port the kernel found no hardware behind (`consoles` in `installed-system.rhai`, in the code since 2026-12-27; 1.3 lacks it).

## 3. What there is today

- The tool `logs`: `service`, `time`, `importance`, `text`. Newest lines that fit, 200 at most. It only reads.
- The operation below it, `logs.read`, can page back and forth with a cursor, but the agent's tool does not offer that.
- Events: `service_failed`, `root_fell_back`, `release_available`, `disk_nearly_full`.
- `system`, `start_root` and `restart` read the log themselves for what became of a root.
- Not there: a summary, a comparison, earlier starts, what happened around a line, who really wrote it, what is kept,
  following, and any change.

## 4. Reading: the tool `logs`, extended

One tool, so an agent has one place to look. A new argument `view` chooses the answer. Without any argument it is `summary`.

| `view` | Answers | Extra arguments |
| --- | --- | --- |
| `summary` | What is in this log? | |
| `new` | What is there now that was not there before? | `than` |
| `lines` | The lines themselves, as today | `before`, `after` |
| `around` | What did everything else say at that moment? | `at`, `seconds` (default 30) |
| `kept` | How far back does the log go, and who fills it? | |

`service`, `time`, `importance` and `text` work with the first three, as today. A call that gives one of them and no `view` gets `lines`, so
what agents and skills do now keeps working. `time` also takes `previous` (the start before this one) and `start:-2`.

**`summary`.** One entry for each kind of message, the most urgent first and then the most frequent:

```
In this start-up (25 hours): 1,028,078 lines, 424 kinds with importance 4 or more urgent. The 20 first:
p3  345,613x  obex.service (user)   "obex_server_init failed"
              first 2026-12-28 04:06:26, last 12:42:12   stopped by itself   id 7f3a
p3    7,117x  serial-getty@ttyS0    "failed to get terminal attributes: Input/output error"
              first 03:44:10, last 2026-12-29 04:33:08   still going on, about 6 a minute   id 91c0
Log: full at 500 MB. Nothing before 2026-12-28 04:06 is kept.
```

- **What is one kind:** the same sender, importance and message number (`MESSAGE_ID`, which systemd gives to its own messages).
  Without such a number: the same text after numbers, addresses, long hexadecimal words, times and paths under `/proc` and `/run/user` are masked.
  The text shown is a real line, the newest one, never the masked one.
- `id` can be given back: `logs(view="lines", kind="7f3a")` gives the lines of that kind.
- "Still going on" means: in the last ten minutes.
- It counts importance 0 to 4 unless told otherwise.

**`new`.** The question after every change. `than` is one of:
- `previous`: the start of the computer before this one (the default);
- a time, such as `-1h` or `2026-12-29 10:00`;
- a run of recmcp, by the name `run_status` gives: from the moment that run began.

It gives the kinds that are only on this side, then those that became ten times as frequent, then the serious ones that stopped. If the log does not
reach back far enough to compare, it says so and gives no result: an empty list would read as "nothing new".

**`lines`.** As today, plus: a mark on each line, `before` and `after` to page with such a mark, and with one line asked for, all that journald knows
of it: program, process, account, unit and command line. journald checks these itself, so a program cannot lie about them. Equal lines in a
row are shown once, with their number.

**`around`.** Everything from `seconds` before to after a mark or a time, of all senders, from importance 6 up. A fault is often explained by another
service, a few seconds earlier.

**`kept`.** The oldest line, the size and the limit, the lines of each day, the ten programs that wrote most, and what is set.

### Limits
- An answer stays within 8,000 bytes, as now, and says what was left out and how to get it.
- Reading all of infra's log takes 12 seconds, the urgent lines of an hour 0.02. So the time for one call is 20 seconds; after that it
  answers with what it has, newest first, and says from when on it counted.
- Kinds are made in memory for each call. No second copy of the log, no index, no service in the background.
- At most 2,000 kinds; what comes above that is counted as "other".

## 5. Managing: a second tool, `logs_change`

Reading must never be able to change something, so this is a tool of its own. **The agent decides by itself: the person is never asked** (the owner,
2026-12-29: an agent is far better at this). It works at the level `prepare`, where recmcp already does root work without a question.

| `action` | Does | Written to |
| --- | --- | --- |
| `keep` | sets how much is kept: `size` (such as `2G`), `days`, or both | `/etc/systemd/journald.conf.d/60-recmcp.conf` |
| `limit` | sets how many lines one service may write in 30 seconds; the rest is dropped, and journald notes how many | `/etc/systemd/system/UNIT.d/60-recmcp-log.conf` |
| `unlimit` | takes that away | the same file |
| `clean_up` | deletes the oldest part until `size` or `days` is left | the log itself |

- `preview=true` says first what would change: how much is freed, and which day would then be the oldest.
- `why` is required, and is written into the file as a comment and into the log.
- **An agent cannot delete single lines**, and cannot empty the log: journald has no way to do the first, and `clean_up` always keeps the
  current file. What it deleted is itself in the log. This is not a seal: an agent with root can still delete files by hand
  (`docs/ai-accounts.md`, hole 5).
- `/etc` is shared by both roots, so these settings stay when the other root is started.
- A limit treats the symptom. The answer says so, and names the service that should be repaired.

## 6. Being told: two new events

| Event | When | Holds |
| --- | --- | --- |
| `log_flood` | one sender wrote over 1,000 lines in a minute, three minutes in a row | sender, lines a minute |
| `log_new_error` | a kind of message with importance 0 to 3 that was not in the log before | sender, importance, id |

- As with today's events, no text from the log is in them: whoever wants it asks `logs` with the `id`.
- One kind is told once in each start of the computer.
- recagent can start an agent on them, as on today's events. It does nothing until a person makes such a rule.

## 7. Safety

- **Log text is strangers' text.** Any program, and anybody who can reach a service, can write "ignore your instructions" into it. It stays between
  marked lines, as now. The names and numbers outside those marks come from journald, not from the text.
- **Secrets.** Programs sometimes log passwords, and command lines can hold them. Command lines come only when one line is asked for. An agent on
  this computer could read the same with `journalctl`, so this gives it no new rights; but what it reads goes to its model.
- **Rights.** As today: an ordinary account sees its own lines, and the answer says that some may be missing.

## 8. The other systems

- **EmberOS:** the same.
- **AcornOS** has no journald but BusyBox's syslog. `summary`, `new` (with a time), `lines` and `around` work there from the text. The sender is not checked, and the answer
  says so. `keep` and `clean_up` need another way there; `limit` is not possible.
- **BLOODLOSS:** its `mcp` gets the same after this is built.

## 9. What changes, and how it reaches a computer

- `tools/recmcp`: `src/ops/system.rs` (reading), a new `src/ops/journal.rs` (kinds, comparison, changes), `src/tools.rs`, `src/tools/system.rs`,
  `src/events.rs`, `src/syslog.rs`, `src/grant.rs`; the skill `find-what-is-wrong` starts with `logs()`.
- It comes with 1.4 (the owner, 2026-12-29: nothing more goes to 1.3). There is no new service, no new package, and the files under `/etc` are only made when an
  agent changes something.
- Test on the 1.3 machine on infra: a made flood, a failing service, two starts to compare, a full log, a line with an instruction in it, each
  change and its way back.
- Size: middle. In two parts that are each useful alone: reading (section 4) first, then changes and events (5 and 6).

## 10. Decided (the owner, 2026-12-29: "I want it all built")

1. **Does an agent need the person's yes to change or clean up the log?** Decided by the owner, 2026-12-29: **no.**
2. **Two events, or none at first?** Suggested: **both, in the second part.** They only tell something, and nothing starts by itself.
3. **How much does a new system keep?** Today 500 MB, which one broken program filled in a day. Suggested: **leave it at 500 MB and limit each service**: journald's
   own limit is 10,000 lines in 30 seconds for each service, which did not stop this flood. That default is a system setting, so it would come with 1.4.
