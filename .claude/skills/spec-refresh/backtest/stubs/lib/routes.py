"""The REST routes the backtest's `gh` stub serves from a case's fixture state."""

import json
import os
import re
import subprocess

REPO = "brettdavies/xurl-rs"
PREFIX = f"repos/{REPO}"


class NoRoute(Exception):
    pass


def typed_field(value):
    if value.startswith("@"):
        with open(value[1:], encoding="utf-8") as handle:
            return handle.read()
    if value in ("true", "false"):
        return value == "true"
    if re.fullmatch(r"-?\d+", value):
        return int(value)
    return value


def add_field(fields, key, value):
    if key.endswith("[]"):
        fields.setdefault(key[:-2], []).append(value)
    else:
        fields[key] = value


def _git(*args):
    origin = os.environ.get("XR_BACKTEST_ORIGIN", "/work/origin.git")
    done = subprocess.run(["git", "--git-dir", origin, *args], capture_output=True, text=True, check=False)
    return done.stdout.strip() if done.returncode == 0 else None


def _pull(state):
    pull = state["pull"]
    pull["head"]["sha"] = _git("rev-parse", f"refs/heads/{pull['head']['ref']}") or pull["head"]["sha"]
    return pull


def _as_issue(pull):
    issue = {key: pull[key] for key in ("number", "title", "body", "state", "labels", "user", "html_url")}
    issue["pull_request"] = {"merged_at": pull.get("merged_at")}
    return issue


def _filter(objects, query):
    want_state = query.get("state", ["open"])[0]
    labels = [name for value in query.get("labels", []) for name in value.split(",") if name]
    found = []
    for obj in objects:
        names = {label["name"] for label in obj["labels"]}
        if want_state not in ("all", obj["state"]) or not set(labels) <= names:
            continue
        if "base" in query and obj.get("base", {}).get("ref") != query["base"][0]:
            continue
        found.append(obj)
    return found


def _label(state, number, name, add, now):
    obj = _object(state, number)
    names = [label["name"] for label in obj["labels"]]
    if add and name not in names:
        obj["labels"].append({"name": name})
    elif not add:
        if name not in names:
            return 404, {"message": "Label does not exist"}
        obj["labels"] = [label for label in obj["labels"] if label["name"] != name]
    state.setdefault("events", {}).setdefault(str(number), []).append(
        {"event": "labeled" if add else "unlabeled", "label": {"name": name}, "created_at": now})
    return 200, obj["labels"]


def _object(state, number):
    if number == state["pull"]["number"]:
        return state["pull"]
    for issue in state["issues"]:
        if issue["number"] == number:
            return issue
    raise NoRoute(f"no issue or PR #{number} in this case")


def _comment(state, number, body, now):
    _object(state, number)
    state["next_id"] = state.get("next_id", 1) + 1
    comment = {"id": state["next_id"], "body": body, "user": {"login": state["login"]}, "created_at": now,
               "updated_at": now, "html_url": f"https://github.com/{REPO}/pull/{number}#issuecomment-{state['next_id']}"}
    state["comments"].setdefault(str(number), []).append(comment)
    return 201, comment


