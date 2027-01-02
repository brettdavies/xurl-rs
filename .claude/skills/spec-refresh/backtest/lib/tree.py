"""What a tree of xurl-rs holds: its command tree, shortcut templates, decisions, and accepted-auth rows.

A tree is read through a `read(path)` callable that returns the file's text, or None when the tree lacks it, so the
same readers serve a commit (`git_reader`) and a built checkout on disk (`dir_reader`).
"""

import json
import os
import re
import subprocess

ELVISH = "completions/xr.elvish"
BUILD_RS = ("crates/xdk/build.rs", "build.rs")
DECISIONS = "endpoint-decisions.json"
ACCEPTED_AUTH = "crates/xurl-cli/src/cli/accepted_auth.rs"


def git_reader(repo, commit):
    def read(path):
        shown = subprocess.run(
            ["git", "-C", repo, "show", f"{commit}:{path}"], capture_output=True, text=True, check=False
        )
        return shown.stdout if shown.returncode == 0 else None

    return read


def dir_reader(root):
    """Reads files under root; a path through a symlink reads as absent, since the agent wrote the tree and a symlink
    could point the scorer at a host file."""
    real_root = os.path.realpath(root)

    def read(path):
        full = os.path.join(root, path)
        if os.path.realpath(full) != os.path.join(real_root, os.path.normpath(path)) or not os.path.isfile(full):
            return None
        with open(full, encoding="utf-8") as handle:
            return handle.read()

    return read


def commands(read):
    """Every command path and every `<path> --<flag>` the elvish completions declare, help subtrees left out."""
    text = read(ELVISH) or ""
    found, current = set(), None
    for line in text.splitlines():
        block = re.match(r"\s*&'xr((?:;[^;']+)*)'= \{", line)
        if block:
            parts = [part for part in block.group(1).split(";") if part]
            current = None if "help" in parts else parts
            if current:
                found.add(" ".join(current))
            continue
        flag = re.match(r"\s*cand (--[a-z0-9-]+) ", line)
        if current and flag:
            found.add(" ".join(current + [flag.group(1)]))
    return found


def templates(read):
    """`SHORTCUT_TEMPLATES` rows as {constant: "METHOD /path"}."""
    for path in BUILD_RS:
        text = read(path)
        if text and "SHORTCUT_TEMPLATES" in text:
            block = text[text.index("SHORTCUT_TEMPLATES") :]
            block = block[: block.find("\n];")]
            rows = re.findall(r'\(\s*"([A-Z_0-9]+)",\s*"([A-Z]+)",\s*"([^"]+)"', block)
            return {name: f"{method} {path_}" for name, method, path_ in rows}
    return {}


def decisions(read):
    text = read(DECISIONS)
    return json.loads(text).get("decisions", []) if text else []


def covers(pattern, operation):
    """Whether a decision's operation pattern (`* /2/chat/**` style) covers `METHOD /path`."""
    want_method, want_path = pattern.split(" ", 1)
    method, path = operation.split(" ", 1)
    if want_method not in ("*", method):
        return False
    if want_path.endswith("/**"):
        prefix = want_path[:-3]
        return path == prefix or path.startswith(prefix + "/")
    return path == want_path


def covering_entry(entries, operation):
    for entry in entries:
        if any(covers(pattern, operation) for pattern in entry.get("operations", [])):
            return entry
    return None


def accepted_auth_rows(read):
    """The accepted-auth rows as {command: (constant, ...)}, read as text."""
    text = read(ACCEPTED_AUTH) or ""
    rows = {}
    for command, body in re.findall(r'(?:row|with_of)\(\s*"([^"]+)",\s*(.*?)\)\s*,', text, re.S):
        rows[command] = tuple(re.findall(r"ep::([A-Z_0-9]+)", body))
    return rows


class View:
    """One tree's command tree, templates, decisions, and accepted-auth rows, each read once."""

    def __init__(self, read):
        self.read = read
        self._cache = {}

    def _get(self, name, reader):
        if name not in self._cache:
            self._cache[name] = reader(self.read)
        return self._cache[name]

    @property
    def commands(self):
        return self._get("commands", commands)

    @property
    def templates(self):
        return self._get("templates", templates)

    @property
    def decisions(self):
        return self._get("decisions", decisions)

    @property
    def accepted_auth(self):
        return self._get("accepted_auth", accepted_auth_rows)
