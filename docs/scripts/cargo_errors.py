"""Turn compiler errors and failing tests from a cargo log into GitHub annotations.

Used by the Checks workflow so failures show on the run's summary page
without opening the log. Usage: python3 cargo_errors.py <cargo log file>
"""
import re
import sys

ANSI = re.compile(r"\x1b\[[0-9;]*m")
START = re.compile(r"^(error(\[E\d+\])?:|warning(\[\w+\])?:|---- .+ stdout ----|thread '.+' panicked)")

text = open(sys.argv[1], encoding="utf-8", errors="replace").read()
lines = ANSI.sub("", text).replace("\r", "").splitlines()

# Split the log into diagnostic blocks and keep errors and failing tests only.
blocks, current = [], None
for line in lines:
    if START.match(line):
        if current:
            blocks.append(current)
        current = [line]
    elif current is not None:
        current.append(line)
if current:
    blocks.append(current)
errors = [b for b in blocks if not b[0].startswith("warning")]
if not errors:
    errors = [lines[-60:]]
# Follow-on errors ("found for type `!`") go last, so the causes are shown first.
errors.sort(key=lambda b: "for type `!`" in b[0])


def emit(chunk):
    message = "\n".join(chunk).replace("%", "%25").replace("\n", "%0A")
    print(f"::error title=cargo::{message}", flush=True)


# GitHub shows at most 10 error annotations per step, each cut at about 4 KB, so pack the blocks.
annotations, chunk, size = [], [], 0
for block in errors:
    body = [line for line in block[:20] if line.strip()]
    piece = len("\n".join(body))
    if chunk and size + piece > 3600:
        annotations.append(chunk)
        chunk, size = [], 0
    chunk += body + ["—"]
    size += piece
if chunk:
    annotations.append(chunk)
for chunk in annotations[:10]:
    emit(chunk)
