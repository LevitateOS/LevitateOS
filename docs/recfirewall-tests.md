# recfirewall: held to firewalld's standard

Status: **2026-12-26: the quick and side by side tests are written and pass**
([testing/recfirewall](../testing/recfirewall/README.md)); those in virtual machines
are not written. The design itself is in [recfirewall.md](recfirewall.md). The owner decided on 2026-12-26: matching
integration and end-to-end tests for everything recfirewall does, through MCP,
and no unit tests.

The comparison is with firewalld's source at commit `84d3eec` (2026-12-03): about
210 tests in `src/tests`, and 13 unit tests. They were sorted by title and first
lines, and none was run. Whoever builds a test here reads the ones it answers in full.

## 1. The rules

1. **Every test of firewalld is in this document**: as a test of ours, or as left
   out with the reason. When firewalld adds one, it gets a place here too.
2. **A change goes through the MCP tools**, `firewall_change`, `firewall_state`
   and `firewall_check`, called on recmcp as an AI calls them. The command, the
   desktop page and recweb get one test that they give the same answers.
3. **The proof is a connection.** A second machine connects, or is refused.
   Most of firewalld's tests compare the list of rules; ours do that only where a
   connection cannot show it.
4. **Our own words.** firewalld is under the GPL and our programs are under
   MIT/Apache. We test the same behaviour and copy no test, script or expected text.
5. **No unit tests**, as `AGENTS.md` says. firewalld's 13 cover its own helpers
   (D-Bus types, its settings file, rich rules).

## 2. The three kinds of test

| Kind | Where | firewalld's counterpart |
|---|---|---|
| **Quick** | Network namespaces on one computer: this computer, a device on the private network, a stranger. No virtual machine; needs no root *(nftables tried this way)* | Its standard tests, in namespaces |
| **Side by side** | The same namespaces. firewalld and recfirewall get the same openings; the same devices try the same ports over IPv4 and IPv6, and the two lists of who got in must be equal | None |
| **Real** | Virtual machines of LevitateOS, EmberOS and AcornOS, with a second machine: the list in section 11 of the design | Its integration tests, with NetworkManager, Podman and polkit |

A difference in "side by side" is a fault, unless it is in this list:

- `from = "private"` has no counterpart. firewalld gets the same address ranges
  as sources.
- When firewalld stops, its rules go and everything is open. Ours stay.
- A sender in 6to4 with a private address inside gets in with firewalld and is
  dropped by ours: such an address cannot be a real one.
- A computer's own network on a bridge (`br0`): nobody there gets through this
  computer to another network.

## 3. firewalld's protections

What firewalld does when nobody changed a setting (`config/firewalld.conf`):

| firewalld | recfirewall |
|---|---|
| Not listed is refused, with an answer | Same |
| `IPv6_rpfilter=strict`: an IPv6 packet has to come from where it says | Same |
| `RFC3964_IPv4=yes`: private IPv4 addresses wrapped in IPv6 (6to4) are refused | Same. Was missing in the design |
| `ReloadPolicy=DROP`: closed while the rules are replaced | Better: replaced in one step, so there is no "while" |
| `NftablesTableOwner=yes`: no other program can change or wipe the rules | Same: a small service holds them |
| `StrictForwardPorts=no`: ports that containers publish are open | Same |
| `LogDenied=off`: what was refused is not kept | Better: the last hour is kept and `firewall_check` uses it |

## 4. Our tests, and which of firewalld's they answer

Names are files in firewalld's `src/tests`.

