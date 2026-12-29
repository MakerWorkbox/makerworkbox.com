"""Identify the native suite, gitlink, and SCAD checkout without changing them."""
import argparse
from pathlib import Path
import subprocess
import sys


def git(root, *args):
    return subprocess.check_output(["git", "-C", str(root), *args],
                                   text=True, timeout=20).strip()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", nargs="?", default=".")
    parser.add_argument("--scad", help="Separate writable SCAD worktree to compare")
    args = parser.parse_args()
    root = Path(git(args.root, "rev-parse", "--show-toplevel"))
    if not (root / "desktop/src/main.rs").is_file() or not (root / "docs/plans/makerworkbox-desktop-prd.md").is_file():
        sys.exit("Select the Maker Workbox suite checkout containing the desktop migration.")
    sub = "apps/cad/source"
    path = root / sub
    print("Suite", root, git(root, "rev-parse", "HEAD"))
    print(git(root, "status", "--short", "--branch"))
    tree = git(root, "ls-tree", "HEAD", sub).split()
    index = git(root, "ls-files", "--stage", "--", sub).split()
    if not tree or len(index) != 4 or index[0] != "160000" or index[2] != "0":
        sys.exit("Missing or unresolved SCAD gitlink.")
    if not path.is_dir() or Path(git(path, "rev-parse", "--show-toplevel")).resolve() != path.resolve():
        sys.exit("Initialize the pinned SCAD submodule before building.")
    head = git(path, "rev-parse", "HEAD")
    print("SCAD committed", tree[2], "staged", index[1], "checked out", head)
    if args.scad:
        source = Path(git(args.scad, "rev-parse", "--show-toplevel"))
        if source.resolve() == path.resolve() or not (source / "crates/workbox-scad-ui").is_dir():
            sys.exit("Choose an independent SCAD source worktree.")
        print("SCAD source", source, git(source, "rev-parse", "HEAD"))
        print(git(source, "status", "--short", "--branch"))
    if head != index[1] or git(path, "status", "--porcelain"):
        sys.exit("Inspect local changes or a pin mismatch before integrating. No files changed.")
    if tree[2] != index[1]:
        print("SCAD pin change is staged. Review it before committing.")
    for name in ["ui", "viewport", "viewport-gpu", "cad-ui", "scad-ui"]:
        if not (path / "crates" / ("workbox-" + name) / "Cargo.toml").is_file():
            sys.exit("Missing shared crate workbox-" + name)
    print("SCAD checkout matches the suite index.")


if __name__ == "__main__":
    main()
