#!/usr/bin/env python3
"""Parity verification + Rust vs Blood performance comparison for the 5 rewritten tools."""

import base64
import hashlib
import json
import os
import pty
import resource
import select
import shutil
import socket
import statistics
import subprocess
import sys
import tempfile
import time

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
RUST_DIR = os.path.join(ROOT, "target", "release")
BLOOD_DIR = os.path.join(ROOT, ".artifacts", "blood")
TOOLS = ["rec-power", "recguest", "levitate-release-key", "recfstab", "reciso"]

EFI_BOOT = "/usr/lib/systemd/boot/efi/systemd-bootx64.efi"
EFI_STUB = "/usr/lib/systemd/boot/efi/linuxx64.efi.stub"


def get_peak_rss_kib(cmd):
    """Run cmd once and return (returncode, elapsed_ms, peak_rss_kib)."""
    if shutil.which("/usr/bin/time"):
        t0 = time.perf_counter_ns()
        p = subprocess.run(
            ["/usr/bin/time", "-f", "%M", *cmd],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
            text=True,
        )
        dt_ms = (time.perf_counter_ns() - t0) / 1e6
        lines = [l.strip() for l in p.stderr.splitlines() if l.strip()]
        rss = int(lines[-1]) if lines and lines[-1].isdigit() else 0
        return p.returncode, dt_ms, rss
    t0 = time.perf_counter_ns()
    p = subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    dt_ms = (time.perf_counter_ns() - t0) / 1e6
    return p.returncode, dt_ms, 0


def run_pty(cmd, pairs, timeout=45.0):
    """Drive a /dev/tty interactive process cleanly and return (rc, output_str)."""
    pid, fd = pty.fork()
    if pid == 0:
        os.execv(cmd[0], cmd)
    out = bytearray()
    idx = 0
    exited = False
    status = 0
    deadline = time.time() + timeout
    while time.time() < deadline:
        r, _, _ = select.select([fd], [], [], 0.05)
        if r:
            try:
                chunk = os.read(fd, 4096)
            except OSError:
                break
            if not chunk:
                break
            out.extend(chunk)
            text = out.decode("utf-8", errors="replace")
            if idx < len(pairs) and pairs[idx][0] in text:
                time.sleep(0.03)
                os.write(fd, (pairs[idx][1] + "\n").encode())
                idx += 1
        wpid, st = os.waitpid(pid, os.WNOHANG)
        if wpid == pid:
            exited = True
            status = st
            try:
                while True:
                    c = os.read(fd, 4096)
                    if not c:
                        break
                    out.extend(c)
            except OSError:
                pass
            break
    if not exited:
        # Drain/reap cleanly if child already finished after EIO.
        deadline2 = time.time() + 2.0
        while time.time() < deadline2:
            wpid, st = os.waitpid(pid, os.WNOHANG)
            if wpid == pid:
                exited = True
                status = st
                break
            time.sleep(0.02)
        if not exited:
            os.kill(pid, 9)
            _, status = os.waitpid(pid, 0)
    os.close(fd)
    return os.waitstatus_to_exitcode(status), out.decode("utf-8", errors="replace")


def recv_line(conn):
    buf = bytearray()
    while True:
        b = conn.recv(1)
        if not b:
            return bytes(buf)
        buf.extend(b)
        if b == b"\n":
            return bytes(buf)


def pct(samples, p):
    s = sorted(samples)
    if not s:
        return 0.0
    k = (len(s) - 1) * (p / 100.0)
    f = int(k)
    c = min(f + 1, len(s) - 1)
    return s[f] + (s[c] - s[f]) * (k - f)


def time_cmd_runs(cmd, warmup=5, runs=100):
    for _ in range(warmup):
        subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    times = []
    for _ in range(runs):
        t0 = time.perf_counter_ns()
        subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        times.append((time.perf_counter_ns() - t0) / 1e6)
    return statistics.median(times), pct(times, 95)


REAL_KERNEL = os.path.join(ROOT, ".artifacts/kernel/acorn/current-bundle/staging/boot/vmlinuz")


def make_synthetic_kernel(path, _size_bytes=0):
    shutil.copy2(REAL_KERNEL, path)


