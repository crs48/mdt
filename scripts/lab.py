#!/usr/bin/env python3
"""Bounded local MDT experiments. No cloud provisioning or public network load."""
import argparse
import contextlib
import csv
import datetime as dt
import fcntl
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import signal
import statistics
import subprocess
import sys
import time
import tomllib
import uuid

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "output/lab"
SCENARIOS = ROOT / "tests/network"
SAMPLY = ROOT / ".local/tools/samply-0.13.1/samply-aarch64-apple-darwin/samply"


def command(args, **kwargs):
    return subprocess.check_output(args, cwd=ROOT, text=True, **kwargs).strip()


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n")


def fingerprint():
    paths = [ROOT / "Cargo.toml", ROOT / "Cargo.lock", Path(__file__), ROOT / "deploy/lab/Dockerfile"]
    paths.append(ROOT / "algorithms/morning.edn")
    paths += sorted((ROOT / "crates").rglob("*.rs"))
    paths += sorted((ROOT / "crates").rglob("Cargo.toml"))
    paths += sorted((ROOT / "vendor").rglob("*.rs"))
    paths += sorted((ROOT / "vendor").rglob("Cargo.toml"))
    paths += sorted(SCENARIOS.glob("*.toml"))
    digest = hashlib.sha256()
    for path in paths:
        digest.update(str(path.relative_to(ROOT)).encode())
        digest.update(path.read_bytes())
    return digest.hexdigest()


class RunBusy(RuntimeError):
    pass


@contextlib.contextmanager
def exclusive_run():
    OUTPUT.mkdir(parents=True, exist_ok=True)
    with (OUTPUT / "run.lock").open("w") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise RunBusy("Another local MDT lab run is active; skipped to avoid skewing results")
        yield


def directory_bytes(path):
    total = 0
    for p in path.rglob("*"):
        try:
            if p.is_file() and not p.is_symlink():
                total += p.stat().st_size
        except FileNotFoundError:
            pass  # Atomic blob replacement/removal can race this measurement.
    return total


def execute(args, log, timeout, monitor=None, disk_limit=None):
    """Kill only this child process group on timeout, cancellation, or disk ceiling."""
    start = time.monotonic()
    with log.open("w") as output:
        process = subprocess.Popen(args, cwd=ROOT, stdout=output, stderr=subprocess.STDOUT, start_new_session=True)
        next_check = start
        try:
            while process.poll() is None:
                now = time.monotonic()
                if now - start > timeout:
                    raise TimeoutError(f"Command exceeded {timeout}s; see {log}")
                if monitor and now >= next_check:
                    used = monitor() if callable(monitor) else directory_bytes(monitor)
                    if used > disk_limit:
                        raise RuntimeError(f"Lab exceeded {disk_limit // 1048576} MiB disk budget")
                    next_check = now + 5
                time.sleep(0.2)
            return process.returncode
        finally:
            if process.poll() is None:
                os.killpg(process.pid, signal.SIGTERM)
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    os.killpg(process.pid, signal.SIGKILL)
                    process.wait()


def artifact_identity(netem):
    if netem:
        return command(["docker", "image", "inspect", "mdt-lab:local", "--format", "{{.Id}}"])
    return hashlib.sha256((ROOT / "target/lab/mdt-lab").read_bytes()).hexdigest()


def build(netem, no_build):
    source = fingerprint()
    marker = OUTPUT / ("docker-build.json" if netem else "native-build.json")
    if no_build:
        if not marker.exists() or json.loads(marker.read_text())["source"] != source:
            raise RuntimeError("Build fingerprint changed or missing; run without --no-build")
        if json.loads(marker.read_text()).get("artifact") != artifact_identity(netem):
            raise RuntimeError("Built artifact changed; run without --no-build")
        return source
    print("Building isolated Linux lab…" if netem else "Building optimized lab with profiling symbols…", flush=True)
    if netem:
        args = ["docker", "build", "-f", "deploy/lab/Dockerfile", "-t", "mdt-lab:local", "."]
    else:
        args = ["cargo", "build", "--locked", "--profile", "lab", "-p", "mdt-lab"]
    log = OUTPUT / ("docker-build.log" if netem else "native-build.log")
    if execute(args, log, 1800):
        raise RuntimeError(f"Build failed; see {log}")
    if fingerprint() != source:
        raise RuntimeError("Code changed during the build; rerun for a consistent source fingerprint")
    write_json(marker, {"source": source, "artifact": artifact_identity(netem)})
    return source


