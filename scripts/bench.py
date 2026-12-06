#!/usr/bin/env python3
import json
import os
import platform
import re
import shutil
import statistics
import subprocess
import sys
import tarfile
import tempfile
import time
import zipfile
from datetime import date
from pathlib import Path

RUNS = 3


def usage():
    sys.stderr.write("usage: scripts/bench.py <kimoyo binary> [output.json]\n")
    sys.exit(2)


def peak_flag():
    return ["-l"] if platform.system() == "Darwin" else ["-v"]


def measure(command, cwd):
    walls = []
    peaks = []
    for _ in range(RUNS):
        out = Path(cwd) / "out"
        shutil.rmtree(out, ignore_errors=True)
        out.mkdir()
        started = time.perf_counter()
        result = subprocess.run(
            ["/usr/bin/time", *peak_flag(), *command],
            cwd=cwd,
            capture_output=True,
            text=True,
        )
        walls.append(time.perf_counter() - started)
        if result.returncode != 0:
            raise RuntimeError(f"{' '.join(command)} failed: {result.stderr.strip()[:300]}")
        match = re.search(r"(\d+)\s+maximum resident set size", result.stderr) or re.search(
            r"Maximum resident set size \(kbytes\): (\d+)", result.stderr
        )
        if match:
            value = int(match.group(1))
            peaks.append(value / 1048576 if platform.system() == "Darwin" else value / 1024)
    return round(statistics.median(walls) * 1000, 1), round(max(peaks) if peaks else 0, 1)


def make_fixtures(kimoyo, root):
    def run(*args):
        subprocess.run([kimoyo, *args], cwd=root, check=True, capture_output=True)

    run("noise-texture", "--kind", "clouds", "--width", "3840", "--height", "2160", "--color", "-o", "photo4k.jpg")
    shots = root / "shots"
    shots.mkdir()
    for index in range(20):
        shutil.copy(root / "photo4k.jpg", shots / f"photo{index:02}.jpg")
    lines = "".join(f"Line {n}: the quick brown fox jumps over the lazy dog.\n" for n in range(1, 12001))
    (root / "long.txt").write_text(lines)
    run("text-to-pdf", "--text-file", "long.txt", "-o", "big.pdf")
    run("tone-generator", "--frequency", "440", "--duration", "180", "-o", "tone.wav")
    run("audio-converter", "tone.wav", "--format", "flac", "-o", "tone.flac")
    run("mock-data", "--dataset", "users", "--count", "100000", "--format", "csv", "-o", "users.csv")
    with open(root / "blob.bin", "wb") as handle:
        handle.write(os.urandom(256 * 1024 * 1024))
    ffmpeg = shutil.which("ffmpeg")
    if ffmpeg:
        subprocess.run(
            [ffmpeg, "-loglevel", "error", "-i", "tone.wav", "-b:a", "192k", "song.mp3"],
            cwd=root,
            check=True,
        )
        subprocess.run(
            [
                ffmpeg, "-loglevel", "error",
                "-f", "lavfi", "-i", "testsrc=size=1920x1080:rate=30:duration=60",
                "-f", "lavfi", "-i", "sine=frequency=330:duration=60",
                "-c:v", "libx264", "-preset", "ultrafast", "-c:a", "aac", "-shortest", "clip.mp4",
            ],
            cwd=root,
            check=True,
        )
    return ffmpeg is not None


