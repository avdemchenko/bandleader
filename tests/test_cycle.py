import hashlib
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


class Cycle(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = Path(tmp.name).resolve()
        if os.environ.get("BANDLEADER_TEST_BIN"):
            (self.home / "check-stdin").touch()
        self.root = self.home / "repo"
        self.root.mkdir()
        bin_dir = self.home / "bin"
        bin_dir.mkdir()
        for name in ("codex", "agy", "claude"):
            exe = bin_dir / name
            exe.write_text(f"#!{sys.executable}\n" + Path(__file__).with_name("provider.py").read_text())
            exe.chmod(0o700)
        self.env = dict(os.environ, HOME=str(self.home), PATH=str(bin_dir) + ":" + os.environ["PATH"],
                        OPENSPEC_TELEMETRY="0", OPENAI_API_KEY="do-not-inherit", GEMINI_API_KEY="test",
                        ANTHROPIC_API_KEY="test", CODEX_API_KEY="test", PYTHONDONTWRITEBYTECODE="1")
        for key in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "GIT_DIR", "GIT_WORK_TREE"):
            self.env.pop(key, None)
        (self.root / "check.py").write_text(
            "from pathlib import Path\np=Path('src/value.txt')\nassert not p.exists() or p.read_text()=='ok'\n")
        (self.root / ".env").write_text("SECRET=never-copy")
        (self.root / "openspec").mkdir()
        (self.root / "openspec/config.yaml").write_text("schema: spec-driven\n")
        self.config = self.root / ".bandleader.toml"
        self.config.write_text('[checks]\ntests=["python3 check.py"]\n')
        self.git("init", "-q")
        self.git("add", ".")
        self.git("-c", "user.name=Test", "-c", "user.email=t@example.org", "commit", "-qm", "fixture")

    def git(self, *args):
        subprocess.run(["git", *args], cwd=self.root, env=self.env, check=True)

    def git_output(self, directory, *args):
        return subprocess.check_output(["git", *args], cwd=directory, env=self.env, text=True).strip()

    def local_origin(self, repo, name):
        remote = self.home / (name + ".git")
        self.git("init", "--bare", "-q", str(remote))
        self.git("-C", str(repo), "remote", "add", "origin", str(remote))
        self.git("-C", str(repo), "config", "user.name", "Test")
        self.git("-C", str(repo), "config", "user.email", "test@example.org")
        return remote

    def github_fixture(self):
        # Advertise github.com to the CLI but keep every Git transport on the local bare repos.
        git = self.home / "bin/git"
        git.write_text(f"#!{sys.executable}\n" + """
import os, sys
from pathlib import Path
args = sys.argv[1:]
if args[-5:] == ['remote', 'get-url', '--push', '--all', 'origin']:
    print('https://github.com/fixture/' + Path.cwd().name + '.git')
    sys.exit()
if args[0] == 'ls-remote':
    args[-2] = 'origin'
""" + f"os.execv({shutil.which('git')!r}, ['git', *args])\n")
        git.chmod(0o700)
        gh = self.home / "bin/gh"
        gh.write_text(f"#!{sys.executable}\n" + """
from pathlib import Path
import json, sys
home = Path.home()
repo = Path.cwd().name
args = sys.argv[1:]
endpoint = 'repos/fixture/' + repo
assert args[0] == 'api' and args[2:4] == ['--hostname', 'github.com']
with (home / 'github.log').open('a') as log:
    print(repo, *args, file=log)
if args[1] == endpoint:
    assert args[4:] == ['--jq', '.default_branch']
    if (home / 'offline').exists():
        sys.exit('offline')
    print('trunk')
    sys.exit()
assert args[1] == endpoint + '/pulls'
data = home / (repo + '.json')
url = 'https://github.com/fixture/' + repo + '/pull/21'
if 'GET' in args:
    assert 'state=all' in args and 'base=trunk' in args
    assert any(a.startswith('head=fixture:feature/') for a in args)
    print(json.dumps([{'state':'open','html_url':url}] if data.exists() else []))
else:
    assert args[4:] == ['--method','POST','--input','-'] and not data.exists()
    value = json.load(sys.stdin)
    assert value['base'] == 'trunk'
    if repo == 'service-web' and (home / 'reject-pr').exists():
        sys.exit('rejected')
    data.write_text(json.dumps(value))
    print(json.dumps({'html_url':url}))
""")
        gh.chmod(0o700)

    def command(self, *args):
        binary = os.environ.get("BANDLEADER_TEST_BIN")
        cli = [binary] if binary else [sys.executable, "-m", "bandleader.cli"]
        return [*cli, *args]

    def cli(self, *args, answers="", expected=0):
        p = subprocess.run(self.command(*args),
                           input=answers, text=True, cwd=self.root, env=self.env,
                           stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=60)
        self.assertEqual(p.returncode, expected, p.stdout)
        return p.stdout

    def calls(self):
        return (self.home / "requests").read_text().splitlines()

    @unittest.skipUnless(os.environ.get("BANDLEADER_TEST_BIN"), "Rust CLI")
    def test_interactive_session(self):
        self.env.update(COLUMNS="80", NO_COLOR="1")
        self.assertNotIn("bandleader>", self.cli("--help"))
        self.assertNotIn("bandleader>", self.cli("--version"))
        start = self.cli()
        self.assertIn("No runs yet", start)
        self.assertIn(r"\|/", start)
        self.assertNotIn("\x1b", start)
        self.assertFalse((self.home / ".local/share/bandleader").exists())
        self.assertFalse((self.home / "requests").exists())
        out = self.cli(answers="/help\n/unknown\nstatus\n/doctor\n/exit\n")
        self.assertIn("unrecognized subcommand", out)
        self.assertIn("No runs in this repository", out)
        self.assertIn("claude local login OK", out)
        self.assertEqual(out.count("bandleader>"), 5)
        out = self.cli(answers='/new "Добавить экспорт CSV"\ny\ny\nq\n/status\n/clear\n/exit\n')
        self.assertIn('"stage": "approve"', out)
        self.assertIn("Approve · /resume", out)
        self.assertEqual(self.calls(), ["plan"])
        self.assertIn("Approve · /resume", self.cli(answers="exit\n"))
        self.assertEqual(self.calls(), ["plan"])
        self.assertEqual(json.loads(self.cli("status"))["stage"], "approve")

    @unittest.skipUnless(os.environ.get("BANDLEADER_TEST_BIN"), "Rust CLI")
    def test_coordinator_conversation(self):
        (self.home / "chat-only").touch()
        out = self.cli(answers="Привет\ny\n/clear\nIT-87 уже готов?\nsimulate failure\n"
                       "А что дальше?\n/reset\n/chat push\n/exit\n")
        self.assertIn("Coordinator · Astra", out)
        self.assertIn("Astra › Ответ 3", out)
        self.assertIn("quota/limit", out)
        self.assertEqual(out.count("Confirm subscription quota"), 1)
        self.assertEqual(self.calls(), ["chat"] * 5)
        chats = [json.loads(line) for line in (self.home / "chats").read_text().splitlines()]
        self.assertEqual(chats[0]["coordinator"]["model"], "gpt-6.3-astra")
        self.assertEqual(chats[0]["history"], [])
        self.assertEqual(chats[1]["history"], [{"user": "Привет", "assistant": "Ответ 1"}])
        self.assertEqual(chats[3]["history"], chats[2]["history"])
        self.assertEqual(chats[4]["message"], "push")
        self.assertEqual(chats[4]["history"], [])
        self.assertFalse((self.home / ".local/share/bandleader").exists())
        self.assertFalse((self.home / "imports").exists())

    @unittest.skipUnless(os.environ.get("BANDLEADER_TEST_BIN"), "Rust CLI")
    def test_coordinator_permissions_and_isolation(self):
        out = self.cli(answers="Привет\nn\npassword=example123\n/exit\n")
        self.assertIn("Billing safeguards unconfirmed", out)
        self.assertIn("Nothing sent", out)
        self.assertNotIn("example123", out)
        (self.home / "logged-out").touch()
        self.assertIn("login unverified", self.cli(answers="Привет\ny\n/exit\n"))
        self.assertFalse((self.home / "requests").exists())
        (self.home / "logged-out").unlink()
        with self.config.open("a") as f:
            f.write('[planner]\nprovider="claude"\nmodel="claude-opus-5-5"\n')
        out = self.cli(answers="Первый вопрос\ny\n/cd ..\nВторой вопрос\ny\n/exit\n")
        self.assertIn("claude-opus-5-5 › Ответ 1", out)
        self.assertIn("Astra › Ответ 1", out)
        self.assertEqual(out.count("Confirm subscription quota"), 2)
        chats = [json.loads(line) for line in (self.home / "chats").read_text().splitlines()]
        self.assertEqual(chats[0]["project"], "repo")
        self.assertIsNone(chats[1]["project"])
        self.assertEqual(chats[1]["history"], [])

    @unittest.skipUnless(os.environ.get("BANDLEADER_TEST_BIN"), "Rust CLI")
    def test_coordinator_read_only_checkpoint(self):
        self.cli("new", "private task details", "--id", "demo", answers="y\ny\na\n")
        status = json.loads(self.cli("status"))
        run = Path(status["artifacts"])
        before = {p: p.read_bytes() for p in run.rglob("*") if p.is_file()}
        self.cli(answers="Какой статус?\ny\n/status\nЧто ещё?\n/exit\n")
        self.assertEqual(before, {p: p.read_bytes() for p in run.rglob("*") if p.is_file()})
        text = (self.home / "chats").read_text()
        self.assertNotIn("private task details", text)
        self.assertNotIn(str(run), text)
        checkpoint = json.loads(text.splitlines()[0])["checkpoint"]
        self.assertEqual(checkpoint["stage"], "completed")
        self.assertTrue(checkpoint["tests_passed"])
        self.assertEqual(checkpoint["completed_tasks"], 2)

    @unittest.skipUnless(os.environ.get("BANDLEADER_TEST_BIN"), "Rust CLI")
    def test_session_switch_project_and_linear_preview(self):
        self.meta_repo()
        out = self.cli(answers='/cd ..\n/cd "repo"\nDEMO-23 --preview\n/quit\n')
        self.assertIn("Outside Git", out)
        self.assertIn('"id": "DEMO-23"', out)
        self.assertIn('"alias": "web"', out)
        self.assertFalse((self.home / ".local/share/bandleader").exists())
        self.assertFalse((self.home / "requests").exists())

    @unittest.skipUnless(os.environ.get("BANDLEADER_TEST_BIN"), "Rust CLI")
    def test_manual_batch_requires_confirmation_after_review_and_audit(self):
        (self.home / "manual").touch()
        with self.config.open("a") as f:
            f.write("[run]\naudit=true\n")
        self.cli("new", "demo", "--id", "demo", answers="y\ny\na\nn\n", expected=1)
        report = json.loads(self.cli("report"))
        self.assertEqual(report["stage"], "acceptance")
        self.assertEqual(report["pending_acceptance"], {"3": "1.3 verify on device"})
        self.assertIn("review", report)
        self.assertIn("audit", report)
        calls = self.calls()
        self.assertEqual(calls, ["plan", "implementation", "implementation", "review",
                                 "audit", "implementation", "review", "audit"])
        work = Path(report["worktree"])
        tasks = work / "openspec/changes/demo/tasks.md"
        self.assertIn("[ ] 1.3", tasks.read_text())
        self.cli("resume", answers="y\n")
        self.assertEqual(calls, self.calls())
        self.assertIn("[x] 1.3", tasks.read_text())
        report = json.loads(self.cli("report"))
        self.assertTrue(report["manual_checks"]["confirmed"])
        self.assertEqual(report["status"], "completed")

    @unittest.skipUnless(os.environ.get("BANDLEADER_TEST_BIN"), "Rust CLI")
    def test_recover_saved_verification_with_exhausted_fixes(self):
        (self.home / "legacy").touch()
        (self.home / "failonce").touch()
        with self.config.open("a") as f:
            f.write("[run]\nfixes=1\n")
        self.cli("new", "demo", "--id", "demo", answers="y\ny\na\n", expected=1)
        status = json.loads(self.cli("status"))
        self.assertEqual((status["stage"], status["batch"], status["fixes"]), ("implementation", 3, 1))
        calls = self.calls()
        self.assertIn("Static analysis only", self.cli("resume", answers="y\nq\n", expected=1))
        self.assertEqual(calls, self.calls())
        self.cli("resume", answers="y\nv\nn\n", expected=1)
        self.assertEqual(self.calls(), calls + ["review"])
        status = json.loads(self.cli("status"))
        self.assertEqual(status["stage"], "acceptance")
        self.assertEqual(status["fixes"], 1)
        self.assertTrue((Path(status["artifacts"]) / "batches/v1-003/try-1/tests.json").is_file())
        self.assertIn("[ ] 1.3", (Path(status["worktree"]) / "openspec/changes/demo/tasks.md").read_text())

    @unittest.skipUnless(os.environ.get("BANDLEADER_TEST_BIN"), "Rust CLI")
    def test_code_batch_cannot_pass_with_empty_edits(self):
        (self.home / "no-edits").touch()
        out = self.cli("new", "demo", "--id", "demo", answers="y\ny\na\nv\n", expected=1)
        self.assertIn("Expected implementation edits", out)
        self.assertNotIn("[V]erification only", self.cli("resume", answers="y\nv\n", expected=1))
        self.assertEqual(self.calls(), ["plan", "implementation", "implementation"])
        self.assertEqual(json.loads(self.cli("status"))["stage"], "implementation")

    @unittest.skipUnless(os.environ.get("BANDLEADER_TEST_BIN"), "Rust CLI")
    def test_blocked_plan_and_old_validate_checkpoint(self):
        blocked = self.home / "blocked-plan"
        blocked.touch()
        output = self.cli("new", "Изменить профиль", "--id", "demo", answers="y\ny\n", expected=1)
        self.assertIn("Blocked. No available tool", output)
        self.assertNotIn("Validate", output)
        status = json.loads(self.cli("status"))
        self.assertEqual(status["stage"], "plan")
        run = Path(status["artifacts"])
        self.assertFalse((run / "plan.json").exists())
        self.assertFalse((Path(status["worktree"]) / "openspec/changes/demo/tasks.md").exists())
        self.assertEqual(self.calls(), ["plan"])

        # 0.3.0 recorded this response as a plan and advanced to Validate.
        state = json.loads((run / "state.json").read_text())
        state["stage"] = "validate"
        (run / "state.json").write_text(json.dumps(state))
        (run / "plan.json").write_bytes((run / "plan-1.json").read_bytes())
        paused = self.cli("resume", answers="y\nn\n", expected=1)
        self.assertIn("Planner returned no task batches", paused)
        self.assertNotIn("No deltas found", paused)
        self.assertEqual(self.calls(), ["plan"])
        blocked.unlink()
        output = self.cli("resume", answers="y\ny\nq\n", expected=1)
        self.assertNotIn("Baseline", output)
        self.assertEqual(json.loads(self.cli("status"))["stage"], "approve")
        self.assertEqual(self.calls(), ["plan", "plan"])
        self.assertTrue((run / "plan-2.json").exists())

    def test_full_cycle(self):
        for flag in ("skill", "bad", "failonce"):
            (self.home / flag).touch()
        folder = self.root / ".agents/skills/style"
        folder.mkdir(parents=True)
        (folder / "SKILL.md").write_text("---\nname: style\ndescription: code style\n---\nStyle.")
        with self.config.open("a") as f:
            f.write('[run]\ninterview=true\naudit=true\n'
                    '[[skills.rules]]\npaths=["src/**"]\nroles=["developer"]\nskills=["style"]\n')
        self.cli("new", "demo", "--id", "demo", answers="y\ny\ny\n\na\n")
        report = json.loads(self.cli("report"))
        self.assertEqual(report["status"], "completed")
        self.assertEqual(report["fixes"], 2)
        self.assertEqual(self.calls(), ["interview", "interview", "plan", "format", "implementation",
                                       "implementation", "implementation", "review", "audit",
                                       "implementation", "review", "audit"])
        work = Path(report["worktree"])
        self.assertEqual((work / "second.txt").read_text(), "two!")
        self.assertFalse((self.root / "second.txt").exists())
        self.assertEqual((work / "openspec/changes/demo/tasks.md").read_text().count("[x]"), 2)
        run = Path(report["artifacts"])
        self.assertEqual(json.loads((run / "answers.json").read_text())[0]["answer"], "test")
        self.assertNotIn("never-copy", (run / "changes.diff").read_text())
        self.assertIn("second.txt", (run / "changes.diff").read_text())

    def test_pause_quota_existing_and_snapshot(self):
        (self.home / "existing").touch()
        change = self.root / "openspec/changes/demo"
        change.mkdir(parents=True)
        (change / "user-note.md").write_text("only this change")
        (change / "заметка.md").write_text("Локальная задача")
        (self.root / "local.txt").write_text("private draft")
        self.cli("run", "demo", answers="y\ny\nq\n", expected=1)
        status = json.loads(self.cli("status"))
        self.assertEqual(status["stage"], "approve")
        work = Path(status["worktree"])
        artifact = Path(status["artifacts"]) / "state.json"
        state = json.loads(artifact.read_text())
        files = {}
        for p in sorted((work / "openspec/changes/demo").rglob("*")):
            if p.is_file():
                files[str(p.relative_to(work))] = [p.stat().st_mode, hashlib.sha256(p.read_bytes()).hexdigest()]
        previous = json.dumps([state["base"] + "\n", files]).encode()
        self.assertEqual(state["revision"], hashlib.sha256(previous).hexdigest())
        # Version 0.1 omitted optional fields before the first approval.
        state.pop("approved_revision", None)
        state.pop("review_fix", None)
        artifact.write_text(json.dumps(state))
        self.cli("new", "another", expected=1)
        (self.home / "quota").touch()
        self.config.write_text("[checks]\ntests=['false']\n")
        self.assertIn("quota/limit", self.cli("resume", answers="y\na\n", expected=1))
        (self.home / "quota").unlink()
        self.cli("resume", answers="y\n")
        self.assertEqual(self.calls().count("plan"), 1)
        self.assertEqual(json.loads(self.cli("report"))["status"], "completed")
        self.assertEqual({p.name for p in change.iterdir()}, {"user-note.md", "заметка.md"})

    def test_blocker_reapproval_and_budget(self):
        (self.home / "block").touch()
        (self.home / "reject").touch()
        self.cli("new", "demo", answers="y\ny\na\na\n", expected=1)
        self.assertEqual(self.calls().count("plan"), 2)
        self.assertEqual(self.calls().count("review"), 3)
        self.assertEqual(json.loads(self.cli("report"))["status"], "failed")

    def test_invalid_format_and_unexpected_model_pause(self):
        for flag in ("bad", "bad-again", "wrong-model", "native"):
            (self.home / flag).touch()
        folder = self.root / ".agents/skills/style"
        folder.mkdir(parents=True)
        (folder / "SKILL.md").write_text("Style.")
        self.cli("new", "demo", "--skill", "planner:native:codex:style",
                 answers="y\ny\ny\n", expected=1)
        self.assertEqual(self.calls(), ["plan", "format"])
        self.assertEqual(json.loads(self.cli("status"))["stage"], "plan")
        output = self.cli("resume", answers="y\na\n", expected=1)
        self.assertIn("different model", output)
        status = json.loads(self.cli("status"))
        self.assertEqual(status["stage"], "implementation")
        self.assertFalse((Path(status["worktree"]) / "src/value.txt").exists())
        self.assertEqual(self.calls(), ["plan", "format", "plan", "implementation"])

    def test_preflight_and_baseline(self):
        (self.home / "key").touch()
        self.assertIn("unverified", self.cli("doctor", expected=1))
        self.cli("new", "demo", answers="y\n", expected=1)
        (self.home / "key").unlink()
        self.cli("new", "demo", answers="y\nn\n", expected=1)
        self.config.write_text("[checks]\ntests=['false']\n")
        self.assertIn("Baseline failed", self.cli("new", "demo", answers="y\ny\n", expected=1))
        self.assertFalse((self.home / "requests").exists())
        self.cli("cancel", answers="y\n")
        self.assertEqual(json.loads(self.cli("status"))["stage"], "cancelled")

    def test_config(self):
        self.cli("config", answers="1\n1\n1\nmedium\ns\n")
        self.cli("config", "--project", answers="3\n3\nclaude-opus-5-5\nlow\ns\n")
        self.assertIn('effort = "low"', self.config.read_text())
        self.assertIn('effort = "medium"', (self.home / ".config/bandleader/config.toml").read_text())
        self.assertNotIn("planner", self.config.read_text())
        self.cli("init", answers="\n\ny\n")
        self.assertIn("check.py", self.config.read_text())

    def test_interrupt_at_prompt(self):
        with subprocess.Popen(self.command("config"), cwd=self.root, env=self.env,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.STDOUT) as proc:
            try:
                self.assertTrue(proc.stdout.readline())
                proc.send_signal(signal.SIGINT)
                self.assertEqual(proc.wait(timeout=3), 130)
            finally:
                proc.kill()
        self.assertFalse((self.home / ".config/bandleader/config.toml").exists())

    def test_skill_cli_and_tamper_detection(self):
        folder = self.home / "style"
        folder.mkdir()
        skill = folder / "SKILL.md"
        skill.write_text("Apply project conventions.")
        self.cli("skills", "add", str(folder))
        self.assertIn("style", self.cli("skills", "list"))
        self.assertIn("Apply project conventions.", self.cli("skills", "show", "style"))
        self.cli("new", "demo", "--skill", "developer:style", answers="y\ny\ny\nq\n", expected=1)
        skill.write_text("Unexpected instruction.")
        self.assertIn("Skill changed after approval", self.cli("resume", answers="y\na\n", expected=1))
        self.assertEqual(self.calls(), ["plan"])

    def meta_repo(self):
        (self.root / ".gitignore").write_text("repos/*\n")
        (self.root / "AGENTS.md").write_text("old")
        (self.root / "openspec/config.yaml").unlink()
        (self.root / "openspec").rmdir()
        self.config.unlink()
        shared = self.root / ".agents/skills/shared"
        shared.mkdir(parents=True)
        (shared / "SKILL.md").write_text("Check both services.")
        members = []
        for alias in ["api", "web"]:
            name = "service-" + alias
            path = "repos/" + name
            child = self.root / path
            child.mkdir(parents=True)
            members.append(dict(alias=alias, name=name, path=path, verifyCommands=["python3 test.py"]))
            (child / ".env").write_text("SECRET=hidden")
            (child / "private.txt").write_text("never send")
            (child / "test.py").write_text("from pathlib import Path\n"
                "assert Path('marker').read_text()==Path.cwd().name\n"
                "v = Path('value')\nassert not v.exists() or v.read_text() in ('old','done')\n")
            (child / "marker").write_text(name)
            if alias == "api":
                (child / "value").write_text("old")
            self.git("-C", path, "init", "-q")
            self.git("-C", path, "add", ".")
            self.git("-C", path, "-c", "user.name=Test", "-c", "user.email=t@example.org",
                     "commit", "-qm", "child")
            (child / "local.txt").write_text("uncommitted")
        (self.root / "repos.json").write_text(json.dumps(dict(repositories=members)))
        self.git("add", "-A")
        self.git("-c", "user.name=Test", "-c", "user.email=t@example.org", "commit", "-qm", "meta")
        self.config.write_text('[skills]\nexclude=["repos/service-api/private.txt"]\n')

    @unittest.skipUnless(os.environ.get("BANDLEADER_TEST_BIN"), "Rust CLI")
    def test_meta_linear(self):
        self.meta_repo()
        self.cli("linear", "demo-23", "--skill", "planner:shared", answers="y\ny\ny\nq\n", expected=1)
        status = json.loads(self.cli("status"))
        self.assertEqual(status["stage"], "approve")
        work = Path(status["worktree"])
        self.assertEqual(len(status["repositories"]), 2)
        self.assertEqual(json.loads((Path(status["artifacts"]) / "linear.json").read_text())["id"], "DEMO-23")
        (self.root / "repos.json").write_text("{}")
        (work / "repos/service-api/value").write_text("changed")
        self.assertIn("Unexpected edits", self.cli("resume", answers="y\nn\n", expected=1))
        (work / "repos/service-api/value").write_text("old")
        (self.home / "escape").touch()
        self.assertIn("outside selected", self.cli("resume", answers="y\na\n", expected=1))
        self.assertEqual((work / "AGENTS.md").read_text(), "old")
        (self.home / "escape").unlink()
        self.cli("resume", answers="y\n")
        report = json.loads(self.cli("report"))
        self.assertEqual(report["status"], "completed")
        self.assertEqual((self.home / "imports").read_text(), "read\n")
        self.assertEqual(self.calls().count("plan"), 1)
        for repo in report["repositories"]:
            self.assertEqual((Path(repo["worktree"]) / "value").read_text(), "done")
            self.assertIn(repo["path"] + "/value", report["paths"])
        self.assertEqual((self.root / "repos/service-api/value").read_text(), "old")
        self.assertFalse((self.root / "repos/service-web/value").exists())
        self.assertFalse((self.root / "openspec").exists())

    @unittest.skipUnless(os.environ.get("BANDLEADER_TEST_BIN"), "Rust CLI")
    def test_meta_preview(self):
        self.meta_repo()
        args = ["linear", "DEMO-23", "--preview"]
        preview = json.loads(self.cli(*args))
        self.assertEqual([r["alias"] for r in preview["repositories"]], ["api", "web"])
        saved = self.home / "issue.json"
        saved.write_text(json.dumps(dict(id="DEMO-23", title="No matching repos")))
        args.extend(["--file", str(saved)])
        self.assertIn("--repo", self.cli(*args, expected=1))
        self.assertIn("Available", self.cli(*args, "--repo", "unknown", expected=1))
        self.assertEqual(len(json.loads(self.cli(*args, "--repo", "api"))["repositories"]), 1)
        data = json.loads((self.root / "repos.json").read_text())
        data["repositories"][0]["path"] = "../outside"
        (self.root / "repos.json").write_text(json.dumps(data))
        self.assertIn("Unsafe path", self.cli(*args, "--repo", "api", expected=1))
        self.assertFalse((self.home / "requests").exists())
        self.assertFalse((self.home / ".local/share/bandleader").exists())

    @unittest.skipUnless(os.environ.get("BANDLEADER_TEST_BIN"), "Rust CLI")
    def test_push_checkpoint_and_resume(self):
        remote = self.local_origin(self.root, "solo")
        (self.home / "legacy").touch()
        self.cli("new", "demo", "--id", "demo", answers="y\ny\na\n", expected=1)
        status = json.loads(self.cli("status"))
        work = Path(status["worktree"])
        run = Path(status["artifacts"])
        calls = self.calls()
        state = (run / "state.json").read_bytes()
        self.github_fixture()
        self.assertIn("unfinished", self.cli("push", "--dry-run"))
        self.assertIn("Invalid branch", self.cli("push", "--branch", "bad..name", expected=1))
        (run / "pending.json").write_text("{}")
        self.assertIn("Incomplete checkpoint", self.cli("push", expected=1))
        (run / "pending.json").unlink()
        (work / "surprise").write_text("local edit")
        self.assertIn("Worktree changed", self.cli("push", answers="y\n", expected=1))
        (work / "surprise").unlink()
        self.cli("push", answers="n\n")
        self.assertEqual(self.git_output(remote, "for-each-ref"), "")
        self.cli("push", "--branch", "feature/custom", answers="y\n")
        draft = json.loads((self.home / (work.name + ".json")).read_text())
        self.assertTrue(draft["draft"])
        self.assertEqual(draft["head"], "feature/custom")
        self.assertNotIn("Checks passed", draft["body"])
        self.assertEqual(self.git_output(remote, "diff", "--name-only", "feature/custom^", "feature/custom"),
                         "second.txt\nsrc/value.txt")
        self.assertEqual((run / "state.json").read_bytes(), state)
        self.assertEqual(self.calls(), calls)
        self.cli("resume", answers="y\nv\nn\n", expected=1)
        self.assertEqual(json.loads(self.cli("status"))["stage"], "acceptance")

    @unittest.skipUnless(os.environ.get("BANDLEADER_TEST_BIN"), "Rust CLI")
    def test_push_meta_preflight_conflict_and_retry(self):
        self.meta_repo()
        api, web = (self.root / "repos" / ("service-" + name) for name in ("api", "web"))
        first, second = self.local_origin(api, "api"), self.local_origin(web, "web")
        self.cli("linear", "demo-23", "--skill", "planner:shared", answers="y\ny\ny\na\n")
        report = json.loads(self.cli("report"))
        work = Path(report["worktree"])
        calls = self.calls()
        preview = self.cli("push", "--preview")
        branch = "feature/DEMO-23-update-the-profile"
        self.assertIn("origin/" + branch, preview)
        self.assertNotIn("openspec", preview)
        self.assertNotIn("local.txt", preview)
        self.assertEqual(self.git_output(first, "for-each-ref"), "")
        self.assertEqual(self.git_output(second, "for-each-ref"), "")
        self.git("-C", str(web), "push", "-q", "origin", "HEAD:refs/heads/feature/taken")
        self.assertIn("already exists", self.cli("push", "--branch", "feature/taken", answers="y\n", expected=1))
        self.assertEqual(self.git_output(first, "for-each-ref"), "")
        self.assertEqual(self.git_output(second, "rev-parse", "feature/taken"), self.git_output(web, "rev-parse", "HEAD"))
        hook = second / "hooks/pre-receive"
        hook.write_text("#!/bin/sh\nexit 1\n")
        hook.chmod(0o700)
        self.assertIn("[web] Push failed", self.cli("push", answers="y\n", expected=1))
        published = self.git_output(first, "rev-parse", branch)
        hook.unlink()
        self.assertIn("[api] Already published", self.cli("push", answers="y\n"))
        self.assertEqual(self.git_output(first, "rev-parse", branch), published)
        self.assertEqual(self.cli("push", answers="y\n").count("Already published"), 2)
        for repo, remote in zip(report["repositories"], [first, second]):
            child = work / repo["path"]
            self.assertEqual(self.git_output(remote, "show", branch + ":value"), "done")
            self.assertEqual(self.git_output(remote, "rev-parse", branch + "^"), repo["base"])
            self.assertEqual(self.git_output(remote, "diff", "--name-only", branch + "^", branch), "value")
            self.assertEqual(self.git_output(child, "rev-parse", "HEAD"), repo["base"])
            self.assertEqual(self.git_output(child, "diff", "--cached", "--name-only"), "")
        self.assertEqual(self.git_output(api, "show", "HEAD:value"), "old")
        self.assertFalse((web / "value").exists())
        self.assertEqual(self.calls(), calls)
        self.assertEqual(json.loads(self.cli("report")), report)

    @unittest.skipUnless(os.environ.get("BANDLEADER_TEST_BIN"), "Rust CLI")
    def test_github_pull_requests_for_existing_branches(self):
        self.meta_repo()
        for alias in ("api", "web"):
            self.local_origin(self.root / "repos" / ("service-" + alias), alias)
        self.cli("linear", "demo-23", "--skill", "planner:shared", answers="y\ny\ny\na\n")
        self.github_fixture()
        calls = self.calls()
        self.assertEqual(self.cli("push", "--preview").count("PR → fixture/"), 2)
        self.assertIn("Draft PR", self.cli("push", "--draft", "--preview"))
        self.cli("push", answers="n\n")
        self.assertFalse((self.home / "github.log").exists())
        (self.home / "offline").touch()
        self.assertIn("GitHub CLI", self.cli("push", answers="y\n", expected=1))
        self.assertEqual(self.git_output(self.home / "api.git", "for-each-ref"), "")
        (self.home / "offline").unlink()
        log = self.home / "github.log"
        log.unlink()
        self.cli("push", "--no-pr", answers="y\n")
        self.assertFalse(log.exists())
        (self.home / "reject-pr").touch()
        out = self.cli("push", answers="y\n", expected=1)
        self.assertEqual(out.count("Already published"), 2)
        self.assertIn("Created PR: https://github.com/fixture/service-api/pull/21", out)
        self.assertIn("[web] Branch published", out)
        (self.home / "reject-pr").unlink()
        out = self.cli("push", answers="y\n")
        self.assertIn("Existing PR: https://github.com/fixture/service-api/pull/21", out)
        self.assertIn("Created PR: https://github.com/fixture/service-web/pull/21", out)
        self.assertEqual(self.cli("push", answers="y\n").count("Existing PR:"), 2)
        for alias, expected, other in [("api", "first", "second"), ("web", "second", "first")]:
            data = json.loads((self.home / ("service-" + alias + ".json")).read_text())
            self.assertEqual(data["head"], "feature/DEMO-23-update-the-profile")
            self.assertIn("DEMO-23", data["title"])
            self.assertFalse(data["draft"])
            self.assertIn(expected, data["body"])
            self.assertNotIn(other, data["body"])
            self.assertIn("python3 test.py", data["body"])
            self.assertNotIn("See service-api", data["body"])
        self.assertEqual(self.calls(), calls)