def environment(source, scenario, netem, profiled):
    return {
        "format": "mdt.lab.run.v1", "git_revision": command(["git", "rev-parse", "HEAD"]),
        "source_fingerprint": source,
        "scenario_sha256": hashlib.sha256(scenario.read_bytes()).hexdigest(),
        "system": platform.system(), "machine": platform.machine(), "os_release": platform.release(),
        "load_average_at_start": os.getloadavg(),
        "cpu_count": os.cpu_count(), "build_profile": "lab", "profiled": profiled,
        "hardware": command(["sysctl", "-n", "machdep.cpu.brand_string", "hw.memsize"]) if sys.platform == "darwin" else platform.processor(),
        "backend": "netem" if netem else "loopback",
        "rustc": command(["rustc", "--version"]),
        "started_at_utc": dt.datetime.now(dt.timezone.utc).isoformat(),
    }


def parse_resources(path, linux):
    if not path.exists():
        return {}
    raw = path.read_text()
    pattern = r"Maximum resident set size \(kbytes\):\s*(\d+)" if linux else r"(\d+)\s+maximum resident set size"
    found = re.search(pattern, raw)
    return {"peak_rss_bytes": int(found[1]) * (1024 if linux else 1)} if found else {}


def run_one(args, scenario, source):
    config = tomllib.loads(scenario.read_text())
    netem = config["backend"] == "netem"
    if netem and args.profile:
        raise RuntimeError("Use a native scenario for sampling profiles; netem still records resource metrics")
    run_id = dt.datetime.now(dt.timezone.utc).strftime("%Y%m%dT%H%M%SZ") + "-" + uuid.uuid4().hex[:8]
    run = OUTPUT / run_id
    run.mkdir()
    shutil.copyfile(scenario, run / "scenario.toml")
    scenario = run / "scenario.toml"
    metadata = environment(source, scenario, netem, args.profile)
    container = "mdt-lab-" + uuid.uuid4().hex[:12]
    if netem:
        metadata["docker_runtime"] = command(["docker", "version", "--format", "{{.Server.Version}} {{.Server.Os}} {{.Server.Arch}} {{.Server.KernelVersion}}" ])
        metadata["container_limits"] = "4 CPUs; 4 GiB; 1024 PIDs; native Linux filesystem"
        metadata["image_id"] = command(["docker", "image", "inspect", "mdt-lab:local", "--format", "{{.Id}}"])
        argv = ["docker", "run", "--name", container, "--label", "mdt.lab=true", "--network", "none", "--user", f"{os.getuid()}:{os.getgid()}",
                "--cap-add", "NET_ADMIN", "--security-opt", "seccomp=unconfined", "--security-opt", "systempaths=unconfined", "--memory", "4g", "--cpus", "4", "--pids-limit", "1024",
                "--mount", f"type=bind,src={scenario},dst=/scenario.toml,readonly",
                "--entrypoint", "sh", "mdt-lab:local", "-c",
                "mkdir /tmp/mdt-lab && exec /usr/bin/time -v -o /tmp/mdt-lab/resources.txt /usr/local/bin/mdt-lab /scenario.toml /tmp/mdt-lab"]
        def monitor():
            usage = subprocess.run(["docker", "exec", container, "du", "-sk", "/tmp/mdt-lab"], capture_output=True, text=True, timeout=5)
            return int(usage.stdout.split()[0]) * 1024 if usage.returncode == 0 else 0
    else:
        monitor = run
        binary = ROOT / "target/lab/mdt-lab"
        metadata["binary_sha256"] = hashlib.sha256(binary.read_bytes()).hexdigest()
        argv = [str(binary), str(scenario), str(run)]
        if args.profile:
            profiler = Path(args.profiler or shutil.which("samply") or SAMPLY)
            if not profiler.is_file():
                raise RuntimeError("Install samply or pass --profiler PATH; see docs/LOCAL_TESTING.md")
            metadata["profiler_version"] = command([str(profiler), "--version"])
            argv = [str(profiler), "record", "--save-only", "--unstable-presymbolicate", "--rate", "99", "-o", str(run / "profile.json.gz"), "--", *argv]
        argv = ["/usr/bin/time", "-l" if sys.platform == "darwin" else "-v", "-o", str(run / "resources.txt"), *argv]
    metadata["regression_checks"] = getattr(args, "checks", None)
    write_json(run / "environment.json", metadata)
    print(f"Running {config['name']}: {run}", flush=True)
    start = time.monotonic()
    failure = None
    interrupted = False
    try:
        code = execute(argv, run / "process.log", min(config["timeout_seconds"], 7200) + 60, monitor, args.disk_limit_mib * 1048576)
    except KeyboardInterrupt:
        code, failure, interrupted = 130, "Run interrupted", True
    except (RuntimeError, TimeoutError, subprocess.TimeoutExpired) as error:
        code, failure = 1, str(error)
    finally:
        if netem:
            try:
                subprocess.run(["docker", "stop", "-t", "3", container], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=15)
                exported = subprocess.run(["docker", "cp", container + ":/tmp/mdt-lab/.", str(run)], capture_output=True, text=True, timeout=60)
                if exported.returncode:
                    failure = f"Artifact export failed; stopped container retained: {container}. " + exported.stderr
                else:
                    subprocess.run(["docker", "rm", "-f", container], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=30)
            except subprocess.TimeoutExpired:
                subprocess.run(["docker", "kill", container], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=15)
                failure = f"Container cleanup/export timed out; inspect {container}"
    result_file = run / "result.json"
    result = json.loads(result_file.read_text()) if result_file.exists() else {"status": "failed", "error": "No result; inspect process.log"}
    passed = code == 0 and failure is None and result.get("status") == "passed"
    if args.profile and not (run / "profile.json.gz").is_file():
        passed, failure = False, "Sampling profile was not captured"
    summary = {"format": "mdt.lab.summary.v1", "status": "passed" if passed else "failed", "environment": metadata,
               "wall_seconds": time.monotonic() - start, "exit_code": code, "failure": failure,
               "resources": parse_resources(run / "resources.txt", netem or sys.platform != "darwin"), "result": result}
    warnings = anomaly_report(summary, run)
    write_json(run / "warnings.json", warnings)
    summary["warnings"] = warnings
    write_json(run / "summary.json", summary)
    update_history()
    if passed and not args.keep_profiles and (run / "mdt-lab.marker").is_file():
        shutil.rmtree(run / "profiles", ignore_errors=False)
    print(json.dumps({"status": summary["status"], "artifacts": str(run), "fetch_p95_ms": result.get("fetch_p95_ms"), **summary["resources"]}), flush=True)
    if interrupted:
        raise KeyboardInterrupt
    return passed, run


