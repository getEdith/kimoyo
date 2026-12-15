#!/usr/bin/env python3
import json
import math
import re
import subprocess
import sys
import time
from pathlib import Path

SECONDS = 10
RATE = 25

CLIPS = {
    "screen-static": (
        "color=c=0xf2f3f5:s=1920x1080:r=25,"
        "drawbox=x=0:y=0:w=1920:h=64:color=0x2b2f36:t=fill,"
        "drawbox=x=0:y=64:w=320:h=1016:color=0xe4e6ea:t=fill,"
        "drawbox=x=380:y=120:w=1460:h=180:color=0xffffff:t=fill,"
        "drawbox=x=380:y=340:w=700:h=640:color=0xffffff:t=fill,"
        "drawbox=x=1140:y=340:w=700:h=640:color=0xffffff:t=fill,"
        "drawgrid=x=400:y=360:w=660:h=24:t=2:color=0xc8ccd2,"
        "drawbox=x=420:y=160:w=4:h=40:color=0x1f6feb:t=fill:enable='lt(mod(t,1),0.5)'"
    ),
    "screen-scroll": (
        "testsrc2=s=1920x4320:r=1:d=1,loop=loop=-1:size=1:start=0,fps=25,"
        "crop=w=1920:h=1080:x=0:y='min(t*300,3240)'"
    ),
    "camera-motion": (
        "mandelbrot=s=2880x1620:r=25:end_pts=1:maxiter=256,"
        "loop=loop=-1:size=1:start=0,"
        "crop=w=1920:h=1080:x='480+420*sin(t*0.9)':y='270+240*sin(t*0.6)',"
        "noise=alls=3:allf=t"
    ),
    "camera-grain": (
        "mandelbrot=s=2880x1620:r=25:end_pts=1:maxiter=256,"
        "loop=loop=-1:size=1:start=0,"
        "crop=w=1920:h=1080:x='480+420*sin(t*0.9)':y='270+240*sin(t*0.6)',"
        "noise=alls=18:allf=t"
    ),
    "animation": "mandelbrot=s=1280x720:r=25:maxiter=512",
}

KIMOYO_POINTS = ["best", "high", "medium", "low"]
FFMPEG_POINTS = [18, 22, 26, 31]


def usage():
    sys.stderr.write(
        "usage:\n"
        "  scripts/quality.py corpus <dir>\n"
        "  scripts/quality.py sweep <dir> <log.jsonl> <label> <kimoyo binary | ffmpeg> [clip ...]\n"
        "  scripts/quality.py bdrate <reference label> <log.jsonl> [log.jsonl ...]\n"
    )
    sys.exit(2)


