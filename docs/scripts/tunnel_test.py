#!/usr/bin/env python3
"""Checks the "Go online" tunnel against the real Cloudflare, run by the Checks workflow on GitHub.

Usage: python docs/scripts/tunnel_test.py <base_url> <data_dir>

TableMan must have been started with TUNNEL=quick and DATA_DIR=<data_dir>. The test waits for
the quick link, then opens the guest menu through it, as a guest on mobile data would. Cloudflare's
quick links come without any guarantee, so the workflow reports a failure here without failing
the run. Uses only the Python standard library.
"""
import json
import pathlib
import sys
import time
import urllib.error
import urllib.request
import uuid

BASE = sys.argv[1].rstrip("/")
DATA = pathlib.Path(sys.argv[2])


def call(url, body=None, token=None):
    headers = {"User-Agent": "TableMan checks"}
    data = None
    if body is not None:
        data = json.dumps(body).encode()
        headers["Content-Type"] = "application/json"
    if token:
        headers["Authorization"] = f"Bearer {token}"
    request = urllib.request.Request(url, data=data, headers=headers, method="POST" if data else "GET")
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.loads(response.read() or b"null")


def main():
    suffix = uuid.uuid4().hex[:8]
    owner = call(f"{BASE}/api/register", {"email": f"tunnel-{suffix}@example.com", "password": "tunnel-pass-1", "name": "Tunnel Bistro"})
    slug = call(f"{BASE}/api/me", token=owner["token"])["slug"]

    online = None
    for _ in range(60):
        online = call(f"{BASE}/api/network", token=owner["token"]).get("online_address")
        if online:
            break
        time.sleep(3)
    if not online:
        raise AssertionError("no online address after 3 minutes")
    print(f"Online at {online}")
    if not online.startswith("https://") or not online.endswith(".trycloudflare.com"):
        raise AssertionError(f"unexpected online address {online}")
    program = DATA / "tools" / ("cloudflared.exe" if sys.platform == "win32" else "cloudflared")
    if not program.exists():
        raise AssertionError(f"cloudflared is not in the data folder ({program})")
    if (DATA / "tunnel.json").exists():
        raise AssertionError("TUNNEL=quick should not be saved")

    # A new quick link can take a little while to be found by name.
    last = None
    for _ in range(20):
        try:
            restaurant = call(f"{online}/api/public/{slug}")
            if restaurant["name"] != "Tunnel Bistro":
                raise AssertionError("wrong restaurant through the tunnel")
            print(f"OK: the guest menu opens through {online}/r/{slug}")
            return
        except (urllib.error.URLError, TimeoutError, ConnectionError) as error:
            last = error
            time.sleep(6)
    raise AssertionError(f"the online address does not answer: {last}")


if __name__ == "__main__":
    try:
        main()
    except AssertionError as error:
        print(f"FAILED: {error}")
        sys.exit(1)
