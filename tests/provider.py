"""Offline fixture linked as codex, agy, claude inside each test's private PATH."""
import json
import os
import sys
from pathlib import Path

name = Path(sys.argv[0]).name
home = Path.home()
args = sys.argv[1:]
assert not {"ANTHROPIC_API_KEY", "GEMINI_API_KEY", "OPENAI_API_KEY", "CODEX_API_KEY"}.intersection(os.environ)
if name == "codex" and args[0] == "app-server":
    for line in sys.stdin:
        q = json.loads(line)
        if q["method"] == "initialized":
            continue
        if q["method"] == "initialize":
            result = {}
        elif q["method"] == "thread/start":
            assert q["params"]["sandbox"] == "read-only" and q["params"]["ephemeral"]
            result = {"thread": {"id": "fixture"}}
        else:
            assert q["method"] == "mcpServer/tool/call"
            assert q["params"] == dict(threadId="fixture", server="linear", tool="get_issue",
                                       arguments={"id": "DEMO-23"})
            issue = dict(id="DEMO-23", title="Update the profile",
                         description="See service-api/src and service-web/app.")
            result = {"content": [{"type": "text", "text": json.dumps(issue)}]}
            with (home / "imports").open("a") as f:
                f.write("read\n")
        print(json.dumps({"jsonrpc": "2.0", "id": q["id"], "result": result}), flush=True)
    sys.exit()
if args[0] in ("login", "auth"):
    if (home / "chat-only").exists():
        assert name == "codex", "Only the coordinator login is required"
    if name == "codex":
        if (home / "logged-out").exists():
            sys.exit(1)
        print("Logged in using ChatGPT")
    elif name == "claude":
        print(json.dumps(dict(loggedIn=True, authMethod="apiKey" if (home / "key").exists() else "claude.ai")))
    sys.exit()
if args[0] == "debug":
    print(json.dumps({"models": [{"slug": "gpt-6.3-astra"}]}))
    sys.exit()

assert "--model" in args and not Path(".git").exists()
assert not Path("source/.env").exists()
assert not Path("source/.agents").exists()
assert not Path("source/.bandleader.toml").exists()
if name == "codex":
    assert "--ignore-user-config" in args and "read-only" in args
    prompt = sys.stdin.read()
    assert "request.json" in prompt
    if (home / "check-stdin").exists():
        assert args[-1] == "-" and "--no-subagents" in args
        files = json.loads(prompt.rsplit("\n", 1)[1])
        assert files == {p: json.loads(Path(p).read_text()) for p in ("request.json", "schema.json")}
        if files["request.json"].get("stage") == "chat":
            assert "Never invoke tools" in prompt and "--ephemeral" in args
            assert not Path("source").exists()
            assert all(files["request.json"]["context"]["message"] not in arg for arg in args)
        else:
            assert "read-only shell commands" in prompt
        assert all(files["request.json"].get("context", {}).get("task", "unused") not in arg for arg in args)
elif name == "agy":
    assert "--sandbox" in args and json.loads(args[args.index("--settings")+1])["useG1Credits"] is False
else:
    assert "--safe-mode" in args and "--strict-mcp-config" in args and "--bare" not in args
req = json.loads(Path("request.json").read_text())
stage = req.get("stage", "format")
schema = json.loads(Path("schema.json").read_text())
assert schema["type"] == "object" and schema["additionalProperties"] is False
assert set(schema["required"]) == set(schema["properties"])
if name == "claude":
    assert json.loads(args[args.index("--json-schema") + 1]) == schema
else:
    assert args[args.index("--output-schema" if name == "codex" else "--json-schema") + 1] == "schema.json"
log = home / "requests"
previous = log.read_text().splitlines() if log.exists() else []
with log.open("a") as f:
    f.write(stage + "\n")
if (home / "quota").exists() and stage == "implementation":
    sys.exit("quota exceeded")
if stage == "chat":
    assert schema["required"] == ["reply"]
    ctx = req["context"]
    assert args[args.index("--model") + 1] == ctx["coordinator"]["model"]
    with (home / "chats").open("a") as f:
        print(json.dumps(ctx), file=f)
    if ctx["message"] == "simulate failure":
        sys.exit("quota exceeded")
    reply = "Ответ " + str(len(ctx["history"]) + 1)
    if name == "codex":
        Path("result.json").write_text(json.dumps(dict(reply=reply)))
    else:
        assert name == "claude"
        print(json.dumps(dict(subtype="success", is_error=False, structured_output=dict(reply=reply))))
    sys.exit()
plan = dict(summary="two changes", batches=[
    dict(summary="first", tasks=[1], paths=["src/value.txt"]),
    dict(summary="second", tasks=[2], paths=["second.txt"])])
if (home / "check-stdin").exists():
    if stage == "plan":
        batch_schema = schema["properties"]["batches"]["items"]
        assert set(batch_schema["required"]) == {"summary", "tasks", "paths", "kind"}
    for batch in plan["batches"]:
        batch["kind"] = "implementation"
