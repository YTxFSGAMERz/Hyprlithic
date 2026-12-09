#!/usr/bin/env python3
"""OAuth2 PKCE, Device Code, and token refresh helper for Hyprlithic AI providers."""

from __future__ import annotations

import argparse
import base64
import hashlib
import http.server
import json
import secrets
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request


def http_post_json(url: str, payload: dict, headers: dict | None = None, form: bool = False) -> dict:
    req_headers = {"Accept": "application/json", "User-Agent": "Hyprlithic/1.0"}
    if headers:
        req_headers.update(headers)
    if form:
        body = urllib.parse.urlencode(payload).encode("utf-8")
        req_headers["Content-Type"] = "application/x-www-form-urlencoded"
    else:
        body = json.dumps(payload).encode("utf-8")
        req_headers["Content-Type"] = "application/json"

    req = urllib.request.Request(url, data=body, headers=req_headers, method="POST")
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            return json.loads(resp.read().decode("utf-8"))
    except urllib.error.HTTPError as exc:
        err_body = exc.read().decode("utf-8", errors="replace")
        raise RuntimeError(f"HTTP {exc.code}: {err_body}") from exc


def http_get_json(url: str, headers: dict | None = None) -> dict:
    req_headers = {"Accept": "application/json", "User-Agent": "Hyprlithic/1.0"}
    if headers:
        req_headers.update(headers)
    req = urllib.request.Request(url, headers=req_headers, method="GET")
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            return json.loads(resp.read().decode("utf-8"))
    except urllib.error.HTTPError as exc:
        err_body = exc.read().decode("utf-8", errors="replace")
        raise RuntimeError(f"HTTP {exc.code}: {err_body}") from exc


