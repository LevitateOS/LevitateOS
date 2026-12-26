"""A wrong file. firewalld: cli config validation, startup_failsafe, config_watcher
(invalid files), gh290, gh303, gh509, rhbz1498923."""

import os

from world import HOME, NOBODY, WORK, contains, equal, true

GOOD = '[[open]]\nport = "8096/tcp"\nfrom = "private"\nwhy = "Good"\n'
ENTRY = '\n[[open]]\n'
# What is added after GOOD, and the line that is wrong (GOOD has 4 lines).
MISTAKES = {
    "not TOML": ("\n[[open\n", 6),
    "an unknown field at the top": ('\n[settings]\nx = 1\n', 6),
    "an unknown field in an opening": (ENTRY + 'port = "80/tcp"\nfrom = "anywhere"\nwhy = "x"\nzone = "home"\n', 10),
    "a wrong port": (ENTRY + 'port = "80"\nfrom = "anywhere"\nwhy = "x"\n', 7),
    "a port too high": (ENTRY + 'port = "70000/tcp"\nfrom = "anywhere"\nwhy = "x"\n', 7),
    "a range backwards": (ENTRY + 'port = "90-80/tcp"\nfrom = "anywhere"\nwhy = "x"\n', 7),
    "a port that is a number": (ENTRY + 'port = 80\nfrom = "anywhere"\nwhy = "x"\n', 7),
    "no why": (ENTRY + 'port = "80/tcp"\nfrom = "anywhere"\n', 6),
    "an empty why": (ENTRY + 'port = "80/tcp"\nfrom = "anywhere"\nwhy = " "\n', 9),
    "a why of two lines": (ENTRY + 'port = "80/tcp"\nfrom = "anywhere"\nwhy = "a\\nb"\n', 9),
    "a why that turns the text": (ENTRY + 'port = "80/tcp"\nfrom = "anywhere"\nwhy = "a\u202eb"\n', 9),
    "no from": (ENTRY + 'port = "80/tcp"\nwhy = "x"\n', 6),
    "a wrong word in from": (ENTRY + 'port = "80/tcp"\nfrom = "home"\nwhy = "x"\n', 8),
    "a wrong address": (ENTRY + 'port = "80/tcp"\nfrom = ["192.168.50.0/255.255.0.0"]\nwhy = "x"\n', 8),
    "a number in the list": (ENTRY + 'port = "80/tcp"\nfrom = [1]\nwhy = "x"\n', 8),
    "an empty list": (ENTRY + 'port = "80/tcp"\nfrom = []\nwhy = "x"\n', 8),
    "multicast for tcp": (ENTRY + 'port = "80/tcp"\nfrom = "multicast"\nwhy = "x"\n', 8),
    "a wrong by": (ENTRY + 'port = "80/tcp"\nfrom = "private"\nwhy = "x"\nby = "me"\n', 10),
    "a wrong since": (ENTRY + 'port = "80/tcp"\nfrom = "private"\nwhy = "x"\nsince = "today"\n', 10),
}


def run(w, t):
    w.write_file(GOOD)
    w.start()

    with t.case("every kind of mistake names its line, and the rules in force stay"):
        for name, (added, line) in MISTAKES.items():
            w.write_file(GOOD + added)
            a = w.load()
            error = a.get("error", {})
            equal(f"{name}: kind and line", ("file", line), (error.get("kind"), error.get("line")))
            state = w.door.state()
            equal(f"{name}: state", ("differs", line, ["8096/tcp"]),
                  (state["active"], state["file_mistake"]["line"], [o["port"] for o in state["open"]]))
            change = w.door.change("open", "81/tcp", "anywhere", "x")
            equal(f"{name}: change", "file", change.get("error", {}).get("kind"))
            equal(f"{name}: change leaves the file", GOOD + added, w.read_file())
        w.expect("still as loaded", {"8096/tcp": HOME, "80/tcp": NOBODY, "81/tcp": NOBODY})

    with t.case("a mistake that reaches the service by SIGHUP leaves the rules in force"):
        w.write_file(GOOD + MISTAKES["a wrong port"][0])
        w.service.send_signal(1)
        w.expect("rules", {"8096/tcp": HOME, "80/tcp": NOBODY})
        true("the service lives", w.service.poll() is None)

    with t.case("a file that is not UTF-8 is a mistake with its line"):
        with open(w.config, "wb") as file:
            file.write(GOOD.encode() + b"# \xff\n")
        a = w.load()
        equal("kind and line", ("file", 5), (a.get("error", {}).get("kind"), a.get("error", {}).get("line")))

    with t.case("why works in any language and script"):
        w.write_file(GOOD)
        w.load()
        whys = ["Jellyfin für das Wohnzimmer", "テレビのため", "لتلفزيون", "телевизор 📺", "Quotes \" ' and \\ {a} $b `c`; #d",
                "-starts with a dash"]
        for i, why in enumerate(whys):
            w.open(f"{9100 + i}/tcp", "private", why)
        w.reboot()
        seen = {o["port"]: o["why"] for o in w.door.state()["open"]}
        equal("the reasons", {f"{9100 + i}/tcp": why for i, why in enumerate(whys)},
              {p: seen[p] for p in seen if p != "8096/tcp"})
        w.expect("open", {"9100/tcp": HOME, "9104/tcp": HOME})

    with t.case("at start with a mistake: the last rules that worked"):
        w.write_file(GOOD)
        w.load()
        w.write_file(GOOD + ENTRY + 'port = "80"\n')
        w.reboot()
        w.expect("the last ones", {"8096/tcp": HOME, "80/tcp": NOBODY, "9100/tcp": NOBODY})
        state = w.door.state()
        equal("state says so", ("differs", True), (state["active"], state["file_mistake"] is not None))

    with t.case("at start without the file: the last rules that worked"):
        os.unlink(w.config)
        w.reboot()
        w.expect("the last ones", {"8096/tcp": HOME})
        state = w.door.state()
        equal("state", ("differs", None), (state["active"], state["file_mistake"]["line"]))

    with t.case("at start with a mistake and no last rules: closed, never open"):
        w.stop()
        os.unlink(f"{WORK}/lib/last.toml")
        w.write_file("nonsense\n")
        w.reboot()
        w.expect("closed", {"8096/tcp": NOBODY, "22/tcp": NOBODY})
        state = w.door.state()
        contains("state says so", "line 1", state["message"])

    with t.case("at start without file or last rules: closed"):
        w.stop()
        os.unlink(w.config)
        w.reboot()
        w.expect("closed", {"8096/tcp": NOBODY, "22/tcp": NOBODY})