docs = {
    "tasks.md": "# Tasks\n\n## 1. Demo\n\n- [ ] 1.1 first\n- [ ] 1.2 second\n",
    "proposal.md": """# Proposal

## Why
Provide a tested example for the CLI.

## What Changes
Add a demo.

## Capabilities

### New Capabilities
- \x60demo\x60: example

### Modified Capabilities

## Impact
Two files.
""",
    "design.md": "## Context\nExample\n## Goals / Non-Goals\nCode\n## Decisions\nTwo steps\n## Risks / Trade-offs\nNone",
    "specs/demo/spec.md": """# Spec Delta
## Purpose
The demo provides a deterministic observable outcome for this integration test.
## ADDED Requirements
### Requirement: Demo
The system SHALL write a file.
#### Scenario: Success
- **WHEN** requested
- **THEN** a file exists
""",
}
manual = (home / "manual").exists()
legacy = (home / "legacy").exists()
if manual or legacy:
    docs["tasks.md"] += "- [ ] 1.3 verify on device\n"
    final = dict(summary="Check behavior", tasks=[3], paths=["second.txt"])
    if manual:
        final["kind"] = "verification"
    plan["batches"].append(final)
    if stage in ("review", "audit"):
        assert req["context"]["pending_acceptance"] == {"3": "1.3 verify on device"}
        assert "[ ] 1.3" in Path("source/openspec/changes/demo/tasks.md").read_text()
if stage == "implementation" and ((home / "no-edits").exists() or
        (legacy and req["context"]["batch"]["tasks"] == [3])):
    value = dict(summary="Static analysis only. Not verified on device.", blocker="", edits=[])
elif stage == "plan" and (home / "blocked-plan").exists():
    value = dict(summary="Blocked. No available tool can read request.json or schema.json without using a shell.",
                 documents=[], batches=[])
elif req.get("context", {}).get("repositories"):
    repos = req["context"]["repositories"]
    assert [r["alias"] for r in repos] == ["api", "web"]
    assert Path("source/AGENTS.md").is_file()
    assert not Path("source/repos/service-api/.env").exists()
    assert not Path("source/repos/service-api/private.txt").exists()
    assert not Path("source/repos/service-web/local.txt").exists()
    a, b = "repos/service-api/value", "repos/service-web/value"
    if stage == "plan":
        assert req["portable_skills"][0]["name"] == "shared"
        for batch, path in zip(plan["batches"], [a, b]):
            batch["paths"] = [path]
        value = dict(plan, documents=[dict(path=k, content=v) for k, v in docs.items()])
    elif stage == "implementation":
        path = req["context"]["batch"]["paths"][0]
        if path == b:
            assert Path("source", a).read_text() == "done"
        if (home / "escape").exists():
            path = "AGENTS.md"
        value = dict(summary="edit", blocker="", edits=[dict(
            path=path, action="replace" if path != b else "create",
            before="old" if path != b else "", after="done")])
    else:
        assert stage == "review"
        assert all("b/" + p in req["context"]["diff"] for p in (a, b))
        assert all(req["context"]["tests"]["repositories"][r]["passed"] for r in ("api", "web"))
        value = dict(summary="both repos", findings=[])
elif stage == "interview":
    value = dict(questions=[] if req["context"]["answers"] else [dict(question="Name?", recommendation="test")])
elif stage == "plan":
    if (home / "native").exists():
        assert Path(".agents/skills/style/SKILL.md").read_text() == "Style."
        assert req["skills"] == ["native:codex:style"]
    if (home / "existing").exists():
        assert Path("source/openspec/changes/demo/user-note.md").read_text() == "only this change"
        assert not Path("source/local.txt").exists()
    value = dict(plan, documents=[dict(path=k, content=v) for k, v in docs.items()])
    if (home / "bad").exists() and stage not in previous:
        (home / "repair").write_text(json.dumps(value))
        value = {"wrong": "schema"}
elif stage == "format":
    assert "invalid" in req and not Path("source").exists()
    value = json.loads((home / "repair").read_text())
    if (home / "bad-again").exists():
        value = {"wrong": "still invalid"}
elif stage == "implementation":
    first = Path("source/src/value.txt")
    second = Path("source/second.txt")
    if (home / "block").exists() and "implementation" not in previous:
        value = dict(summary="", blocker="Scope changed", edits=[])
    else:
        if not first.exists():
            path, before = "src/value.txt", ""
            after = "bad" if (home / "failonce").exists() else "ok"
            if (home / "skill").exists():
                assert req["portable_skills"][0]["name"] == "style"
        elif first.read_text() == "bad":
            assert req["context"]["feedback"]["passed"] is False
            path, before, after = "src/value.txt", "bad", "ok"
        elif not second.exists():
            path, before, after = "second.txt", "", "two"
        else:
            assert "findings" in req["context"]["feedback"]
            path, before, after = "second.txt", second.read_text(), second.read_text() + "!"
        value = dict(summary="edit", blocker="", edits=[dict(
            path=path, action="replace" if before else "create", before=before, after=after)])
else:
    assert "second.txt" in req["context"]["diff"] and req["context"]["tests"]["passed"]
    reject = (home / "reject").exists() or (stage == "audit" and stage not in previous)
    value = dict(summary=stage, findings=[dict(severity="medium" if reject else "low",
                 location="second.txt:1", problem="missing punctuation", fix="append !")])

if "wrong" not in value:
    assert set(value) == set(schema["required"])
if name == "codex":
    Path("result.json").write_text(json.dumps(value))
elif name == "agy":
    model = "other" if (home / "wrong-model").exists() else args[args.index("--model") + 1]
    print(json.dumps(dict(status="SUCCESS", model=model, structured_output=value)))
else:
    print(json.dumps(dict(subtype="success", is_error=False, structured_output=value)))