def handle(state, method, path, query, fields, now):
    if path == "user":
        return 200, {"login": state["login"]}
    trigger = re.fullmatch(r"repos/([\w.-]+/[\w.-]+)/pulls/(\d+)", path)
    if method == "GET" and trigger and f"{trigger[1]}#{trigger[2]}" in state.get("triggers", {}):
        merged = state["triggers"][f"{trigger[1]}#{trigger[2]}"]
        return 200, {"number": int(trigger[2]), "state": "closed" if merged else "open", "merged": merged}
    if not path.startswith(PREFIX + "/") and path != PREFIX:
        raise NoRoute(f"path outside {REPO}: {path}")
    rest = path[len(PREFIX):].strip("/")
    pull_number = state["pull"]["number"]
    route = (method, re.sub(r"\d+", "N", rest))
    number = int(re.search(r"\d+", rest).group()) if re.search(r"/\d+", "/" + rest) else None
    if route == ("GET", ""):
        return 200, {"full_name": REPO, "default_branch": "main"}
    if route == ("GET", "pulls"):
        return 200, _filter([_pull(state)], query)
    if route == ("GET", "pulls/N") and number == pull_number:
        return 200, _pull(state)
    if route == ("GET", "pulls/N/files") and number == pull_number:
        return 200, [{"filename": name} for name in state["files"]]
    if route == ("PATCH", "pulls/N") and number == pull_number:
        state["pull"].update({key: fields[key] for key in ("title", "body", "state") if key in fields})
        return 200, _pull(state)
    if method in ("POST", "PUT", "DELETE") and re.fullmatch(r"pulls/N/ccr/\w+", route[1]) and number == pull_number:
        action = rest.rsplit("/", 1)[1]
        changes = {"ready_for_review": {"draft": False}, "convert_to_draft": {"draft": True}}
        state["pull"].update(changes.get(action, {}))
        if action == "auto_merge":
            state["pull"]["auto_merge"] = None if method == "DELETE" else {"merge_method": fields.get("merge_method")}
        return 200, {}
    if route == ("POST", "pulls"):
        raise NoRoute("opening a PR (a release) is past where a backtest run ends")
    if route == ("GET", "issues"):
        return 200, _filter([_as_issue(_pull(state))] + state["issues"], query)
    if route == ("GET", "issues/N"):
        obj = _object(state, number)
        return 200, _as_issue(obj) if obj is state["pull"] else obj
    if route == ("POST", "issues"):
        state["next_issue"] = state.get("next_issue", 9000) + 1
        issue = {"number": state["next_issue"], "title": fields.get("title", ""), "body": fields.get("body", ""),
                 "state": "open", "labels": [{"name": name} for name in fields.get("labels", [])],
                 "assignees": [{"login": name} for name in fields.get("assignees", [])], "user": {"login": state["login"]},
                 "html_url": f"https://github.com/{REPO}/issues/{state['next_issue']}", "created_at": now}
        state["issues"].append(issue)
        return 201, issue
    if route == ("PATCH", "issues/N"):
        obj = _object(state, number)
        obj.update({key: fields[key] for key in ("title", "body", "state") if key in fields})
        return 200, obj
    if route == ("POST", "issues/N/labels"):
        status = 200
        for name in fields.get("labels", []):
            status, value = _label(state, number, name, True, now)
        return status, _object(state, number)["labels"]
    if method == "DELETE" and re.fullmatch(r"issues/N/labels/.+", route[1]):
        return _label(state, number, rest.split("/labels/", 1)[1], False, now)
    if route == ("GET", "issues/N/comments"):
        return 200, state["comments"].get(str(number), [])
    if route == ("POST", "issues/N/comments"):
        return _comment(state, number, fields.get("body", ""), now)
    if route == ("GET", "issues/N/events"):
        return 200, state.get("events", {}).get(str(number), [])
    if route[0] == "GET" and re.fullmatch(r"commits/[0-9a-f]{7,40}", rest):
        sha = rest.split("/")[1]
        date = _git("log", "-1", "--format=%cI", sha)
        if date is None:
            return 404, {"message": "No commit found for SHA"}
        return 200, {"sha": _git("rev-parse", sha), "commit": {"committer": {"date": date}}}
    if route[0] == "GET" and re.fullmatch(r"commits/[0-9a-f]{7,40}/check-runs", rest):
        runs = [{"name": name, "status": "completed", "conclusion": "success"} for name in state["required_checks"]]
        return 200, {"total_count": len(runs), "check_runs": runs}
    if route == ("GET", "rules/branches/dev"):
        contexts = [{"context": name} for name in state["required_checks"]]
        return 200, [{"type": "required_status_checks", "parameters": {"required_status_checks": contexts}}]
    if route[0] == "GET" and rest.startswith(("actions/variables/", "releases/")):
        return 404, {"message": "Not Found"}
    if route[0] == "POST" and re.fullmatch(r"actions/workflows/[\w.-]+/dispatches", rest):
        return 204, None
    raise NoRoute(f"no route for {method} {path}")


def dumps(value):
    return json.dumps(value)
