#!/usr/bin/env python3
"""Fetch the Sequence OpenAPI spec into docs/openapi.yaml and docs/openapi.json.

Both are gitignored: the spec is Sequence's, not ours. The JSON copy (made with
`yq`) feeds `tests/spec_conformance.rs`. Override the source with an arg or
SEQUENCE_OPENAPI_URL.

    python3 scripts/fetch_openapi.py [url]
"""

import os
import shutil
import subprocess
import sys
import urllib.request
from pathlib import Path

# The spec the Scalar docs at app.getsequence.io/api/platform load.
DEFAULT_URL = "https://app.getsequence.io/api/platform/v1/openapi"
DOCS = Path(__file__).resolve().parent.parent / "docs"
YAML = DOCS / "openapi.yaml"
JSON = DOCS / "openapi.json"


def main() -> int:
    url = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("SEQUENCE_OPENAPI_URL", DEFAULT_URL)
    print(f"fetching {url}")
    # A plain urllib User-Agent is WAF-blocked (403); a browser-style one passes.
    req = urllib.request.Request(
        url, headers={"User-Agent": "Mozilla/5.0 (compatible; sequence-rs fetch_openapi)"}
    )
    try:
        with urllib.request.urlopen(req) as resp:
            data = resp.read()
    except Exception as e:  # noqa: BLE001
        print(f"error: {e}", file=sys.stderr)
        return 1

    DOCS.mkdir(parents=True, exist_ok=True)
    YAML.write_bytes(data)
    print(f"wrote {len(data)} bytes to {YAML}")

    yq = shutil.which("yq")
    if yq is None:
        print("yq not found: skipped openapi.json (needed by tests/spec_conformance.rs)", file=sys.stderr)
        return 0
    converted = subprocess.run([yq, "-o=json", str(YAML)], capture_output=True, check=False)
    if converted.returncode != 0:
        print(f"yq failed: {converted.stderr.decode().strip()}", file=sys.stderr)
        return 1
    JSON.write_bytes(converted.stdout)
    print(f"wrote {len(converted.stdout)} bytes to {JSON}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