def run_parity(work):
    passed = 0
    failed = 0

    def record(ok, name, detail=""):
        nonlocal passed, failed
        if ok:
            passed += 1
            print(f"  [PASS] {name}")
        else:
            failed += 1
            print(f"  [FAIL] {name} {detail}")

    def eq_cli(name, r_cmd, b_cmd):
        r = subprocess.run(r_cmd, capture_output=True)
        b = subprocess.run(b_cmd, capture_output=True)
        ok = r.returncode == b.returncode and r.stdout == b.stdout and r.stderr == b.stderr
        record(
            ok,
            name,
            "" if ok else f"\n    rust  rc={r.returncode} out={r.stdout!r} err={r.stderr!r}\n    blood rc={b.returncode} out={b.stdout!r} err={b.stderr!r}",
        )

    print("=== PARITY CHECKS ===")

    # 1. rec-power
    rp_r, rp_b = os.path.join(RUST_DIR, "rec-power"), os.path.join(BLOOD_DIR, "rec-power")
    os.makedirs(f"{work}/sym/r", exist_ok=True)
    os.makedirs(f"{work}/sym/b", exist_ok=True)
    for alias in ["poweroff", "reboot", "halt", "shutdown"]:
        for side, src in [("r", rp_r), ("b", rp_b)]:
            dst = f"{work}/sym/{side}/{alias}"
            if not os.path.exists(dst):
                os.symlink(src, dst)
    eq_cli("rec-power --version", [rp_r, "--version"], [rp_b, "--version"])
    eq_cli("rec-power --help", [rp_r, "--help"], [rp_b, "--help"])
    eq_cli("rec-power no-action", [rp_r], [rp_b])
    eq_cli("rec-power -fnp", [rp_r, "-fnp"], [rp_b, "-fnp"])
    eq_cli("rec-power -z", [rp_r, "-z"], [rp_b, "-z"])
    eq_cli("rec-power -d abc", [rp_r, "--reboot", "-d", "abc"], [rp_b, "--reboot", "-d", "abc"])
    eq_cli("rec-power -d5", [rp_r, "--reboot", "-d5"], [rp_b, "--reboot", "-d5"])
    eq_cli("poweroff --help", [f"{work}/sym/r/poweroff", "--help"], [f"{work}/sym/b/poweroff", "--help"])
    eq_cli("shutdown --help", [f"{work}/sym/r/shutdown", "--help"], [f"{work}/sym/b/shutdown", "--help"])
    eq_cli("shutdown -r +5 bye", [f"{work}/sym/r/shutdown", "-r", "+5", "bye"], [f"{work}/sym/b/shutdown", "-r", "+5", "bye"])
    eq_cli("shutdown bad time", [f"{work}/sym/r/shutdown", "12:00"], [f"{work}/sym/b/shutdown", "12:00"])
    eq_cli("shutdown bad flag", [f"{work}/sym/r/shutdown", "-c"], [f"{work}/sym/b/shutdown", "-c"])

    # 2. recguest
    rg_r, rg_b = os.path.join(RUST_DIR, "recguest"), os.path.join(BLOOD_DIR, "recguest")
    eq_cli("recguest --version", [rg_r, "--version"], [rg_b, "--version"])
    eq_cli("recguest --help", [rg_r, "--help"], [rg_b, "--help"])
    eq_cli("recguest --bogus", [rg_r, "--bogus"], [rg_b, "--bogus"])
    eq_cli("recguest --port", [rg_r, "--port"], [rg_b, "--port"])
    eq_cli("recguest default port missing", [rg_r], [rg_b])

    def qmp_seq(bin_path, tag):
        sp = f"{work}/ga-{tag}.sock"
        srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        srv.bind(sp)
        srv.listen(1)
        proc = subprocess.Popen([bin_path, "--port", sp, "--dry-run-shutdown"], stderr=subprocess.PIPE)
        conn, _ = srv.accept()
        reqs = [
            b'junk\xff{"execute":"guest-ping"}\n',
            b'{"execute":"guest-sync","arguments":{"id":42}}\n',
            b'{"execute":"guest-sync-delimited","arguments":{"id":99}}\n',
            b'{"execute":"guest-info"}\n',
            b'{"execute":"guest-shutdown","arguments":{"mode":"powerdown"}}\n',
            b'{"execute":"guest-shutdown","arguments":{"mode":"reboot"}}\n',
            b'{"execute":"guest-exec"}\n',
            b'not json\n',
            b'{"foo":1}\n',
        ]
        replies = []
        for req in reqs:
            conn.sendall(req)
            if b"powerdown" in req:
                continue
            replies.append(recv_line(conn))
        conn.close()
        srv.close()
        proc.wait(timeout=5)
        return replies, proc.returncode, proc.stderr.read()

    rr, rrc, rerr = qmp_seq(rg_r, "r")
    br, brc, berr = qmp_seq(rg_b, "b")
    qmp_ok = rrc == brc == 0 and rerr == berr and len(rr) == len(br)
    for i, (x, y) in enumerate(zip(rr, br)):
        if i < 4:
            if x.startswith(b"\xff") != y.startswith(b"\xff"):
                qmp_ok = False
            if json.loads(x.lstrip(b"\xff").decode()) != json.loads(y.lstrip(b"\xff").decode()):
                qmp_ok = False
        else:
            if json.loads(x.decode())["error"]["class"] != json.loads(y.decode())["error"]["class"]:
                qmp_ok = False
    record(qmp_ok, "recguest QMP Unix socket protocol (8 frames + 0xFF sentinel + dry-run shutdown)")

    # 3. release-key
    rk_r = os.path.join(RUST_DIR, "levitate-release-key")
    rk_b = os.path.join(BLOOD_DIR, "levitate-release-key")
    eq_cli("release-key no args", [rk_r], [rk_b])
    eq_cli("release-key --help", [rk_r, "--help"], [rk_b, "--help"])
    eq_cli("release-key bad cmd", [rk_r, "bogus"], [rk_b, "bogus"])

    seed_b64 = base64.b64encode(bytes(range(32))).decode()
    plain_key = f"{work}/test.key"
    with open(plain_key, "w") as f:
        f.write(seed_b64 + "\n")
    pr = subprocess.run([rk_r, "public", "--allow-plain-key", plain_key], capture_output=True, text=True)
    pb = subprocess.run([rk_b, "public", "--allow-plain-key", plain_key], capture_output=True, text=True)
    record(pr.returncode == pb.returncode == 0 and pr.stdout == pb.stdout, "release-key public")
    pub_file = f"{work}/test.pub"
    with open(pub_file, "w") as f:
        f.write(pr.stdout)
    ppr = subprocess.run([rk_r, "paper", "--allow-plain-key", plain_key], capture_output=True, text=True)
    ppb = subprocess.run([rk_b, "paper", "--allow-plain-key", plain_key], capture_output=True, text=True)
    record(ppr.returncode == ppb.returncode == 0 and ppr.stdout == ppb.stdout, "release-key paper")

    dr = f"{work}/sig-r.bin"
    db = f"{work}/sig-b.bin"
    payload = b"blood-os-interop-check" * 200
    open(dr, "wb").write(payload)
    open(db, "wb").write(payload)
    subprocess.run([rk_r, "sign", "--allow-plain-key", plain_key, dr], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    subprocess.run([rk_b, "sign", "--allow-plain-key", plain_key, db], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    vr_b = subprocess.run([rk_b, "verify", dr, pub_file], capture_output=True, text=True)
    vb_r = subprocess.run([rk_r, "verify", db, pub_file], capture_output=True, text=True)
    record(vr_b.returncode == 0 and vb_r.returncode == 0 and open(dr + ".sig").read() == open(db + ".sig").read(),
           "release-key Ed25519 cross-tool sign/verify (deterministic sig match)")

    pw = "correct-horse-battery-staple"
    age_r, age_b = f"{work}/k-r.age", f"{work}/k-b.age"
    rc1, _ = run_pty([rk_r, "encrypt", plain_key, "--out", age_r, "--name", "k"], [("New passphrase", pw), ("again:", pw)])
    rc2, o2 = run_pty([rk_b, "public", age_r], [("Passphrase for", pw)])
    record(rc1 == 0 and rc2 == 0 and pr.stdout.strip() in o2, "release-key age Rust->Blood decrypt")
    rc3, _ = run_pty([rk_b, "encrypt", plain_key, "--out", age_b, "--name", "k"], [("New passphrase", pw), ("again:", pw)])
    rc4, o4 = run_pty([rk_r, "public", age_b], [("Passphrase for", pw)])
    record(rc3 == 0 and rc4 == 0 and pr.stdout.strip() in o4, "release-key age Blood->Rust decrypt")

    # token-encrypt + token (non-tty pipe check)
    tok_b = f"{work}/tok-b.age"
    tok_val = "ghp_ExampleBloodInteropToken123456"
    rc5, _ = run_pty([rk_b, "token-encrypt", "--out", tok_b], [("GitHub token", tok_val), ("New passphrase", pw), ("again:", pw)])
    rc6, o6 = run_pty([rk_r, "token", tok_b], [("Passphrase for", pw)])
    # rust token refuses tty on stdout!
    record(rc5 == 0 and rc6 == 1 and "never prints it on a terminal" in o6, "release-key token refuses tty stdout")
    rc7, o7 = run_pty([rk_b, "token", tok_b], [("Passphrase for", pw)])
    record(rc7 == 1 and "never prints it on a terminal" in o7, "release-key blood token refuses tty stdout")

    # 4. recfstab
    rf_r, rf_b = os.path.join(RUST_DIR, "recfstab"), os.path.join(BLOOD_DIR, "recfstab")
    for label, args in [
        ("recfstab --version", ["--version"]),
        ("recfstab /", ["/"]),
        ("recfstab / --json", ["/", "--json"]),
        ("recfstab / -U", ["/", "-U"]),
        ("recfstab /nonexistent", ["/definitely-not-here-xyz"]),
        ("recfstab /nonexistent --json", ["/definitely-not-here-xyz", "--json"]),
        ("recfstab /etc/passwd", ["/etc/passwd"]),
    ]:
        r = subprocess.run([rf_r, *args], capture_output=True, text=True)
        b = subprocess.run([rf_b, *args], capture_output=True, text=True)
        if "--json" in args:
            sr = r.stdout if r.returncode == 0 else r.stderr
            sb = b.stdout if b.returncode == 0 else b.stderr
            ok = r.returncode == b.returncode and json.loads(sr) == json.loads(sb)
        else:
            ok = r.returncode == b.returncode and r.stdout == b.stdout and r.stderr == b.stderr
        record(ok, label)

    # 5. reciso
    ri_r, ri_b = os.path.join(RUST_DIR, "reciso"), os.path.join(BLOOD_DIR, "reciso")
    eq_cli("reciso --version", [ri_r, "--version"], [ri_b, "--version"])

    kern = f"{work}/vmlinuz"
    initrd = f"{work}/initramfs.img"
    rootfs = f"{work}/rootfs.erofs"
    extra = f"{work}/hello.txt"
    make_synthetic_kernel(kern, 512 * 1024)
    open(initrd, "wb").write(b"INITRD" * 16384)
    open(rootfs, "wb").write(b"EROFS" * 1024 * 1024)
    open(extra, "w").write("extra-file-content\n")

    iso_r = f"{work}/rust.iso"
    iso_b = f"{work}/blood.iso"
    iso_args_common = [
        "-k", kern, "-i", initrd, "-r", rootfs, "-l", "BLOODTEST",
        "--build-uki", "Normal::blood-live.efi",
        "--build-uki", "Emergency:emergency:blood-emergency.efi",
        "--extra-file", f"{extra}:boot/hello.txt",
        "--os-name", "BloodOS", "--os-id", "bloodos", "--os-version", "0.1",
        "--systemd-boot", EFI_BOOT, "--uki-stub", EFI_STUB, "-q",
    ]
    rr_iso = subprocess.run([ri_r, *iso_args_common, "-o", iso_r], capture_output=True, text=True)
    rb_iso = subprocess.run([ri_b, *iso_args_common, "-o", iso_b], capture_output=True, text=True)
    if rr_iso.returncode == 0 and rb_iso.returncode == 0:
        lr = sorted(subprocess.check_output(["xorriso", "-indev", iso_r, "-find"], stderr=subprocess.DEVNULL, text=True).splitlines())
        lb = sorted(subprocess.check_output(["xorriso", "-indev", iso_b, "-find"], stderr=subprocess.DEVNULL, text=True).splitlines())
        record(lr == lb, f"reciso ISO tree parity ({len(lb)} entries)")

        # Check .sha512 validity
        sha_line = open(f"{work}/blood.sha512").read().strip()
        actual_sha = hashlib.sha256()
        h512 = hashlib.sha512()
        with open(iso_b, "rb") as f:
            for chunk in iter(lambda: f.read(1 << 20), b""):
                h512.update(chunk)
        record(sha_line == f"{h512.hexdigest()}  blood.iso", "reciso .sha512 matches ISO")

        # Extract loader.conf and entries and compare byte-for-byte
        ext_r = f"{work}/ext-r"
        ext_b = f"{work}/ext-b"
        os.makedirs(ext_r, exist_ok=True)
        os.makedirs(ext_b, exist_ok=True)
        for iso_p, dst in [(iso_r, ext_r), (iso_b, ext_b)]:
            subprocess.run(["xorriso", "-osirrox", "on", "-indev", iso_p, "-extract", "/loader", f"{dst}/loader"],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
        same_loader = True
        for rel in ["loader.conf", "entries/blood-live.conf", "entries/blood-live-safe.conf", "entries/blood-emergency.conf"]:
            if open(f"{ext_r}/loader/{rel}").read() != open(f"{ext_b}/loader/{rel}").read():
                same_loader = False
        record(same_loader, "reciso loader.conf & entries/*.conf byte-identical")

        # --no-checksum removes stale .sha512
        rb_nc = subprocess.run([ri_b, *iso_args_common, "--no-checksum", "-o", iso_b], capture_output=True, text=True)
        record(rb_nc.returncode == 0 and not os.path.exists(f"{work}/blood.sha512"), "reciso --no-checksum removes stale .sha512")
    else:
        record(False, "reciso end-to-end ISO build", f"rust rc={rr_iso.returncode} {rr_iso.stderr!r} blood rc={rb_iso.returncode} {rb_iso.stderr!r}")

    print(f"Parity total: {passed} passed, {failed} failed\n")
    return passed, failed


def run_benchmarks(work):
    results = {"binaries": {}, "startup": {}, "workloads": {}}
    stripped_dir = f"{work}/stripped"
    os.makedirs(stripped_dir, exist_ok=True)

    print("=== BINARY SIZES ===")
    for t in TOOLS:
        r_bin = os.path.join(RUST_DIR, t)
        b_bin = os.path.join(BLOOD_DIR, t)
        b_strip = os.path.join(stripped_dir, t)
        shutil.copy2(b_bin, b_strip)
        subprocess.run(["strip", b_strip], check=True)
        r_sz = os.path.getsize(r_bin)
        b_sz = os.path.getsize(b_bin)
        bs_sz = os.path.getsize(b_strip)
        results["binaries"][t] = {"rust_bytes": r_sz, "blood_raw_bytes": b_sz, "blood_stripped_bytes": bs_sz}
        print(f"  {t:22s} rust={r_sz/1024:7.1f} KiB | blood_raw={b_sz/1024:7.1f} KiB | blood_stripped={bs_sz/1024:7.1f} KiB")

    print("\n=== COLD STARTUP (--version, 100 runs) & PEAK RSS ===")
    for t in TOOLS:
        r_bin = os.path.join(RUST_DIR, t)
        b_bin = os.path.join(BLOOD_DIR, t)
        rm, rp95 = time_cmd_runs([r_bin, "--version"], warmup=5, runs=100)
        bm, bp95 = time_cmd_runs([b_bin, "--version"], warmup=5, runs=100)
        _, _, r_rss = get_peak_rss_kib([r_bin, "--version"])
        _, _, b_rss = get_peak_rss_kib([b_bin, "--version"])
        results["startup"][t] = {
            "rust_median_ms": round(rm, 3), "rust_p95_ms": round(rp95, 3), "rust_rss_kib": r_rss,
            "blood_median_ms": round(bm, 3), "blood_p95_ms": round(bp95, 3), "blood_rss_kib": b_rss,
        }
        print(f"  {t:22s} rust={rm:.3f}ms (p95 {rp95:.3f}ms, {r_rss} KiB) | blood={bm:.3f}ms (p95 {bp95:.3f}ms, {b_rss} KiB)")

    print("\n=== WORKLOAD BENCHMARKS ===")

    # 1. rec-power: symlink shutdown -r +5
    rp_r_sym = f"{work}/sym/r/shutdown"
    rp_b_sym = f"{work}/sym/b/shutdown"
    rm, rp95 = time_cmd_runs([rp_r_sym, "-r", "+5", "maint"], warmup=5, runs=100)
    bm, bp95 = time_cmd_runs([rp_b_sym, "-r", "+5", "maint"], warmup=5, runs=100)
    results["workloads"]["rec_power_shutdown_dispatch"] = {
        "rust_median_ms": round(rm, 3), "rust_p95_ms": round(rp95, 3),
        "blood_median_ms": round(bm, 3), "blood_p95_ms": round(bp95, 3),
    }
    print(f"  rec-power shutdown -r +5 (100x): rust={rm:.3f}ms | blood={bm:.3f}ms")

    # 2. recguest: 20,000 sequential QMP requests over Unix socket
    N_REQ = 20000
    qmp_reqs = [
        b'{"execute":"guest-ping"}\n',
        b'{"execute":"guest-sync","arguments":{"id":123456}}\n',
        b'{"execute":"guest-sync-delimited","arguments":{"id":789012}}\n',
        b'{"execute":"guest-info"}\n',
    ]

    def bench_qmp(bin_path, tag):
        sp = f"{work}/bench-ga-{tag}.sock"
        srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        srv.bind(sp)
        srv.listen(1)
        proc = subprocess.Popen([bin_path, "--port", sp], stderr=subprocess.DEVNULL)
        conn, _ = srv.accept()
        # warmup
        for i in range(200):
            conn.sendall(qmp_reqs[i & 3])
            recv_line(conn)
        lats = []
        t_start = time.perf_counter_ns()
        for i in range(N_REQ):
            t0 = time.perf_counter_ns()
            conn.sendall(qmp_reqs[i & 3])
            recv_line(conn)
            lats.append((time.perf_counter_ns() - t0) / 1e3)  # microseconds
        total_s = (time.perf_counter_ns() - t_start) / 1e9
        rss = 0
        try:
            with open(f"/proc/{proc.pid}/status") as sf:
                for line in sf:
                    if line.startswith("VmHWM:"):
                        rss = int(line.split()[1])
        except OSError:
            pass
        conn.close()
        srv.close()
        proc.wait(timeout=5)
        return {
            "total_s": round(total_s, 4),
            "req_per_sec": round(N_REQ / total_s, 0),
            "mean_us": round(statistics.mean(lats), 2),
            "p99_us": round(pct(lats, 99), 2),
            "peak_rss_kib": rss,
        }

    qr = bench_qmp(os.path.join(RUST_DIR, "recguest"), "r")
    qb = bench_qmp(os.path.join(BLOOD_DIR, "recguest"), "b")
    results["workloads"]["recguest_qmp_20k"] = {"rust": qr, "blood": qb}
    print(f"  recguest QMP 20k reqs: rust={qr['req_per_sec']:.0f} req/s (mean {qr['mean_us']}us, p99 {qr['p99_us']}us, {qr['peak_rss_kib']} KiB) | blood={qb['req_per_sec']:.0f} req/s (mean {qb['mean_us']}us, p99 {qb['p99_us']}us, {qb['peak_rss_kib']} KiB)")

    # 3. release-key: 64 MiB sign & verify, 1 MiB verify 30x, age scrypt N=2^18 encrypt/decrypt
    rk_r = os.path.join(RUST_DIR, "levitate-release-key")
    rk_b = os.path.join(BLOOD_DIR, "levitate-release-key")
    plain_key = f"{work}/test.key"
    pub_file = f"{work}/test.pub"
    big_file = f"{work}/big-64m.bin"
    with open(big_file, "wb") as f:
        block = os.urandom(1 << 20)
        for _ in range(64):
            f.write(block)
    med_file = f"{work}/med-1m.bin"
    with open(med_file, "wb") as f:
        f.write(os.urandom(1 << 20))
    subprocess.run([rk_r, "sign", "--allow-plain-key", plain_key, med_file], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    rs64, _ = time_cmd_runs([rk_r, "sign", "--allow-plain-key", plain_key, big_file], warmup=1, runs=3)
    bs64, _ = time_cmd_runs([rk_b, "sign", "--allow-plain-key", plain_key, big_file], warmup=1, runs=3)
    rv64, _ = time_cmd_runs([rk_r, "verify", big_file, pub_file], warmup=1, runs=3)
    bv64, _ = time_cmd_runs([rk_b, "verify", big_file, pub_file], warmup=1, runs=3)
    rv1, _ = time_cmd_runs([rk_r, "verify", med_file, pub_file], warmup=2, runs=30)
    bv1, _ = time_cmd_runs([rk_b, "verify", med_file, pub_file], warmup=2, runs=30)
    _, _, rs64_rss = get_peak_rss_kib([rk_r, "sign", "--allow-plain-key", plain_key, big_file])
    _, _, bs64_rss = get_peak_rss_kib([rk_b, "sign", "--allow-plain-key", plain_key, big_file])
    results["workloads"]["release_key_sign_64m"] = {"rust_ms": round(rs64, 2), "blood_ms": round(bs64, 2), "rust_rss_kib": rs64_rss, "blood_rss_kib": bs64_rss}
    results["workloads"]["release_key_verify_64m"] = {"rust_ms": round(rv64, 2), "blood_ms": round(bv64, 2)}
    results["workloads"]["release_key_verify_1m"] = {"rust_ms": round(rv1, 2), "blood_ms": round(bv1, 2)}
    print(f"  release-key sign 64 MiB:   rust={rs64:.1f}ms ({rs64_rss} KiB) | blood={bs64:.1f}ms ({bs64_rss} KiB)")
    print(f"  release-key verify 64 MiB: rust={rv64:.1f}ms | blood={bv64:.1f}ms")
    print(f"  release-key verify 1 MiB:  rust={rv1:.2f}ms | blood={bv1:.2f}ms")

    # age scrypt N=2^18 encrypt + decrypt
    pw = "correct-horse-battery-staple"
    enc_r_t, enc_b_t, dec_r_t, dec_b_t = [], [], [], []
    for i in range(3):
        out_r = f"{work}/bench-r-{i}.age"
        out_b = f"{work}/bench-b-{i}.age"
        t0 = time.perf_counter()
        rc, _ = run_pty([rk_r, "encrypt", plain_key, "--out", out_r, "--name", "b"], [("New passphrase", pw), ("again:", pw)])
        assert rc == 0
        enc_r_t.append(time.perf_counter() - t0)
        t0 = time.perf_counter()
        rc, _ = run_pty([rk_b, "encrypt", plain_key, "--out", out_b, "--name", "b"], [("New passphrase", pw), ("again:", pw)])
        assert rc == 0
        enc_b_t.append(time.perf_counter() - t0)
        t0 = time.perf_counter()
        rc, _ = run_pty([rk_r, "public", out_r], [("Passphrase for", pw)])
        assert rc == 0
        dec_r_t.append(time.perf_counter() - t0)
        t0 = time.perf_counter()
        rc, _ = run_pty([rk_b, "public", out_b], [("Passphrase for", pw)])
        assert rc == 0
        dec_b_t.append(time.perf_counter() - t0)
    results["workloads"]["release_key_age_scrypt_18"] = {
        "rust_encrypt_s": round(statistics.median(enc_r_t), 3),
        "blood_encrypt_s": round(statistics.median(enc_b_t), 3),
        "rust_decrypt_s": round(statistics.median(dec_r_t), 3),
        "blood_decrypt_s": round(statistics.median(dec_b_t), 3),
    }
    print(f"  release-key age encrypt (N=2^18): rust={statistics.median(enc_r_t):.3f}s | blood={statistics.median(enc_b_t):.3f}s")
    print(f"  release-key age decrypt (N=2^18): rust={statistics.median(dec_r_t):.3f}s | blood={statistics.median(dec_b_t):.3f}s")

    # 4. recfstab live run on /
    rf_r, rf_b = os.path.join(RUST_DIR, "recfstab"), os.path.join(BLOOD_DIR, "recfstab")
    rf_rm, _ = time_cmd_runs([rf_r, "/"], warmup=2, runs=20)
    rf_bm, _ = time_cmd_runs([rf_b, "/"], warmup=2, runs=20)
    rf_rjm, _ = time_cmd_runs([rf_r, "/", "--json"], warmup=2, runs=20)
    rf_bjm, _ = time_cmd_runs([rf_b, "/", "--json"], warmup=2, runs=20)
    _, _, rf_rrss = get_peak_rss_kib([rf_r, "/"])
    _, _, rf_brss = get_peak_rss_kib([rf_b, "/"])
    results["workloads"]["recfstab_live_root"] = {
        "rust_plain_ms": round(rf_rm, 2), "blood_plain_ms": round(rf_bm, 2),
        "rust_json_ms": round(rf_rjm, 2), "blood_json_ms": round(rf_bjm, 2),
        "rust_rss_kib": rf_rrss, "blood_rss_kib": rf_brss,
    }
    print(f"  recfstab / plain (20x): rust={rf_rm:.2f}ms ({rf_rrss} KiB) | blood={rf_bm:.2f}ms ({rf_brss} KiB)")
    print(f"  recfstab / --json (20x): rust={rf_rjm:.2f}ms | blood={rf_bjm:.2f}ms")

    # 5. reciso: 32 MiB rootfs + 2 parallel UKIs + os-release + .sha512
    ri_r, ri_b = os.path.join(RUST_DIR, "reciso"), os.path.join(BLOOD_DIR, "reciso")
    kern32 = f"{work}/vmlinuz-b"
    initrd32 = f"{work}/initrd-b.img"
    rootfs32 = f"{work}/rootfs-32m.erofs"
    make_synthetic_kernel(kern32, 2 * 1024 * 1024)
    open(initrd32, "wb").write(b"INITRD" * 256 * 1024)
    with open(rootfs32, "wb") as f:
        block = os.urandom(1 << 20)
        for _ in range(32):
            f.write(block)
    iso_args = [
        "-k", kern32, "-i", initrd32, "-r", rootfs32, "-l", "BENCHISO",
        "--build-uki", "Normal::bench-live.efi",
        "--build-uki", "Emergency:emergency:bench-emergency.efi",
        "--os-name", "BloodOS", "--os-id", "bloodos", "--os-version", "0.1",
        "--systemd-boot", EFI_BOOT, "--uki-stub", EFI_STUB, "-q",
    ]
    ri_rt, ri_bt = [], []
    ri_rrss, ri_brss = 0, 0
    for i in range(3):
        _, dt, rss = get_peak_rss_kib([ri_r, *iso_args, "-o", f"{work}/br-{i}.iso"])
        ri_rt.append(dt / 1000.0)
        ri_rrss = max(ri_rrss, rss)
        _, dt, rss = get_peak_rss_kib([ri_b, *iso_args, "-o", f"{work}/bb-{i}.iso"])
        ri_bt.append(dt / 1000.0)
        ri_brss = max(ri_brss, rss)
    results["workloads"]["reciso_32m_2uki"] = {
        "rust_median_s": round(statistics.median(ri_rt), 3),
        "blood_median_s": round(statistics.median(ri_bt), 3),
        "rust_rss_kib": ri_rrss,
        "blood_rss_kib": ri_brss,
    }
    print(f"  reciso 32 MiB + 2 UKIs (3x): rust={statistics.median(ri_rt):.3f}s ({ri_rrss} KiB) | blood={statistics.median(ri_bt):.3f}s ({ri_brss} KiB)")

    return results


def main():
    with tempfile.TemporaryDirectory(prefix="blood-bench-") as work:
        passed, failed = run_parity(work)
        if failed > 0:
            print(f"Aborting benchmark: {failed} parity check(s) failed.")
            sys.exit(1)
        results = run_benchmarks(work)
        results["parity"] = {"passed": passed, "failed": failed}
        out_path = "/tmp/blood-bench-results.json"
        with open(out_path, "w") as f:
            json.dump(results, f, indent=2)
        print(f"\nSaved raw results to {out_path}")


if __name__ == "__main__":
    main()
