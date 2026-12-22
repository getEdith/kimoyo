#!/usr/bin/env python3
import re
import subprocess
import sys
import tempfile
from pathlib import Path

LISTED = Path(__file__).with_name("macos-symbols-without-headers.txt")
HEADERS = """
Accelerate/Accelerate.h CommonCrypto/CommonRandom.h copyfile.h crt_externs.h
dirent.h dispatch/dispatch.h dlfcn.h fcntl.h grp.h ifaddrs.h libproc.h locale.h
mach-o/dyld.h mach/mach.h mach/mach_time.h malloc/malloc.h math.h net/if.h
netdb.h objc/message.h objc/runtime.h os/lock.h os/log.h poll.h pthread.h pwd.h
setjmp.h signal.h spawn.h stdio.h stdlib.h string.h sys/attr.h sys/clonefile.h
sys/event.h sys/ioctl.h sys/mman.h sys/random.h sys/resource.h sys/socket.h
sys/stat.h sys/sysctl.h sys/uio.h sys/wait.h sys/xattr.h termios.h time.h
unistd.h unwind.h wchar.h xlocale.h
""".split()


def output(*command):
    return subprocess.run(command, capture_output=True, text=True, check=True).stdout


def strong_imports(binary):
    listing = output("nm", "-mu", binary)
    if "(undefined)" not in listing:
        sys.exit(f"{binary} has no imported symbols to check")
    return dict(re.findall(r"\(undefined\) external (\S+) \(from ([^)]+)\)", listing))


def reference(symbol):
    if symbol.startswith("_OBJC_CLASS_$_"):
        return f"(void)[{symbol[14:]} class];"
    name = symbol.removeprefix("_").split("$")[0]
    return f"(void)&{name};"


def main():
    if len(sys.argv) != 2:
        sys.exit("usage: .github/scripts/macos-symbols.py <macOS binary>")
    binary = sys.argv[1]
    minimum = re.search(r"(?:minos|version) (\S+)", output("vtool", "-show-build", binary))[1]
    machine = output("lipo", "-archs", binary).split()[0]
    libraries = strong_imports(binary)
    sdk = output("xcrun", "--sdk", "macosx", "--show-sdk-path").strip()
    frameworks = [
        f"{name}/{name}.h"
        for name in sorted(set(libraries.values()))
        if Path(f"{sdk}/System/Library/Frameworks/{name}.framework/Headers/{name}.h").exists()
    ]
    lines = [f"#import <{header}>" for header in frameworks + HEADERS]
    lines.append("void check(void) {")
    symbols = dict(enumerate(libraries, start=len(lines) + 1))
    lines += [reference(symbol) for symbol in libraries]
    lines.append("}")
    with tempfile.TemporaryDirectory() as folder:
        source = Path(folder, "symbols.m")
        source.write_text("\n".join(lines) + "\n")
        report = subprocess.run(
            ["xcrun", "clang", "-fsyntax-only", "-ferror-limit=0"]
            + ["-Werror=unguarded-availability", "-Werror=unguarded-availability-new"]
            + ["-target", f"{machine}-apple-macos{minimum}", "-isysroot", sdk, str(source)],
            capture_output=True,
            text=True,
        ).stderr
    newer, unknown = {}, set()
    for file, line, message in re.findall(r"^(.+?):(\d+):\d+: (?:fatal )?error: (.*)$", report, re.M):
        symbol = symbols.get(int(line)) if file == str(source) else None
        if symbol is None:
            sys.exit(f"the headers do not compile: {file}:{line}: {message}")
        if version := re.search(r"only available on macOS (\S+)", message):
            newer[symbol] = version[1]
        else:
            unknown.add(symbol)
    listed = set(LISTED.read_text().split())
    print(f"{len(libraries)} strong imports checked against macOS {minimum} ({machine})")
    print("Not in Apple's headers:", *sorted(unknown), sep="\n  ")
    for symbol, version in sorted(newer.items()):
        print(f"::error::{symbol} from {libraries[symbol]} needs macOS {version}, but the binary supports macOS {minimum}")
    for symbol in sorted(unknown - listed):
        print(f"::error::{symbol} from {libraries[symbol]} is not in Apple's headers; check which macOS has it, then add it to {LISTED.name}")
    sys.exit(bool(newer or unknown - listed))


if __name__ == "__main__":
    main()