def open_browser(url: str) -> None:
    try:
        subprocess.Popen(["xdg-open", url], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    except Exception:
        pass


def run_pkce(cfg: dict) -> int:
    verifier = base64.urlsafe_b64encode(secrets.token_bytes(32)).decode("ascii").rstrip("=")
    challenge = base64.urlsafe_b64encode(hashlib.sha256(verifier.encode("ascii")).digest()).decode("ascii").rstrip("=")
    state = secrets.token_urlsafe(16)

    result: dict[str, str] = {}
    done_event = threading.Event()

    class CallbackHandler(http.server.BaseHTTPRequestHandler):
        def do_GET(self) -> None:
            parsed = urllib.parse.urlparse(self.path)
            if parsed.path != "/callback":
                self.send_response(404)
                self.end_headers()
                return
            qs = urllib.parse.parse_qs(parsed.query)
            if "error" in qs:
                result["error"] = qs["error"][0]
            elif "code" in qs:
                result["code"] = qs["code"][0]
                result["state"] = qs.get("state", [""])[0]

            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.end_headers()
            self.wfile.write(
                b"<html><body style='font-family:sans-serif;background:#141418;color:#fff;display:flex;"
                b"align-items:center;justify-content:center;height:100vh;margin:0'>"
                b"<div><h2>Hyprlithic AI</h2><p>Authentication complete. You can close this tab.</p></div>"
                b"</body></html>"
            )
            done_event.set()

        def log_message(self, format: str, *args: object) -> None:
            return

    try:
        server = http.server.HTTPServer(("127.0.0.1", 3000), CallbackHandler)
    except OSError:
        server = http.server.HTTPServer(("127.0.0.1", 0), CallbackHandler)
    port = server.server_address[1]
    callback_url = f"http://localhost:{port}/callback"
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()

    is_openrouter = cfg.get("provider") == "OpenRouter" or not cfg.get("client_id")
    if is_openrouter:
        params: dict[str, str] = {
            "callback_url": callback_url,
            "code_challenge": challenge,
            "code_challenge_method": "S256",
        }
    else:
        params = {
            "client_id": cfg["client_id"],
            "redirect_uri": callback_url,
            "code_challenge": challenge,
            "code_challenge_method": "S256",
            "response_type": "code",
            "state": state,
        }
        if cfg.get("scopes"):
            params["scope"] = cfg["scopes"]

    auth_url = f"{cfg['auth_url']}?{urllib.parse.urlencode(params)}"
    print(f"AUTH_URL:{auth_url}", flush=True)
    open_browser(auth_url)

    if not done_event.wait(timeout=180):
        server.shutdown()
        print("RESULT:" + json.dumps({"error": "Timed out waiting for OAuth2 callback"}), flush=True)
        return 1

    server.shutdown()
    if "error" in result or "code" not in result:
        print("RESULT:" + json.dumps({"error": result.get("error", "Missing authorization code")}), flush=True)
        return 1

    if is_openrouter:
        exchange_payload: dict[str, str] = {
            "code": result["code"],
            "code_verifier": verifier,
            "code_challenge_method": "S256",
        }
    else:
        exchange_payload = {
            "code": result["code"],
            "code_verifier": verifier,
            "code_challenge_method": "S256",
            "redirect_uri": callback_url,
            "grant_type": "authorization_code",
            "client_id": cfg["client_id"],
        }

    use_form = bool(cfg.get("token_form", False))
    token_resp = http_post_json(cfg["token_url"], exchange_payload, form=use_form)
    access_token = token_resp.get("key") or token_resp.get("access_token") or ""
    if not access_token:
        print("RESULT:" + json.dumps({"error": f"Token response missing key/access_token: {token_resp}"}), flush=True)
        return 1

    expires_in = token_resp.get("expires_in")
    out = {
        "access_token": access_token,
        "refresh_token": token_resp.get("refresh_token", ""),
        "expires_at": int(time.time()) + int(expires_in) if expires_in else 0,
    }
    print("RESULT:" + json.dumps(out), flush=True)
    return 0


def exchange_copilot_token(github_token: str, exchange_url: str) -> dict:
    resp = http_get_json(
        exchange_url,
        headers={
            "Authorization": f"token {github_token}",
            "Editor-Version": "vscode/1.95.0",
            "Editor-Plugin-Version": "copilot-chat/0.22.0",
        },
    )
    return {
        "access_token": resp.get("token", ""),
        "refresh_token": github_token,
        "expires_at": int(resp.get("expires_at", time.time() + 1500)),
    }


def run_device(cfg: dict) -> int:
    device_resp = http_post_json(
        cfg["device_code_url"],
        {"client_id": cfg["client_id"], "scope": cfg.get("scopes", "read:user")},
        form=True,
    )
    user_code = device_resp.get("user_code", "")
    verify_uri = device_resp.get("verification_uri", "")
    device_code = device_resp.get("device_code", "")
    interval = max(5, int(device_resp.get("interval", 5)))
    expires_in = int(device_resp.get("expires_in", 300))

    if not device_code or not user_code:
        print("RESULT:" + json.dumps({"error": f"Invalid device code response: {device_resp}"}), flush=True)
        return 1

    print(f"DEVICE_CODE:{user_code}|{verify_uri}", flush=True)
    open_browser(verify_uri)

    deadline = time.time() + expires_in
    while time.time() < deadline:
        time.sleep(interval)
        token_resp = http_post_json(
            cfg["token_url"],
            {
                "client_id": cfg["client_id"],
                "device_code": device_code,
                "grant_type": "urn:ietf:params:oauth:grant-type:device_code",
            },
            form=True,
        )
        err = token_resp.get("error")
        if err == "authorization_pending":
            continue
        if err == "slow_down":
            interval += 5
            continue
        if err:
            print("RESULT:" + json.dumps({"error": err}), flush=True)
            return 1

        gh_token = token_resp.get("access_token", "")
        if not gh_token:
            continue

        if cfg.get("exchange_url"):
            out = exchange_copilot_token(gh_token, cfg["exchange_url"])
        else:
            exp = token_resp.get("expires_in")
            out = {
                "access_token": gh_token,
                "refresh_token": token_resp.get("refresh_token", ""),
                "expires_at": int(time.time()) + int(exp) if exp else 0,
            }
        print("RESULT:" + json.dumps(out), flush=True)
        return 0

    print("RESULT:" + json.dumps({"error": "Device authorization timed out"}), flush=True)
    return 1


def run_refresh(cfg: dict, refresh_token: str) -> int:
    if cfg.get("exchange_url") and refresh_token:
        out = exchange_copilot_token(refresh_token, cfg["exchange_url"])
        print("RESULT:" + json.dumps(out), flush=True)
        return 0

    payload = {
        "grant_type": "refresh_token",
        "refresh_token": refresh_token,
    }
    if cfg.get("client_id"):
        payload["client_id"] = cfg["client_id"]
    token_resp = http_post_json(cfg["token_url"], payload, form=bool(cfg.get("token_form", True)))
    access_token = token_resp.get("access_token") or token_resp.get("key") or ""
    if not access_token:
        print("RESULT:" + json.dumps({"error": f"Refresh failed: {token_resp}"}), flush=True)
        return 1
    exp = token_resp.get("expires_in")
    out = {
        "access_token": access_token,
        "refresh_token": token_resp.get("refresh_token", refresh_token),
        "expires_at": int(time.time()) + int(exp) if exp else 0,
    }
    print("RESULT:" + json.dumps(out), flush=True)
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="OAuth2 helper for Hyprlithic AI")
    parser.add_argument("--flow", choices=["pkce", "device", "refresh"], required=True)
    parser.add_argument("--config", required=True, help="JSON OAuth2 config")
    parser.add_argument("--refresh-token", default="")
    args = parser.parse_args()

    cfg = json.loads(args.config)
    try:
        if args.flow == "pkce":
            return run_pkce(cfg)
        if args.flow == "device":
            return run_device(cfg)
        return run_refresh(cfg, args.refresh_token)
    except Exception as exc:
        print("RESULT:" + json.dumps({"error": str(exc)}), flush=True)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
