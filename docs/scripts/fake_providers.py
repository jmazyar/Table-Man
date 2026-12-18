#!/usr/bin/env python3
"""Stand-ins for payment providers, so the Checks workflow can test online payments without
real accounts or the internet. Start TableMan with STRIPE_API_BASE=http://127.0.0.1:<port>.

Usage: python docs/scripts/fake_providers.py [port]     (default 8090)

Stripe: the key sk_test_tableman works and any other is refused. Opening a session's payment
page marks it paid and sends the browser back to its success_url, as Stripe Checkout does.
Uses only the Python standard library.
"""
import json
import sys
import threading
import urllib.parse
import uuid
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 8090
KEY = "sk_test_tableman"
sessions = {}
lock = threading.Lock()


class Stripe(BaseHTTPRequestHandler):
    def reply(self, status, body, headers=None):
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        for name, value in (headers or {}).items():
            self.send_header(name, value)
        self.end_headers()
        self.wfile.write(data)

    def error(self, status, message):
        self.reply(status, {"error": {"type": "invalid_request_error", "message": message}})

    def signed_in(self):
        if self.headers.get("Authorization") != f"Bearer {KEY}":
            self.error(401, "Invalid API Key provided.")
            return False
        return True

    def do_GET(self):
        path = urllib.parse.urlsplit(self.path).path
        if path.startswith("/pay/"):
            with lock:
                session = sessions.get(path[len("/pay/"):])
                if session:
                    session.update(status="complete", payment_status="paid")
            if not session:
                return self.error(404, "No such checkout session")
            self.send_response(303)
            self.send_header("Location", session["success_url"])
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        if not self.signed_in():
            return
        if path == "/v1/account":
            return self.reply(200, {"id": "acct_standin", "settings": {"dashboard": {"display_name": "Stand-in Stripe"}}})
        if path == "/v1/checkout/sessions":
            return self.reply(200, {"object": "list", "data": [], "has_more": False})
        if path.startswith("/v1/checkout/sessions/"):
            with lock:
                session = sessions.get(path.rsplit("/", 1)[1])
            return self.reply(200, session) if session else self.error(404, "No such checkout session")
        self.error(404, "Unrecognized request URL")

    def do_POST(self):
        if not self.signed_in():
            return
        if urllib.parse.urlsplit(self.path).path != "/v1/checkout/sessions":
            return self.error(404, "Unrecognized request URL")
        length = int(self.headers.get("Content-Length") or 0)
        form = dict(urllib.parse.parse_qsl(self.rfile.read(length).decode()))
        for field in ("mode", "line_items[0][price_data][currency]", "line_items[0][price_data][unit_amount]", "success_url", "cancel_url", "expires_at"):
            if not form.get(field):
                return self.error(400, f"Missing required param: {field}.")
        if form["mode"] != "payment" or not form["line_items[0][price_data][unit_amount]"].isdigit():
            return self.error(400, "Invalid payment details.")
        session_id = "cs_test_" + uuid.uuid4().hex
        session = {
            "id": session_id, "object": "checkout.session", "status": "open", "payment_status": "unpaid",
            "amount_total": int(form["line_items[0][price_data][unit_amount]"]), "currency": form["line_items[0][price_data][currency]"],
            "success_url": form["success_url"], "metadata": {"tableman_order": form.get("metadata[tableman_order]")},
            "url": f"http://127.0.0.1:{PORT}/pay/{session_id}",
        }
        with lock:
            sessions[session_id] = session
        self.reply(200, session)

    def log_message(self, *args):
        pass


if __name__ == "__main__":
    print(f"Stand-in payment providers on http://127.0.0.1:{PORT}", flush=True)
    ThreadingHTTPServer(("127.0.0.1", PORT), Stripe).serve_forever()