COHORT = ["scenario_sha256", "system", "machine", "hardware", "os_release", "cpu_count", "build_profile", "backend", "profiled", "profiler_version", "rustc", "docker_runtime", "container_limits"]


def cohort(row):
    return tuple(row["environment"].get(field) for field in COHORT)


def metrics(row):
    result = row["result"]
    values = {name: result.get(name) for name in ["setup_ms", "transfer_ms", "fetch_p50_ms", "fetch_p95_ms", "recovery_ms", "total_ms"]}
    # Include teardown and profiler/finalization overhead, which phase timings omit.
    if isinstance(row.get("wall_seconds"), (int, float)):
        values["process_wall_ms"] = row["wall_seconds"] * 1000
    values["peak_rss_bytes"] = row["resources"].get("peak_rss_bytes")
    return {name: value for name, value in values.items() if isinstance(value, (int, float))}


def deviations(candidate, history):
    """Robust rolling baseline; flag changes for review, never label them proof."""
    compatible = [row for row in history if row["status"] == "passed" and cohort(row) == cohort(candidate)][-10:]
    alerts = []
    if candidate["status"] != "passed":
        return {"baseline_runs": len(compatible), "alerts": [{"kind": "run_failure", "error": candidate.get("failure") or candidate["result"].get("error")}]}
    if len(compatible) >= 3:
        for name, value in metrics(candidate).items():
            previous = [metrics(row)[name] for row in compatible if name in metrics(row)]
            if len(previous) < 3:
                continue
            median = statistics.median(previous)
            mad = statistics.median(abs(x - median) for x in previous)
            floor = 16 * 1048576 if name == "peak_rss_bytes" else 20
            boundary = max(median * 0.25, 3 * 1.4826 * mad, floor)
            if abs(value - median) > boundary:
                alerts.append({"metric": name, "direction": "regression" if value > median else "improvement", "value": value,
                               "baseline_median": median, "baseline_mad": mad, "change_fraction": value / median - 1 if median else None})
    return {"baseline_runs": len(compatible), "alerts": alerts, "note": "Requires 3 comparable passing runs. Threshold: max(25%, 3 robust standard deviations, absolute floor). Reproduce before attributing a change to code."}


