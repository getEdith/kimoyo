#!/usr/bin/env python3
import json
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path


def usage():
    sys.stderr.write("usage: scripts/bench-tools.py <kimoyo binary> <fixtures folder> [report.json]\n")
    sys.exit(2)


def main():
    if len(sys.argv) < 3:
        usage()
    kimoyo = str(Path(sys.argv[1]).resolve())
    fixtures = Path(sys.argv[2]).resolve()
    report_path = Path(sys.argv[3]) if len(sys.argv) > 3 else None
    tools = json.loads(subprocess.run([kimoyo, "list", "--json"], capture_output=True, text=True, check=True).stdout)
    with tempfile.TemporaryDirectory() as folder:
        work = Path(folder) / "work"
        shutil.copytree(fixtures, work)
        (work / "out").mkdir(exist_ok=True)
        server = subprocess.Popen([kimoyo, "mcp"], cwd=work, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        counter = 0

        def call(name, arguments):
            nonlocal counter
            counter += 1
            message = {"jsonrpc": "2.0", "id": counter, "method": "tools/call",
                       "params": {"name": "run_tool", "arguments": {"name": name, "arguments": arguments}}}
            started = time.perf_counter()
            server.stdin.write(json.dumps(message) + "\n")
            server.stdin.flush()
            reply = json.loads(server.stdout.readline())
            return (time.perf_counter() - started) * 1000, reply.get("result", {})

        results = []
        for tool in tools:
            if tool.get("terminal") or tool.get("device"):
                continue
            described = json.loads(subprocess.run([kimoyo, "describe", tool["name"], "--json"], capture_output=True, text=True, check=True).stdout)
            for example in described.get("examples", []):
                shutil.rmtree(work / "out", ignore_errors=True)
                (work / "out").mkdir()
                wall, result = call(tool["name"], example["arguments"])
                structured = result.get("structuredContent") or {}
                results.append({
                    "tool": tool["name"],
                    "category": tool["category"],
                    "example": example["title"],
                    "ok": not result.get("isError", True),
                    "elapsed_ms": structured.get("elapsed_ms"),
                    "round_trip_ms": round(wall, 2),
                })
        server.stdin.close()
        server.wait()
    succeeded = [item for item in results if item["ok"] and item["elapsed_ms"] is not None]
    per_tool = {}
    for item in succeeded:
        per_tool.setdefault(item["tool"], []).append(item["elapsed_ms"])
    medians = {name: statistics.median(values) for name, values in per_tool.items()}
    values = sorted(medians.values())

    def percentile(fraction):
        return values[min(len(values) - 1, int(round(fraction * (len(values) - 1))))]

    by_category = {}
    for item in succeeded:
        by_category.setdefault(item["category"], {})[item["tool"]] = medians[item["tool"]]
    summary = {
        "tools_measured": len(values),
        "examples_run": len(results),
        "examples_failed": [f'{item["tool"]}: {item["example"]}' for item in results if not item["ok"]],
        "mean_ms": round(statistics.mean(values), 2),
        "median_ms": round(statistics.median(values), 2),
        "p90_ms": round(percentile(0.9), 2),
        "p99_ms": round(percentile(0.99), 2),
        "under_10ms": sum(1 for value in values if value < 10),
        "under_100ms": sum(1 for value in values if value < 100),
        "under_1s": sum(1 for value in values if value < 1000),
        "slowest": sorted(({"tool": name, "ms": round(ms, 1)} for name, ms in medians.items()), key=lambda row: -row["ms"])[:15],
        "by_category": {category: {"tools": len(rows), "median_ms": round(statistics.median(rows.values()), 2), "mean_ms": round(statistics.mean(rows.values()), 2)} for category, rows in sorted(by_category.items())},
    }
    text = json.dumps({"summary": summary, "results": results}, indent=2) + "\n"
    if report_path:
        report_path.write_text(text)
    sys.stdout.write(json.dumps(summary, indent=2) + "\n")


if __name__ == "__main__":
    main()
