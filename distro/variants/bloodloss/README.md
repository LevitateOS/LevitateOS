# BLOODLOSS

A desktop operating system in the LevitateOS family, built to be run,
maintained, and administered by the person's own AI agent.

- **Two system roots (A and B):** the root filesystem exists twice. The agent
  changes the root that is not running, so a broken system change can be undone
  by booting the previous root. Settings in `/etc` and home folders are shared
  by both roots, so going back does not undo changes there.
- **Software through Recipe:** applications install into the person's own store
  without changing the other root or restarting.
- **Same base and kernel as LevitateOS:** Fedora 45 packages, systemd, KDE
  Plasma 6, and LevitateOS's finished kernel unchanged (`kernel_from = "levitate"`).
- **Blood tools:** our own system tools come from `blood/` (`LevitateOS/bloodloss`),
  enabled by `blood_tools = true`.
- **Look:** black, bone, and one red line that beats (`blood/desktop/`,
  `blood/login/assets/bloodloss/`, `blood/web/bloodloss/`, and the desktop apps
  built with `LEVITATE_BLOODLOSS=ON`).
