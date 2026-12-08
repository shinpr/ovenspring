"""Apply Cargo's release quarantine to RustSec fixes, keeping all other cargo-deny gates."""

import functools
import json
from itertools import takewhile
import os
from pathlib import Path
import subprocess
import sys
import tempfile


@functools.cache
def patch_is_quarantined(crate, requirement):
    # Ask Cargo to resolve the patched range under the workspace's actual registry policy.
    # Only a rejection of the direct requirement counts. Network and transitive failures block.
    with tempfile.TemporaryDirectory() as directory:
        manifest = Path(directory, "Cargo.toml")
        manifest.write_text(
            '[package]\nname = "advisory-probe"\nversion = "0.0.0"\nedition = "2024"\n'
            '[lib]\npath = "lib.rs"\n[dependencies]\n'
            f'{json.dumps(crate)} = {json.dumps(requirement)}\n'
        )
        Path(directory, "lib.rs").touch()
        probe = subprocess.run(
            ["cargo", "generate-lockfile", "--color", "never", "--manifest-path", str(manifest)],
            capture_output=True, text=True,
        )
    rejection = f'error: failed to select a version for the requirement `{crate} = "{requirement}"`'
    lines = probe.stderr.splitlines()
    if probe.returncode == 101 and rejection in lines:
        candidates = list(takewhile(
            lambda line: line.startswith("  version "), lines[lines.index(rejection) + 1:]
        ))
        if any(" is too new (published " in line for line in candidates) and all(
            " is too new (published " in line or line.endswith(" is yanked") for line in candidates
        ):
            return True
    if probe.returncode:
        print(probe.stderr, file=sys.stderr)
    return False


def main():
    audit = subprocess.run(
        ["cargo", "deny", "--format", "json", "check", "--audit-compatible-output"],
        capture_output=True, text=True,
    )
    patches = {}
    for line in audit.stdout.splitlines():
        for finding in json.loads(line)["vulnerabilities"]:
            if finding["package"]["source"] == "registry+https://github.com/rust-lang/crates.io-index":
                patches[finding["advisory"]["id"]] = finding["versions"]["patched"]

    deferred = 0
    errors = None
    for line in audit.stderr.splitlines():
        item = json.loads(line)
        fields = item["fields"]
        if item["type"] == "summary":
            errors = sum(check["errors"] for check in fields.values())
            continue
        message = fields.get("message", line)
        if fields.get("code") == "vulnerability" and fields["severity"] == "error":
            advisory = fields["advisory"]
            ranges = patches.get(advisory["id"], [])
            message = f'{advisory["id"]} ({advisory["package"]}): {message}'
            if ranges and all(patch_is_quarantined(advisory["package"], r) for r in ranges):
                deferred += 1
                prefix = "::warning::" if os.environ.get("GITHUB_ACTIONS") else "warning: "
                print(f"{prefix}{message}. Patched releases are still in Cargo's quarantine.")
                continue
        print(message, file=sys.stderr)
        for label in fields.get("labels", []):
            print(f'  {label["span"]}: {label["message"]}', file=sys.stderr)

    if audit.returncode == 1 and deferred and errors == deferred:
        return 0
    return audit.returncode


if __name__ == "__main__":
    sys.exit(main())
