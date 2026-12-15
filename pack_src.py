#!/usr/bin/env python3
# pack_src.py — bundle a source tree into pasteable markdown chunks
# usage:
#   python3 pack_src.py                     # everything readable, auto-chunked
#   python3 pack_src.py crates web Cargo.toml   # only these paths
#   python3 pack_src.py --chunk 150000      # bytes per part (default 200k)
#   python3 pack_src.py --out /tmp/zorix    # output dir (default ./_pack)

import argparse, os, re, sys
from pathlib import Path

SKIP_DIRS = {".git", "target", "node_modules", "dist", "build",
             ".cargo", ".venv", "venv", "__pycache__", "_pack"}
SKIP_EXT  = {".png", ".jpg", ".jpeg", ".gif", ".ico", ".webp", ".bmp",
             ".bin", ".so", ".a", ".rlib", ".o", ".obj", ".dylib",
             ".exe", ".dll", ".zip", ".tar", ".gz", ".xz", ".7z",
             ".pdf", ".lock", ".wasm", ".class", ".jar"}
SKIP_NAMES = {"Cargo.lock", "package-lock.json", "yarn.lock", "pnpm-lock.yaml"}
MAX_FILE_BYTES = 400_000   # skip any single file above this

LANG = {
    ".rs":"rust", ".py":"python", ".sh":"bash", ".toml":"toml",
    ".md":"markdown", ".html":"html", ".css":"css", ".js":"javascript",
    ".ts":"typescript", ".jsx":"jsx", ".tsx":"tsx", ".json":"json",
    ".yml":"yaml", ".yaml":"yaml", ".svg":"xml", ".xml":"xml",
    ".c":"c", ".h":"c", ".cpp":"cpp", ".hpp":"cpp", ".go":"go",
    ".nix":"nix", ".dockerfile":"dockerfile",
}

# higher priority = packed first
PRIORITY = [
    (r"(^|/)Cargo\.toml$",         0),
    (r"(^|/)crates/",              1),
    (r"(^|/)src/",                 2),
    (r"(^|/)web/",                 3),
    (r"(^|/)scripts/",             4),
    (r"(^|/)docs/",                5),
    (r"(^|/)README\.md$",          6),
    (r"(^|/)install\.sh$",         7),
    (r"(^|/)npm",                  8),
    (r"\.py$",                     9),
    (r"\.md$",                    10),
]

def rank(rel: str) -> int:
    for pat, r in PRIORITY:
        if re.search(pat, rel):
            return r
    return 50

def is_text(p: Path) -> bool:
    if p.suffix.lower() in SKIP_EXT: return False
    if p.name in SKIP_NAMES: return False
    try:
        if p.stat().st_size > MAX_FILE_BYTES: return False
        head = p.read_bytes()[:4096]
    except OSError:
        return False
    if b"\0" in head: return False
    try:
        head.decode("utf-8")
    except UnicodeDecodeError:
        return False
    return True

def collect(root: Path, only: list[str]) -> list[Path]:
    files = []
    if only:
        for entry in only:
            p = (root / entry).resolve()
            if p.is_file():
                files.append(p)
            elif p.is_dir():
                for dirpath, dirnames, filenames in os.walk(p):
                    dirnames[:] = [d for d in dirnames if d not in SKIP_DIRS]
                    for n in filenames:
                        q = Path(dirpath)/n
                        if q.is_file() and is_text(q): files.append(q)
            else:
                print(f"!! missing: {entry}", file=sys.stderr)
    else:
        for dirpath, dirnames, filenames in os.walk(root):
            dirnames[:] = [d for d in dirnames if d not in SKIP_DIRS]
            for n in filenames:
                p = Path(dirpath)/n
                if p.is_file() and is_text(p): files.append(p)
    # dedupe + sort by priority then path
    seen, uniq = set(), []
    for p in files:
        if p in seen: continue
        seen.add(p); uniq.append(p)
    uniq.sort(key=lambda p: (rank(str(p.relative_to(root))), str(p)))
    return uniq

def render(root: Path, p: Path) -> str:
    rel = p.relative_to(root)
    lang = LANG.get(p.suffix.lower(), "")
    try:
        body = p.read_text(encoding="utf-8")
    except UnicodeDecodeError:
        return ""
    # avoid breaking out of the fence
    if "```" in body:
        fence = "````"
    else:
        fence = "```"
    return (f"\n=== FILE: {rel} ===\n"
            f"{fence}{lang}\n{body.rstrip()}\n{fence}\n")

def chunk(blobs: list[str], cap: int) -> list[str]:
    out, cur, size = [], [], 0
    for b in blobs:
        if size + len(b) > cap and cur:
            out.append("".join(cur)); cur, size = [], 0
        cur.append(b); size += len(b)
    if cur: out.append("".join(cur))
    return out

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("paths", nargs="*", help="limit to these paths (default: whole tree)")
    ap.add_argument("--chunk", type=int, default=200_000)
    ap.add_argument("--out", default="_pack")
    args = ap.parse_args()

    root = Path.cwd()
    if not (root/"Cargo.toml").exists():
        print("!! no Cargo.toml here — run from the project root", file=sys.stderr)
        return 1

    files = collect(root, args.paths)
    if not files:
        print("!! nothing to pack", file=sys.stderr); return 1

    blobs = [render(root, p) for p in files]
    blobs = [b for b in blobs if b]
    parts = chunk(blobs, args.chunk)

    outdir = root/args.out
    outdir.mkdir(exist_ok=True)
    total = 0
    print(f"packing {len(files)} files → {len(parts)} part(s), cap {args.chunk} bytes\n")
    for i, body in enumerate(parts, 1):
        name = outdir / f"zorix-src.part{i:02d}-of-{len(parts):02d}.md"
        header = (f"# zorixagent source — part {i:02d}/{len(parts):02d}\n"
                  f"_files in this part are listed top to bottom in priority order_\n")
        name.write_text(header + body, encoding="utf-8")
        sz = name.stat().st_size
        total += sz
        print(f"  {name}  ({sz:,} bytes)")
    print(f"\ntotal: {total:,} bytes across {len(parts)} file(s)")
    print(f"\nnext: paste part01, say 'part 01/{len(parts):02d}', wait, then part02, …")
    return 0

if __name__ == "__main__":
    sys.exit(main())