def anomaly_report(candidate, current):
    history = []
    for path in sorted(OUTPUT.glob("*/summary.json")):
        if path.parent == current:
            continue
        try:
            history.append(json.loads(path.read_text()))
        except (OSError, ValueError):
            continue
    report = deviations(candidate, history)
    if report["alerts"]:
        print("REVIEW: " + json.dumps(report["alerts"]), flush=True)
    return report


def load_summaries(path):
    path = Path(path)
    if path.is_dir():
        path /= "summary.json"
    value = json.loads(path.read_text())
    if "runs" in value:
        return [json.loads(Path(p).read_text()) for p in value["runs"]]
    return [value]


def compare(before, after, threshold):
    base, new = load_summaries(before), load_summaries(after)
    if any(row["status"] != "passed" for row in base + new):
        raise RuntimeError("Correctness failed; performance comparisons require passing runs")
    if len({cohort(row) for row in base + new}) != 1:
        raise RuntimeError("Incompatible scenario, environment, backend, or profiling mode")
    changes = {}
    for metric in ["setup_ms", "fixture_ms", "transfer_ms", "fetch_p50_ms", "fetch_p95_ms", "fetch_p99_ms", "recovery_ms", "total_ms"]:
        old = statistics.median(row["result"][metric] for row in base)
        value = statistics.median(row["result"][metric] for row in new)
        changes[metric] = {"baseline": old, "candidate": value, "change_fraction": value / old - 1 if old else None}
    suspected = [name for name, value in changes.items() if value["change_fraction"] is not None and value["change_fraction"] > threshold]
    print(json.dumps({"baseline_runs": len(base), "candidate_runs": len(new), "metrics": changes, "needs_review": suspected,
                      "note": "Timing changes are signals, not proof. Repeat at least 3 times on an otherwise idle host."}, indent=2))
    return 2 if suspected else 0