| Ours | What has to hold | firewalld's |
|---|---|---|
| **Open and close** | A port and a range, tcp and udp, open and close, and hold after a restart. Opening twice changes nothing. One port inside an open range counts as open. Overlapping ranges work, and closing one leaves the other. After the last one is closed the list is empty and stays so | `cli/firewall-cmd` (ports), `features/ports`, `regression/rhbz1404076`, `regression/rhbz1914935`, `regression/RHEL-247837`, `regression/gh1011`, `regression/rhbz1534571` |
| **From where** | `private`, `anywhere`, `multicast` and address lists let in whom they name and nobody else, over IPv4 and IPv6, also mixed in one list. Addresses that overlap or repeat work. A netmask, brackets round an IPv6 address, or an invisible character is understood or refused with a clear error, and never loads as something else | `cli/firewall-cmd` (zone sources), `regression/gh1146`, `regression/gh366`, `regression/rhbz1601610`, `regression/ipset_netmask_allowed`, `regression/rhbz1779835`, `regression/rhbz1917766`, `regression/rhbz1596304` |
| **A wrong file** | Every kind of mistake in the file names its line, and the rules in force stay. `why` in any language and script works. At start: the last rules that worked, else closed. A missing file at start: the same | `cli/firewall-cmd` (config validation), `features/startup_failsafe`, `features/config_watcher` (invalid files), `regression/gh290`, `regression/gh303`, `regression/gh509`, `regression/rhbz1498923` |
| **`nft` is missing or fails** | `state` says `missing` or `unknown` and why; it never says that all is well | `integration/failsafe`, `integration/failsafe_missing_iptables` |
| **The fixed protections** | A false IPv6 sender is dropped. 6to4 with a private address is refused. The ICMP that networks need comes in. Traffic through this computer follows section 8 of the design | `features/rpfilter` (strict), `features/rfc3964_ipv4` |
| **Replacing the rules** | Under constant connection attempts, not one gets in that should not, and no allowed connection breaks. Nothing double or left behind after many changes and restarts | `features/reloadpolicy`, `regression/gh1129`, `regression/gh330`, `regression/rhbz2222044` |
| **Other programs' rules** | Ours never changes or wipes a table of somebody else. Nobody changes or wipes ours while the service runs. When it is killed the rules stay, and the lock is back once it runs again | `features/iptables_no_flush_on_shutdown`, `features/nftables_table_owner` |
| **What was refused** | Each refused address and port is in the list with the right count, over IPv4 and IPv6, and gone after an hour. 1,025 different ones do no harm | `features/set_log_denied`, `features/nftables_counters`, `regression/rhbz1514043` |
| **Large** | 1,000 openings, and one opening with 10,000 addresses: loading, `state` and `change` in at most the time firewalld needs, measured side by side | `regression/gh1399`, `regression/ipset_scale`, `regression/gh881`, `regression/rhbz1871298` |
| **The tools** | Every answer fits the form the tool promises. Missing and wrong arguments give an error with `kind` and `next`. Each argument works through MCP | `dbus/dbus`, `dbus/service`, `dbus/zone_*`, `python/firewalld_misc`, `python/firewalld_config`, `python/python` |
| **One answer everywhere** | MCP, the command, the desktop page and recweb say the same after a change through any of them. The command without arguments, or before the rules are loaded, answers and does not crash | `cli/firewall-cmd` (basic options, get/list options), `regression/gh1152`, `regression/gh1570` |
| **Who may** | Without root: reading works, changing is refused, also when polkit is absent or was restarted. On the desktop: `state` and `check` ask once, `change` each time. An AI in a mark is not asked | `integration/dbus`, `integration/dbus_auth_uid`, `integration/polkit`, `integration/polkit_auth_desktop`, `integration/polkit_auth_server`, `integration/polkit_restart` |
| **Networks come and go** | A cable, WiFi or VPN that appears, goes, changes its name or carries no IP changes nothing about who gets in | `integration/networkmanager`, `integration/rhbz1773809`, `integration/rhbz1928860`, `integration/gh976`, `integration/rhel-5802`, `cli/firewall-cmd` (zone interfaces) |
| **Containers** | With the real Podman: a published port is open, the container reaches out, its own address is closed to strangers. Changing our rules does not break Podman's | `integration/podman`, `integration/podman-strict-forward-ports` (`no`) |
| **Back to the shipped file** | `recab settings` brings it back, and the next load follows it | `features/reset_defaults` |
| **Taking over old settings** | The import from firewalld (section 10 of the design) | `cli/firewall-offline-cmd` (lokkit migration) |

