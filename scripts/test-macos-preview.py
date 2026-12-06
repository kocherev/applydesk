"""Run the archived app through its first local application using Rune's headless UI."""
import json
import os
from pathlib import Path
import plistlib
import subprocess
import sys
from tempfile import TemporaryDirectory


def check_archive(archive, scratch):
    subprocess.run(["ditto", "-x", "-k", archive, scratch], check=True)
    app = scratch / "ApplyDesk.app"
    contents = app / "Contents"
    info = plistlib.loads((contents / "Info.plist").read_bytes())
    assert info["CFBundleIdentifier"] == "dev.applydesk.desktop"
    assert (contents / "Resources" / info["CFBundleIconFile"]).stat().st_size > 0
    binary = contents / "MacOS" / info["CFBundleExecutable"]
    subprocess.run(["codesign", "--verify", "--strict", app], check=True)
    assert subprocess.check_output(["lipo", "-archs", binary], text=True).strip() == "arm64"
    assert info["CFBundleShortVersionString"] in archive.name
    check_workflow(binary, scratch)


def check_workflow(binary, scratch):
    desk = scratch / "desk.json"
    tree = scratch / "tree.json"
    script = scratch / "events.json"
    home = scratch / "isolated-home"
    home.mkdir()

    def launch(*steps, snap=False, close=None, workspace=None, size="1160x740"):
        events = []
        for step in steps:
            if isinstance(step, tuple):
                key, value = step
                events.append({"key": key})
                events.append({"paste": value})
            else:
                events.append({"key": step})
        if close:
            events.append({close: True})
        for index, event in enumerate(events, 1):
            event["t"] = index / 5
        script.write_text(json.dumps(events))
        args = [binary, "--script", script, "--at", str(len(events) / 5 + 0.4),
                "--tree", tree, "--size", size]
        if snap:
            args.extend(["--snap", scratch / "welcome.png"])
        subprocess.run(args, check=True, timeout=60, cwd=scratch,
                       env={**os.environ, "HOME": str(home),
                            "APPLYDESK_DATA_PATH": str(workspace or desk)})
        return None if close else tree.read_text()

    def compact_controls(tree_text, *keys):
        nodes = {node.get("key"): node for node in json.loads(tree_text)["elements"]}
        for key in keys:
            node = nodes[key]
            x, y, w, h = node["rect"]
            assert node["focusable"] and min(w, h) >= 24, f"{key} is not a usable control"
            assert 0 <= x and x + w <= 741 and 42 <= y and y + h <= 591, (
                f"{key} is clipped at the minimum window size")

    welcome = launch(snap=True, size="740x590")
    compact_controls(welcome, "start-find", "start-fresh", "open-demo", "start-chatgpt")
    assert (scratch / "welcome.png").stat().st_size > 0
    find_desk = scratch / "find-desk.json"
    discovery = launch("start-find", workspace=find_desk, size="740x590")
    assert "keywords" in discovery and "discovery-location" in discovery, (
        "Find roles must open the search inputs without a provider")
    role_input = next(node for node in json.loads(discovery)["elements"] if node.get("key") == "keywords")
    assert role_input["focused"], "First search must let users type immediately"
    assert json.loads(find_desk.read_text())["onboarded"] is True
    saved_search = launch("empty-find", ("keywords", "Voice AI Engineer"),
                          ("discovery-location", "Miami, FL"), "save-search-defaults",
                          workspace=find_desk)
    assert "Saved on this Mac" in saved_search
    preferred = json.loads(find_desk.read_text())
    assert (preferred["preferred_role"], preferred["preferred_location"]) == (
        "Voice AI Engineer", "Miami, FL")
    reopened_search = launch("empty-find", workspace=find_desk)
    assert all(value in reopened_search for value in ("Voice AI Engineer", "Miami, FL")), (
        "Saved preferences must prefill the next search after relaunch")

    connect_desk = scratch / "connect-desk.json"
    connect = launch("start-chatgpt", workspace=connect_desk, size="740x590")
    assert "provider-chatgpt" in connect and "sign-in" in connect, (
        "ChatGPT setup must open the connection choice without signing in")
    compact_controls(connect, "sign-in", "close-account")
    assert not (home / "Library/Application Support/ApplyDesk/chatgpt-auth.json").exists(), (
        "Opening optional setup must not start OAuth registration")
    assert json.loads(connect_desk.read_text())["onboarded"] is True

    demo = launch("open-demo", "view-board", "board-job-0", "tab-Packet")
    assert "copy-packet" in demo and not desk.exists(), "Demo must leave the local workspace empty"
    compact_packet = launch("open-demo", "tab-Packet", size="740x590")
    compact_controls(compact_packet, "copy-packet", "save-evidence")
    copy_row = next(node["rect"] for node in json.loads(compact_packet)["elements"]
                    if node.get("key") == "copy-packet")
    assert copy_row[1] + copy_row[3] <= 562, "Packet actions must clear the status footer"

    started = launch("start-fresh")
    assert "empty-add" in started and "empty-profile" in started
    launch("empty-profile", ("profile-linkedin", "https://www.linkedin.com/in/example/"),
           "copy-resume-prompt", "close-profile")
    assert not json.loads(desk.read_text())["profile"]["linkedin_url"], (
        "An unsuccessful copy must not silently save a cancelled edit")

    reopened = launch()
    assert "empty-add" in reopened and "start-fresh" not in reopened
    assert json.loads(desk.read_text())["onboarded"] is True

    packet = launch("empty-add", "manual-mode",
                    ("role-url", "https://example.org/jobs/42"),
                    ("manual-company", "Example Studio"), ("manual-title", "Support engineer"),
                    "confirm-add", "tab-Packet", ("evidence", "Wrote six help articles"),
                    ("role-notes", "Ask about weekend coverage"), "copy-packet")
    # Rune's CLI has no pasteboard host. The Copy action still saves the packet inputs.
    assert "Evidence saved" in packet, "Copy packet did not save the edited evidence"
    saved = json.loads(desk.read_text())
    assert saved["evidence"] == "Wrote six help articles"
    job, = saved["jobs"]
    assert (job["title"], job["notes"], job["stage"]) == (
        "Support engineer", "Ask about weekend coverage", "Found")

    fit = launch("tab-Overview", "ask-fit",
                 ("fit-question", "Does the posting confirm the work location?"))
    assert "fit-connect" in fit and "fit-question" in fit and "send-draft" not in fit, (
        "Without a provider, the role review should offer setup only, not send anything")
    assert not (home / "Library/Application Support/ApplyDesk/chatgpt-auth.json").exists()

    confirm = launch("edit-stage", "stage-Ready", "edit-stage", "stage-Applied", size="740x590")
    compact_controls(confirm, "cancel-applied", "confirm-applied")
    launch("edit-stage", "stage-Applied", "cancel-applied")
    job, = json.loads(desk.read_text())["jobs"]
    assert job["stage"] == "Ready" and not job["submitted_on"]

    launch("edit-stage", "stage-Applied", "confirm-applied", "tab-Follow-up",
           ("contacts", "Sam (fictional)"), ("follow-up", "Thursday - send work sample"),
           "save-followup")
    job, = json.loads(desk.read_text())["jobs"]
    assert job["stage"] == "Applied" and job["submitted_on"]
    launch("edit-outcome", "outcome-Offer", "edit-outcome", "outcome-Accepted offer")
    job, = json.loads(desk.read_text())["jobs"]
    assert job["stage"] == "Applied" and job["outcome"] == "Accepted"
    launch("edit-outcome", "outcome-Open")
    follow_up = launch("tab-Follow-up", "copy-follow-up")
    for value in ["Sam (fictional)", "Thursday - send work sample", "copy-follow-up"]:
        assert value in follow_up, f"Follow-up after relaunch is missing {value!r}"
    launch("tab-Follow-up", ("follow-up", " + add QA proof"), close="close_request")
    job, = json.loads(desk.read_text())["jobs"]
    assert "add QA proof" in job["follow_up"], "Edits should be flushed on normal close"
    launch("tab-Follow-up", ("contacts", " QA quit check"), close="quit_request")
    job, = json.loads(desk.read_text())["jobs"]
    assert "QA quit check" in job["contacts"], "Edits should be flushed on normal quit"



if __name__ == "__main__":
    with TemporaryDirectory(prefix="applydesk-acceptance-") as directory:
        if len(sys.argv) == 3 and sys.argv[1] == "--binary":
            check_workflow(Path(sys.argv[2]).resolve(), Path(directory))
            print("Verified first launch, demo isolation, packet, profile cancellation and note persistence.")
        elif len(sys.argv) == 2:
            check_archive(Path(sys.argv[1]).resolve(), Path(directory))
            print("Verified extracted arm64 bundle, first launch, demo isolation, packet, status and follow-up.")
        else:
            raise SystemExit("Usage: python3 scripts/test-macos-preview.py path/to/archive.zip | --binary path/to/applydesk")