def run(command):
    subprocess.run(command, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def corpus(directory):
    directory.mkdir(parents=True, exist_ok=True)
    for name, source in CLIPS.items():
        target = directory / f"{name}.mp4"
        if target.exists():
            continue
        run([
            "ffmpeg", "-v", "error", "-nostdin", "-y",
            "-f", "lavfi", "-i", source,
            "-t", str(SECONDS), "-r", str(RATE),
            "-c:v", "libx264", "-preset", "ultrafast", "-qp", "0", "-pix_fmt", "yuv420p",
            str(target),
        ])
        print(f"{name}: {target.stat().st_size} bytes")


def psnr(encoded, source):
    result = subprocess.run(
        ["ffmpeg", "-nostdin", "-i", str(encoded), "-i", str(source), "-lavfi", "psnr", "-f", "null", "-"],
        capture_output=True, text=True, check=True,
    )
    found = re.findall(r"average:([0-9.]+)", result.stderr)
    if not found:
        raise SystemExit(f"no PSNR for {encoded}")
    return float(found[-1])


def encode(encoder, source, point, output):
    if encoder == "ffmpeg":
        command = [
            "ffmpeg", "-v", "error", "-nostdin", "-y", "-i", str(source),
            "-c:v", "libx264", "-preset", "medium", "-crf", str(point), "-pix_fmt", "yuv420p", str(output),
        ]
    else:
        command = [encoder, "video-compress", str(source), "--quality", point, "--output", str(output), "--overwrite"]
    started = time.monotonic()
    run(command)
    return time.monotonic() - started


def sweep(directory, log, label, encoder, clips):
    points = FFMPEG_POINTS if encoder == "ffmpeg" else KIMOYO_POINTS
    output = directory / f".quality-{label}.mp4"
    with log.open("a") as sink:
        for clip in clips or list(CLIPS):
            source = directory / f"{clip}.mp4"
            for point in points:
                seconds = encode(encoder, source, point, output)
                row = {
                    "clip": clip,
                    "label": label,
                    "point": point,
                    "bytes": output.stat().st_size,
                    "psnr": psnr(output, source),
                    "seconds": round(seconds, 2),
                }
                sink.write(json.dumps(row) + "\n")
                sink.flush()
                print(f"{clip} {label} {point}: {row['bytes']} bytes, {row['psnr']:.2f} dB, {row['seconds']} s")
    output.unlink(missing_ok=True)


def solve(matrix, vector):
    size = len(vector)
    rows = [row[:] + [vector[index]] for index, row in enumerate(matrix)]
    for column in range(size):
        pivot = max(range(column, size), key=lambda row: abs(rows[row][column]))
        rows[column], rows[pivot] = rows[pivot], rows[column]
        for row in range(size):
            if row != column:
                factor = rows[row][column] / rows[column][column]
                rows[row] = [a - factor * b for a, b in zip(rows[row], rows[column])]
    return [rows[index][size] / rows[index][index] for index in range(size)]


def fit(points):
    degree = min(3, len(points) - 1)
    matrix = [[sum(p ** (i + j) for p, _ in points) for j in range(degree + 1)] for i in range(degree + 1)]
    vector = [sum(math.log(rate) * p ** i for p, rate in points) for i in range(degree + 1)]
    return solve(matrix, vector)


def integral(coefficients, low, high):
    return sum(c * (high ** (i + 1) - low ** (i + 1)) / (i + 1) for i, c in enumerate(coefficients))


def bd_rate(reference, test):
    low = max(min(p for p, _ in reference), min(p for p, _ in test))
    high = min(max(p for p, _ in reference), max(p for p, _ in test))
    if high <= low:
        return None
    difference = integral(fit(test), low, high) - integral(fit(reference), low, high)
    return (math.exp(difference / (high - low)) - 1) * 100


def bdrate(reference, logs):
    curves = {}
    seconds = {}
    for log in logs:
        for line in log.read_text().splitlines():
            row = json.loads(line)
            curves.setdefault(row["clip"], {}).setdefault(row["label"], []).append((row["psnr"], row["bytes"]))
            seconds.setdefault(row["clip"], {}).setdefault(row["label"], []).append(row["seconds"])
    for clip, labels in curves.items():
        if reference not in labels:
            continue
        base = sum(seconds[clip][reference])
        for label, points in labels.items():
            if label == reference:
                continue
            value = bd_rate(labels[reference], points)
            shown = "no overlap" if value is None else f"{value:+.1f}%"
            print(f"{clip:14s} {label} vs {reference}: {shown}, time {sum(seconds[clip][label]) / base:.2f}x")


def main():
    if len(sys.argv) < 3:
        usage()
    command = sys.argv[1]
    if command == "corpus" and len(sys.argv) == 3:
        corpus(Path(sys.argv[2]))
    elif command == "sweep" and len(sys.argv) >= 6:
        sweep(Path(sys.argv[2]), Path(sys.argv[3]), sys.argv[4], sys.argv[5], sys.argv[6:])
    elif command == "bdrate" and len(sys.argv) >= 4:
        bdrate(sys.argv[2], [Path(path) for path in sys.argv[3:]])
    else:
        usage()


if __name__ == "__main__":
    main()
