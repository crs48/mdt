#!/usr/bin/env python3
"""Exercise CLI and MCP permissions against one disposable, local-only profile."""

import argparse
import json
import os
from pathlib import Path
import signal
import subprocess
import tempfile


def check(binary, profile, standalone):
    command = [binary, "--profile", str(profile)]
    env = {**os.environ, "MDT_EPHEMERAL_PROFILE": str(profile)}

    def run(*args, stdin=None, expected=0):
        proc = subprocess.run(
            [*command, *args], input=stdin, text=True, capture_output=True,
            env=env, timeout=20,
        )
        assert proc.returncode == expected, (args, proc.stdout, proc.stderr)
        return proc.stdout

    def cli(*args, **kwargs):
        value = json.loads(run(*args, **kwargs))
        assert value["schema_version"] == 1
        assert value["ok"] == (kwargs.get("expected", 0) == 0), value
        return value.get("data")

    def mcp(method, params, *flags):
        req = {"jsonrpc": "2.0", "id": 1, "method": method, "params": params}
        reply = json.loads(run("mcp", *flags, stdin=json.dumps(req) + "\n"))
        return reply["result"]

    proposals = "--allow-proposals"
    network = "--allow-network"
    private = "--include-private"
    public = cli("tools")
    assert not profile.exists()  # Discovery must never initialize an identity.
    cli("init", "--name", "Agent tools test")
    assert public == mcp("tools/list", {})
    default_names = {tool["name"] for tool in public["tools"]}
    assert {"library_stats", "read_post", "search_posts", "read_thread",
            "find_conversation_partners", "search_posts_by_date"} <= default_names
    assert not {"search_network", "list_following"} & default_names
    assert not any(name.startswith("propose_") for name in default_names)
    all_tools = cli("tools", private, proposals, network)
    assert all_tools == mcp("tools/list", {}, private, proposals, network)
    names = {tool["name"] for tool in all_tools["tools"]}
    assert {"search_network", "list_following", "propose_post", "propose_follow"} <= names
    assert not {"agent_pending", "agent_decide", "approve", "post"} & names

    draft = {"body": "A proposed post"}
    tool = {"name": "propose_post", "arguments": draft}
    assert mcp("tools/call", tool)["isError"]
    notification = {"jsonrpc": "2.0", "method": "tools/call", "params": tool}
    assert run("mcp", proposals, stdin=json.dumps(notification) + "\n") == ""
    cli("tool", "propose_post", "-", stdin=json.dumps(draft), expected=1)
    cli("tool", "search_network", "-", proposals, stdin='{"text":"test"}', expected=1)
    cli("tool", "list_following", proposals, network, expected=1)
    cli("tool", "list_following", private)
    cli("tool", "library_stats", "-", stdin="[]", expected=1)
    assert cli("approvals", "list") == []

    file = profile / "args.json"
    file.write_text(json.dumps(draft))
    rejected = cli("tool", "propose_post", str(file), proposals)
    assert cli("approvals", "reject", rejected["id"])["approved"] is False
    cli("approvals", "approve", rejected["id"], expected=1)
    assert cli("tool", "library_stats")["posts"] == 0

    # Changing feed ranking requires a second, separate decision.
    before = cli("tool", "read_morning", proposals)
    plan = [1, "following", 100, [["boost", "reciprocal", 45], ["take", 20]]]
    ranking = {"base": before["revision"], "plan": json.dumps(plan)}
    change = cli("tool", "propose_morning", "-", proposals, stdin=json.dumps(ranking))
    assert cli("tool", "read_morning", proposals) == before
    assert cli("approvals", "approve", change["id"])["approved"]
    assert json.loads(cli("tool", "read_morning", proposals)["plan"]) == plan

    daemon = None
    try:
        if not standalone:
            # Keep the writable store locked so decisions have to use the local bridge.
            daemon = subprocess.Popen(
                [*command, "serve", "--local-only"], env=env, stdout=subprocess.PIPE, text=True,
            )
            ready = json.loads(daemon.stdout.readline())
            assert ready["ok"], ready
        proposed = mcp("tools/call", tool, proposals)["structuredContent"]["result"]
        [pending] = cli("approvals", "list")
        assert pending["id"] == proposed["id"] and pending["action"]["body"] == draft["body"]
        decision = {"name": "agent_decide", "arguments": {"id": pending["id"], "approve": True}}
        assert mcp("tools/call", decision, proposals, network)["isError"]
        assert cli("tool", "library_stats")["posts"] == 0
        assert cli("approvals", "approve", pending["id"])["approved"] is True
        assert cli("approvals", "list") == []
        cli("approvals", "approve", pending["id"], expected=1)
        [post] = cli("tool", "search_posts", "-", stdin='{"text":"proposed"}')["posts"]
        assert post["body"] == draft["body"]
        assert cli("read", post["id"])["metadata"]["ai"]
    finally:
        if daemon is not None:
            daemon.send_signal(signal.SIGINT)
            daemon.communicate(timeout=10)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", nargs="?", type=Path, default=Path("target/debug/mdt"))
    parser.add_argument("--standalone", action="store_true",
                        help="Use the standalone CLI for approvals on hosts without loopback sockets.")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="mdt-agent-tools-") as directory:
        check(str(args.binary.resolve()), Path(directory) / "profile", args.standalone)
    mode = "standalone" if args.standalone else "live bridge"
    print(f"PASS: CLI/MCP scopes, {mode} approvals, rejection, replay protection and signed AI credit")
