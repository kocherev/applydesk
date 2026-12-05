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

    desk = scratch / "desk.json"
    tree = scratch / "tree.json"
    script = scratch / "events.json"

    def launch(*steps, snap=False):
        events = []
        for step in steps:
            if isinstance(step, tuple):
                key, value = step
                events.append({"key": key})
                events.append({"paste": value})
            else:
                events.append({"key": step})
        for index, event in enumerate(events, 1):
            event["t"] = index / 5
        script.write_text(json.dumps(events))
        args = [binary, "--script", script, "--at", str(len(events) / 5 + 0.4), "--tree", tree]
        if snap:
            args.extend(["--snap", scratch / "welcome.png"])
        subprocess.run(args, check=True, timeout=60, cwd=scratch,
                       env={**os.environ, "APPLYDESK_DATA_PATH": str(desk)})
        return tree.read_text()

    welcome = launch(snap=True)
    assert "start-fresh" in welcome and "open-demo" in welcome, "First launch lost workspace choices"
    assert (scratch / "welcome.png").stat().st_size > 0
    demo = launch("open-demo", "view-board", "board-job-0", "tab-Packet")
    assert "copy-packet" in demo and not desk.exists(), "Demo must leave the local workspace empty"

    started = launch("start-fresh")
    assert "empty-add" in started and "empty-profile" in started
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

    launch("stage-Ready", "stage-Applied", "cancel-applied")
    job, = json.loads(desk.read_text())["jobs"]
    assert job["stage"] == "Ready" and not job["submitted_on"]

    launch("stage-Applied", "confirm-applied", "tab-Follow-up",
           ("contacts", "Sam (fictional)"), ("follow-up", "Thursday - send work sample"),
           "save-followup")
    job, = json.loads(desk.read_text())["jobs"]
    assert job["stage"] == "Applied" and job["submitted_on"]
    launch("outcome-Offer", "outcome-Accepted offer")
    job, = json.loads(desk.read_text())["jobs"]
    assert job["stage"] == "Applied" and job["outcome"] == "Accepted"
    launch("outcome-Open")
    follow_up = launch("tab-Follow-up", "copy-follow-up")
    for value in ["Sam (fictional)", "Thursday - send work sample", "copy-follow-up"]:
        assert value in follow_up, f"Follow-up after relaunch is missing {value!r}"


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("Usage: python3 scripts/test-macos-preview.py path/to/archive.zip")
    with TemporaryDirectory(prefix="applydesk-acceptance-") as directory:
        check_archive(Path(sys.argv[1]).resolve(), Path(directory))
    print("Verified extracted arm64 bundle, first launch, demo isolation, packet, status and follow-up.")