`testsuite`, `integration/testsuite`, `functions`, `features/features` and
`regression/regression` hold no tests; they load the others.

## 5. Left out, and why

recfirewall does not have these things, so there is nothing to test. The reason
is in the design: sections 2 and 3 for zones, "Left out" in section 11 for the rest.

| What | firewalld's |
|---|---|
| **Zones** | `cli/firewall-cmd` (default zone, user zone), `features/zone`, `features/zone_combine`, `features/zone_forward`, `features/zone_priority`, `regression/gh258`, `regression/gh1486`, `regression/pr181`, `regression/rhbz1734765`, `regression/rhbz2014383` |
| **Policies between zones**, and limits on what goes out | `features/policy`, `features/policy_disable`, `features/policy_dispatch_*`, `features/policy_set_gateway`, `features/policy_zones`, `dbus/policy_*`, `regression/build_policy_split_wildcard`, `regression/gh1229`, `regression/gh1278`, `regression/gh1591`, `regression/gh874` |
| **Services by name** | `cli/firewall-cmd` (services, user services), `features/services`, `features/service_include`, `regression/rhbz1839781`, `regression/service_includes_for_builtin` |
| **Rich rules** | `cli/firewall-cmd` (rich rules), `features/rich_rules`, `features/rich_destination_ipset`, `features/rich_tcp_mss_clamp`, `python/firewalld_rich`, `regression/gh478`, `regression/gh567`, `regression/rhbz1689429`, `regression/rhbz1715977`, `regression/rhbz1843398`, `regression/rhbz1855140`, `regression/rhbz2181406`, `regression/RHEL-67103` |
| **Direct rules**: rules in the kernel's own language | `cli/firewall-cmd` (direct), `dbus/direct`, `python/firewalld_direct`, `regression/individual_calls`, `regression/rhbz1483921`, `regression/rhbz1594657`, `regression/rhbz1723610`, `regression/rhbz1829104`, `regression/rhbz1940928` |
| **Named address sets, and MAC addresses** | `cli/firewall-cmd` (ipset), `features/ipset`, `features/ipset_defer_native_ipset_creation`, `regression/gh703`, `regression/gh795`, `regression/gh1406`, `regression/gh1585`, `regression/rhbz1541077`, `regression/rhbz1936896` |
| **Forwarding ports and sharing a connection** | `cli/firewall-cmd` (masquerade, forward ports), `features/forward_ports`, `features/forward_ports_functional`, `features/strict_forward_ports`, `features/masquerade`, `integration/podman-strict-forward-ports` (`yes`), `regression/gh335`, `regression/gh482` |
| **Blocking kinds of ICMP** | `cli/firewall-cmd` (ICMP block, user ICMP types), `features/icmp_blocks`, `regression/gh287`, `regression/gh696`, `regression/icmp_block_in_forward_chain`, `regression/rhbz1571957` |
| **Other protocols than tcp and udp, and source ports** | `cli/firewall-cmd` (protocols, source ports), `features/protocols`, `features/source_ports`, `regression/pr323` |
| **Helpers for old protocols** such as FTP | `cli/firewall-cmd` (user helpers), `features/helpers_custom`, `regression/gh453` |
| **Openings that end by themselves** | `features/zone_timeout`, `features/policy_timeout`, `regression/gh1597`, `regression/rhbz1506742` |
| **firewalld's own machinery**: its D-Bus connection, settings, lockdown, log file, watching its files, speed-up of forwarded traffic | `cli/firewall-cmd` (lockdown), `dbus/lockdown`, `dbus/firewalld.conf`, `features/config_watcher` (the watching), `features/nftables_flowtable`, `features/rpfilter` (the other settings), `regression/gh599`, `regression/gh940`, `regression/RHEL-186856` |