def check_tests():
    directory = OUTPUT / "checks" / (dt.datetime.now(dt.timezone.utc).strftime("%Y%m%dT%H%M%SZ") + "-" + uuid.uuid4().hex[:8])
    directory.mkdir(parents=True)
    results = []
    steps = [
        [sys.executable, "-m", "unittest", "discover", "-s", "tests/network", "-p", "test_*.py"],
        ["cargo", "test", "--locked", "-p", "mdt-lab"],
        ["cargo", "test", "--locked", "-p", "mdt-net", "--lib", "--test", "replication", "--test", "selection"],
        ["cargo", "test", "--locked", "-p", "mdt-api", "--test", "peer_selection"],
    ]
    for i, step in enumerate(steps):
        log = directory / f"regression-{i}.log"
        print("Checking " + " ".join(step), flush=True)
        started = time.monotonic()
        try:
            code = execute(step, log, 900)
        except (RuntimeError, TimeoutError, KeyboardInterrupt) as error:
            results.append({"command": step, "error": str(error) or "Interrupted"})
            write_json(directory / "summary.json", {"status": "failed", "steps": results})
            raise
        results.append({"command": step, "exit_code": code, "wall_seconds": time.monotonic() - started})
        write_json(directory / "summary.json", {"status": "failed" if code else "running", "steps": results})
        if code:
            raise RuntimeError(f"Regression tests failed; see {log}")
    write_json(directory / "summary.json", {"status": "passed", "steps": results})
    return str(directory)


def update_history():
    rows = []
    for path in sorted(OUTPUT.glob("*/summary.json")):
        try:
            row = json.loads(path.read_text())
            rows.append({"run": path.parent.name, "utc": row["environment"]["started_at_utc"],
                         "status": row["status"], "scenario": row["result"].get("scenario", {}).get("name", "unknown"),
                         "profiled": row["environment"]["profiled"], "source": row["environment"]["source_fingerprint"],
                         **metrics(row), "warnings": len(row.get("warnings", {}).get("alerts", []))})
        except (OSError, ValueError, KeyError):
            continue
    fields = ["run", "utc", "status", "scenario", "profiled", "source", "setup_ms", "transfer_ms", "fetch_p50_ms", "fetch_p95_ms", "recovery_ms", "total_ms", "process_wall_ms", "peak_rss_bytes", "warnings"]
    with (OUTPUT / "history.csv").open("w", newline="") as file:
        writer = csv.DictWriter(file, fieldnames=fields)
        writer.writeheader()
        writer.writerows(rows)
    lines = ["# MDT profiling history", "", "All raw artifacts are retained. Compare matching cohorts; warnings need investigation.", "",
             "| Run (UTC) | Scenario | Profile | Status | Process time s | Fetch p95 ms | Peak MiB | Flags |", "| --- | --- | --- | --- | --- | --- | --- | --- |"]
    for row in reversed(rows):
        profile = f"[saved]({row['run']}/profile.json.gz)" if row["profiled"] and (OUTPUT / row["run"] / "profile.json.gz").exists() else "—"
        p95 = f"{row['fetch_p95_ms']:.1f}" if "fetch_p95_ms" in row else "—"
        memory = f"{row['peak_rss_bytes'] / 1048576:.1f}" if "peak_rss_bytes" in row else "—"
        duration = f"{row['process_wall_ms'] / 1000:.2f}" if "process_wall_ms" in row else "—"
        lines.append(f"| [{row['run']}]({row['run']}/summary.json) | {row['scenario']} | {profile} | {row['status']} | {duration} | {p95} | {memory} | [{row['warnings']}]({row['run']}/warnings.json) |")
    (OUTPUT / "HISTORY.md").write_text("\n".join(lines) + "\n")


def watcher_pid():
    try:
        pid = int((OUTPUT / "watch.pid").read_text())
        argv = command(["ps", "-p", str(pid), "-o", "command="])
        return pid if str(Path(__file__).resolve()) + " watch --profile" in argv else None
    except (OSError, ValueError, subprocess.CalledProcessError):
        return None