def tasks(kimoyo, has_ffmpeg):
    k = kimoyo
    items = [
        ("Images", "Resize a 4K JPEG to 1200 px", [k, "image-resize", "photo4k.jpg", "--width", "1200", "-o", "out/r.jpg"]),
        ("Images", "Compress a 4K JPEG at quality 80", [k, "image-compress", "photo4k.jpg", "--quality", "80", "-o", "out/c.jpg"]),
        ("Images", "Convert a 4K JPEG to PNG", [k, "image-convert", "photo4k.jpg", "--format", "png", "-o", "out/x.png"]),
        ("Images", "Strip EXIF without re-encoding", [k, "remove-metadata", "photo4k.jpg", "-o", "out/m.jpg"]),
        ("Images", "Batch resize 20 4K photos", [k, "image-resize", *sorted(str(p) for p in Path("shots").glob("*.jpg")), "--width", "1200", "-o", "out/"]),
        ("Design", "QR code PNG", [k, "qr-generator", "--text", "https://kimoyo.pulkit.page", "-o", "out/q.png"]),
        ("Design", "Open Graph image", [k, "social-image-maker", "--title", "Every tool. One binary.", "-o", "out/og.png"]),
        ("PDF", "Merge 231 + 231 pages", [k, "pdf-merge", "big.pdf", "big.pdf", "-o", "out/m.pdf"]),
        ("PDF", "Extract text from 231 pages", [k, "pdf-to-text", "big.pdf", "-o", "out/t.txt"]),
        ("PDF", "Render a page at 150 DPI", [k, "pdf-to-image", "big.pdf", "--pages", "1", "--dpi", "150", "-o", "out/"]),
        ("PDF", "AES-256 protect", [k, "pdf-protect", "big.pdf", "--user-password", "correct-horse", "-o", "out/p.pdf"]),
        ("PDF", "Generate an invoice", [k, "business-document", "--kind", "invoice", "--seller", '{"name":"Acme"}', "--client", '{"name":"Globex"}', "--items", '[{"description":"Design","quantity":2,"unit_price":150}]', "-o", "out/inv.pdf"]),
        ("Audio", "Inspect 3 min of FLAC with loudness", [k, "audio-inspector", "tone.flac"]),
        ("Audio", "FLAC to WAV, 3 min", [k, "audio-converter", "tone.flac", "-o", "out/a.wav"]),
        ("Audio", "WAV to FLAC, 3 min", [k, "audio-converter", "tone.wav", "--format", "flac", "-o", "out/a.flac"]),
        ("Audio", "Normalize to -16 LUFS", [k, "normalize-audio", "tone.wav", "--mode", "loudness", "--target-lufs", "-16", "-o", "out/n.wav"]),
        ("Audio", "Tempo x1.25 keeping pitch", [k, "audio-tempo", "tone.wav", "--tempo", "1.25", "-o", "out/t.wav"]),
        ("Data", "CSV to JSON, 100k rows", [k, "csv-to-json", "--text-file", "users.csv", "-o", "out/u.json"]),
        ("Data", "Generate 100k mock users", [k, "mock-data", "--dataset", "users", "--count", "100000", "--format", "json", "-o", "out/mock.json"]),
        ("Files", "SHA-256 of 256 MB", [k, "file-hash", "blob.bin", "--algorithm", "sha256"]),
        ("Files", "AES-256-GCM encrypt 256 MB", [k, "encrypt-file", "blob.bin", "--password", "correct-horse", "-o", "out/b.enc"]),
        ("Files", "Zip 256 MB of random data", [k, "zip-create", "blob.bin", "-o", "out/b.zip"]),
        ("Security", "Ed25519 key pair", [k, "key-pair-generator", "--type", "ed25519", "-o", "out/id"]),
        ("Developer", "Sign a JWT", [k, "jwt-sign", "--claims", '{"sub":"42"}', "--secret", "topsecret"]),
    ]
    if has_ffmpeg:
        items += [
            ("Audio", "MP3 to WAV, 3 min", [k, "audio-converter", "song.mp3", "-o", "out/s.wav"]),
            ("Video", "Lossless trim of a 1080p MP4", [k, "video-trim", "clip.mp4", "--start", "10", "--end", "40", "-o", "out/v.mp4"]),
            ("Video", "Mute a video", [k, "mute-video", "clip.mp4", "-o", "out/mute.mp4"]),
        ]
    return items