def manage_watcher(action):
    OUTPUT.mkdir(parents=True, exist_ok=True)
    pid = watcher_pid()
    if action == "watch-start" and not pid:
        with (OUTPUT / "watch.log").open("a") as log:
            process = subprocess.Popen([sys.executable, str(Path(__file__).resolve()), "watch", "--profile"],
                                       cwd=ROOT, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
        write_json(OUTPUT / "watch.pid", process.pid)
        time.sleep(0.3)
        if process.poll() is not None:
            raise RuntimeError(f"Watcher failed to start; see {OUTPUT / 'watch.log'}")
        pid = process.pid
    elif action == "watch-stop" and pid:
        # SIGINT reaches Python's cleanup, which terminates its own child run.
        os.kill(pid, signal.SIGINT)
        for _ in range(60):
            if not watcher_pid():
                break
            time.sleep(0.2)
        else:
            raise RuntimeError("Watcher is still stopping; inspect watch.log")
        (OUTPUT / "watch.pid").unlink(missing_ok=True)
        pid = None
    print(json.dumps({"watching": bool(pid), "pid": pid, "log": str(OUTPUT / "watch.log")}))
    return 0


def run_batch(args, scenario, config):
    with exclusive_run():
        if args.action in ["check", "daily", "watch"]:
            args.checks = check_tests()
        source = build(config["backend"] == "netem", args.no_build)
        runs, passed = [], True
        modes = [False] * 3 + [True] if args.action == "daily" else [args.profile] * args.repeat
        for profiled in modes:
            args.profile = profiled
            okay, run = run_one(args, scenario, source)
            runs.append(str(run / "summary.json"))
            passed = passed and okay
            if not okay:
                break
        batch = OUTPUT / (Path(runs[0]).parent.name + "-batch.json")
        write_json(batch, {"status": "passed" if passed else "failed", "runs": runs})
        print(f"Comparison batch: {batch}", flush=True)
        return passed, source


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="action", required=True)
    for name in ["watch-start", "watch-stop", "watch-status"]:
        sub.add_parser(name)
    for name in ["quick", "stress", "soak", "netem", "check", "daily", "watch"]:
        p = sub.add_parser(name)
        p.add_argument("--scenario", type=Path)
        p.add_argument("--repeat", type=int, default=1, choices=range(1, 21))
        p.add_argument("--no-build", action="store_true")
        p.add_argument("--profile", action="store_true")
        p.add_argument("--profiler")
        p.add_argument("--keep-profiles", action="store_true")
        p.add_argument("--disk-limit-mib", type=int, default=2048)
    p = sub.add_parser("compare")
    p.add_argument("baseline")
    p.add_argument("candidate")
    p.add_argument("--threshold", type=float, default=0.2)
    args = parser.parse_args()
    if args.action == "compare":
        return compare(args.baseline, args.candidate, args.threshold)
    if args.action.startswith("watch-"):
        return manage_watcher(args.action)
    if not 64 <= args.disk_limit_mib <= 20480:
        parser.error("Disk limit must be 64..20480 MiB")
    scenario = (args.scenario or SCENARIOS / (args.action if args.action in ["stress", "soak", "netem"] else "quick")).with_suffix(".toml").resolve()
    config = tomllib.loads(scenario.read_text())
    if config.get("backend") not in ["loopback", "netem"] or not 1 <= config.get("timeout_seconds", 0) <= 7200:
        parser.error("Invalid backend or timeout")
    if args.action != "watch":
        passed, _ = run_batch(args, scenario, config)
        return 0 if passed else 1
    OUTPUT.mkdir(parents=True, exist_ok=True)
    with (OUTPUT / "watch.lock").open("w") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise RuntimeError("A source watcher is already active")
        previous = None
        print("Watching Rust sources and scenarios; testing and profiling after 10 seconds of stable code.", flush=True)
        while True:
            current = fingerprint()
            if current != previous:
                time.sleep(10)
                if fingerprint() != current:
                    continue
                try:
                    _, previous = run_batch(args, scenario, config)
                except RunBusy:
                    pass  # Retry after the daily/manual run releases its lock.
                except (RuntimeError, TimeoutError) as error:
                    print(f"Watch run failed: {error}", flush=True)
                    previous = current  # Retry on the next edit, including edits during a build.
                print("Watching for the next source change.", flush=True)
            time.sleep(3)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyboardInterrupt:
        print("Lab stopped.", file=sys.stderr)
        sys.exit(130)
    except Exception as error:
        print(f"Lab error: {error}", file=sys.stderr)
        sys.exit(1)