def mcp_latency(kimoyo):
    samples = {"initialize_ms": [], "list_ms": [], "search_ms": [], "run_text_ms": []}
    listing = 0
    for _ in range(5):
        process = subprocess.Popen([kimoyo, "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

        def call(identifier, method, params):
            started = time.perf_counter()
            process.stdin.write(json.dumps({"jsonrpc": "2.0", "id": identifier, "method": method, "params": params}) + "\n")
            process.stdin.flush()
            line = process.stdout.readline()
            return (time.perf_counter() - started) * 1000, line

        started = time.perf_counter()
        call(1, "initialize", {"protocolVersion": "2025-06-18"})
        samples["initialize_ms"].append((time.perf_counter() - started) * 1000)
        elapsed, line = call(2, "tools/list", {})
        samples["list_ms"].append(elapsed)
        listing = len(line)
        samples["search_ms"].append(call(3, "tools/call", {"name": "search_tools", "arguments": {"query": "merge pdf"}})[0])
        samples["run_text_ms"].append(call(4, "tools/call", {"name": "run_tool", "arguments": {"name": "slug", "arguments": {"text": "Hello MCP"}}})[0])
        process.stdin.close()
        process.wait()
    result = {key: round(statistics.median(values), 1) for key, values in samples.items()}
    result["tools_list_bytes"] = listing
    return result


def release_sizes(version):
    names = {
        "kimoyo-macos-aarch64.tar.xz": "macOS Apple silicon",
        "kimoyo-macos-x86_64.tar.xz": "macOS Intel",
        "kimoyo-linux-aarch64.tar.xz": "Linux arm64 (static)",
        "kimoyo-linux-x86_64.tar.xz": "Linux x86_64 (static)",
        "kimoyo-windows-x86_64.zip": "Windows x86_64",
    }
    with tempfile.TemporaryDirectory() as folder:
        try:
            subprocess.run(
                ["gh", "release", "download", f"v{version}", "--repo", "pulkitxm/kimoyo",
                 "--dir", folder, "--pattern", "kimoyo-*"],
                capture_output=True, check=True,
            )
        except (OSError, subprocess.CalledProcessError):
            return []
        sizes = []
        for name, label in names.items():
            archive = Path(folder) / name
            if not archive.exists():
                continue
            if name.endswith(".zip"):
                with zipfile.ZipFile(archive) as bundle:
                    unpacked = bundle.getinfo("kimoyo.exe").file_size
            else:
                with tarfile.open(archive, "r:xz") as bundle:
                    unpacked = bundle.getmember("kimoyo").size
            sizes.append({"name": label, "bytes": unpacked, "download_bytes": archive.stat().st_size})
        return sizes


def main():
    if len(sys.argv) < 2:
        usage()
    kimoyo = str(Path(sys.argv[1]).resolve())
    target = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    version = subprocess.run([kimoyo, "--version"], capture_output=True, text=True, check=True).stdout.split()[-1]
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        has_ffmpeg = make_fixtures(kimoyo, root)
        os.chdir(root)
        startup, _ = measure([kimoyo, "--version"], root)
        results = []
        for area, task, command in tasks(kimoyo, has_ffmpeg):
            median, peak = measure(command, root)
            results.append({"area": area, "task": task, "median_ms": median, "peak_mb": peak})
            sys.stderr.write(f"{task:<40} {median:>9.1f} ms {peak:>7.1f} MB\n")
    report = {
        "version": version,
        "machine": f"{platform.machine()} {platform.system()} {platform.release()}",
        "date": date.today().isoformat(),
        "method": f"Median of {RUNS} runs of the release binary on generated files, wall time including process start; peak RSS from /usr/bin/time",
        "binary": {"bytes": os.path.getsize(kimoyo), "platforms": release_sizes(version)},
        "startup_ms": startup,
        "mcp": mcp_latency(kimoyo),
        "tasks": results,
    }
    text = json.dumps(report, indent=2) + "\n"
    if target:
        target.write_text(text)
    else:
        sys.stdout.write(text)


if __name__ == "__main__":
    main()
