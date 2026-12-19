#!/usr/bin/env python3
"""Stand-ins for payment providers, so the Checks workflow can test payments without real
accounts, card readers or the internet. Start TableMan with STRIPE_API_BASE and SUMUP_API_BASE
set to http://127.0.0.1:<port>.

Usage: python docs/scripts/fake_providers.py [port]     (default 8090)

Stripe (key sk_test_tableman):
  Checkout: opening a session's payment page (/pay/<id>) marks it paid and sends the browser back
  to its success_url, as Stripe Checkout does.
  Terminal: one location; registration code simulated-wpe adds a simulated reader. The test helper
  present_payment_method pays; with card_present[number]=4000000000000002 the card is declined.
SumUp (key sup_sk_test_tableman, merchant MTEST1):
  Pairing code VSOLO123 adds a Virtual Solo. A checkout waits until the test hook
  POST /_test/sumup/<reader id>/<SUCCESSFUL|FAILED> decides it; until then the transaction is not
  found, as with SumUp before the reader has started it.
Uses only the Python standard library.
"""
import json
import sys
import threading
import urllib.parse
import uuid
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 8090
STRIPE_KEY = "sk_test_tableman"
SUMUP_KEY = "sup_sk_test_tableman"
MERCHANT = "MTEST1"
lock = threading.Lock()
sessions, readers, intents = {}, {}, {}
solos, transactions = {}, {}


def new_id(prefix):
    return prefix + uuid.uuid4().hex[:24]


class Providers(BaseHTTPRequestHandler):
    def reply(self, status, body, headers=None):
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        for name, value in (headers or {}).items():
            self.send_header(name, value)
        self.end_headers()
        self.wfile.write(data)

    def stripe_error(self, status, message):
        self.reply(status, {"error": {"type": "invalid_request_error", "message": message}})

    def body(self):
        length = int(self.headers.get("Content-Length") or 0)
        return self.rfile.read(length).decode() if length else ""

    def key(self):
        return (self.headers.get("Authorization") or "").removeprefix("Bearer ")

    def do_GET(self):
        self.route("GET")

    def do_POST(self):
        self.route("POST")

    def route(self, method):
        url = urllib.parse.urlsplit(self.path)
        path, query = url.path, dict(urllib.parse.parse_qsl(url.query))
        raw = self.body() if method == "POST" else ""
        with lock:
            if path.startswith("/pay/"):
                return self.checkout_page(path[len("/pay/"):])
            if path.startswith("/_test/sumup/"):
                reader, status = path[len("/_test/sumup/"):].split("/")
                for transaction in transactions.values():
                    if transaction["reader"] == reader and transaction["status"] == "PENDING":
                        transaction.update(status=status, started=True)
                        return self.reply(200, transaction)
                return self.reply(404, {"message": "No pending checkout on this reader"})
            if path.startswith("/v1/"):
                if self.key() != STRIPE_KEY:
                    return self.stripe_error(401, "Invalid API Key provided.")
                return self.stripe(method, path, query, dict(urllib.parse.parse_qsl(raw)))
            if path.startswith("/v0.1/") or path.startswith("/v2.1/"):
                if self.key() != SUMUP_KEY:
                    return self.reply(401, {"error_code": "NOT_AUTHORIZED", "message": "Invalid API key"})
                return self.sumup(method, path, query, json.loads(raw) if raw else {})
        self.reply(404, {"message": "Not found"})

    # Stripe

    def checkout_page(self, session_id):
        session = sessions.get(session_id)
        if not session:
            return self.stripe_error(404, "No such checkout session")
        session.update(status="complete", payment_status="paid")
        self.send_response(303)
        self.send_header("Location", session["success_url"])
        self.send_header("Content-Length", "0")
        self.end_headers()

    def stripe(self, method, path, query, form):
        parts = path.strip("/").split("/")
        if path == "/v1/account":
            return self.reply(200, {"id": "acct_standin", "settings": {"dashboard": {"display_name": "Stand-in Stripe"}}})
        if path == "/v1/checkout/sessions":
            return self.create_session(form) if method == "POST" else self.reply(200, {"object": "list", "data": []})
        if parts[:3] == ["v1", "checkout", "sessions"] and len(parts) == 4:
            return self.found(sessions.get(parts[3]))
        if path == "/v1/terminal/locations":
            return self.reply(200, {"object": "list", "data": [{"id": "tml_standin", "display_name": "Restaurant"}]})
        if path == "/v1/terminal/readers":
            if method == "GET":
                return self.reply(200, {"object": "list", "data": list(readers.values())})
            if form.get("registration_code") != "simulated-wpe" or form.get("location") != "tml_standin":
                return self.stripe_error(400, "The registration code is invalid or has expired.")
            reader = {"id": new_id("tmr_"), "object": "terminal.reader", "label": form.get("label", ""), "status": "online",
                      "device_type": "simulated_wisepos_e", "action": None}
            readers[reader["id"]] = reader
            return self.reply(200, reader)
        if parts[:3] == ["v1", "terminal", "readers"] and len(parts) >= 4:
            reader = readers.get(parts[3])
            if not reader:
                return self.stripe_error(404, "No such reader")
            if len(parts) == 4:
                return self.reply(200, reader)
            if parts[4] == "process_payment_intent":
                intent = intents.get(form.get("payment_intent"))
                if not intent or intent["status"] != "requires_payment_method":
                    return self.stripe_error(400, "This PaymentIntent cannot be processed.")
                if reader["action"] and reader["action"]["status"] == "in_progress":
                    return self.stripe_error(409, "Reader is currently busy processing another request.")
                reader["action"] = {"type": "process_payment_intent", "status": "in_progress", "failure_code": None, "failure_message": None,
                                    "process_payment_intent": {"payment_intent": intent["id"]}}
                return self.reply(200, reader)
            if parts[4] == "cancel_action":
                if reader["action"] and reader["action"]["status"] == "in_progress":
                    reader["action"] = None
                return self.reply(200, reader)
        if path.startswith("/v1/test_helpers/terminal/readers/") and path.endswith("/present_payment_method"):
            reader = readers.get(parts[4])
            action = reader and reader["action"]
            if not action or action["status"] != "in_progress":
                return self.stripe_error(400, "The reader has no payment to present a card to.")
            intent = intents[action["process_payment_intent"]["payment_intent"]]
            if form.get("card_present[number]") == "4000000000000002":
                action.update(status="failed", failure_code="card_declined", failure_message="Your card was declined.")
            else:
                action["status"] = "succeeded"
                intent["status"] = "succeeded"
            return self.reply(200, reader)
        if path == "/v1/payment_intents":
            if form.get("payment_method_types[0]") != "card_present" or not form.get("amount", "").isdigit():
                return self.stripe_error(400, "Invalid payment details.")
            intent = {"id": new_id("pi_"), "object": "payment_intent", "amount": int(form["amount"]), "currency": form.get("currency"),
                      "status": "requires_payment_method", "metadata": {"tableman_payment": form.get("metadata[tableman_payment]")}}
            intents[intent["id"]] = intent
            return self.reply(200, intent)
        if parts[:2] == ["v1", "payment_intents"] and len(parts) >= 3:
            intent = intents.get(parts[2])
            if intent and len(parts) == 4 and parts[3] == "cancel" and intent["status"] != "succeeded":
                intent["status"] = "canceled"
            return self.found(intent)
        self.stripe_error(404, "Unrecognized request URL")

    def create_session(self, form):
        for field in ("mode", "line_items[0][price_data][currency]", "line_items[0][price_data][unit_amount]", "success_url", "cancel_url", "expires_at"):
            if not form.get(field):
                return self.stripe_error(400, f"Missing required param: {field}.")
        if form["mode"] != "payment" or not form["line_items[0][price_data][unit_amount]"].isdigit():
            return self.stripe_error(400, "Invalid payment details.")
        session_id = "cs_test_" + uuid.uuid4().hex
        session = {
            "id": session_id, "object": "checkout.session", "status": "open", "payment_status": "unpaid",
            "amount_total": int(form["line_items[0][price_data][unit_amount]"]), "currency": form["line_items[0][price_data][currency]"],
            "success_url": form["success_url"], "metadata": {"tableman_order": form.get("metadata[tableman_order]")},
            "url": f"http://127.0.0.1:{PORT}/pay/{session_id}",
        }
        sessions[session_id] = session
        self.reply(200, session)

    def found(self, item):
        return self.reply(200, item) if item else self.stripe_error(404, "No such object")

    # SumUp

    def sumup(self, method, path, query, body):
        parts = path.strip("/").split("/")
        if len(parts) < 3 or parts[1] != "merchants" or parts[2] != MERCHANT:
            return self.reply(404, {"error_code": "NOT_FOUND", "message": "Resource not found"})
        if parts[0] == "v2.1" and parts[3:] == ["transactions"]:
            found = [t for t in transactions.values() if t["client_transaction_id"] == query.get("client_transaction_id") and t["started"]]
            if not found:
                return self.reply(404, {"error_code": "NOT_FOUND", "message": "Resource not found"})
            return self.reply(200, found[0])
        if parts[3:] == ["readers"]:
            if method == "GET":
                return self.reply(200, {"items": list(solos.values())})
            if body.get("pairing_code") != "VSOLO123" or not body.get("name"):
                return self.reply(404, {"errors": {"detail": "No pending reader for this pairing code."}})
            reader = {"id": new_id("rdr_"), "name": body["name"], "status": "paired", "device": {"identifier": "VIRTUAL", "model": "virtual-solo"}}
            solos[reader["id"]] = reader
            return self.reply(201, reader)
        if len(parts) == 6 and parts[3] == "readers" and parts[4] in solos:
            reader_id = parts[4]
            if parts[5] == "checkout":
                amount = body.get("total_amount") or {}
                if not isinstance(amount.get("value"), int) or not amount.get("currency"):
                    return self.reply(422, {"errors": {"total_amount": ["is invalid"]}})
                if any(t["reader"] == reader_id and t["status"] == "PENDING" for t in transactions.values()):
                    return self.reply(422, {"errors": {"type": "READER_BUSY", "detail": "There is a pending checkout for the device."}})
                transaction = {"id": str(uuid.uuid4()), "client_transaction_id": str(uuid.uuid4()), "status": "PENDING", "started": False,
                               "amount": amount["value"] / 100, "currency": amount["currency"], "reader": reader_id,
                               "product_summary": body.get("description")}
                transactions[transaction["client_transaction_id"]] = transaction
                return self.reply(201, {"data": {"checkout_id": str(uuid.uuid4()), "client_transaction_id": transaction["client_transaction_id"]}})
            if parts[5] == "terminate":
                for transaction in transactions.values():
                    if transaction["reader"] == reader_id and transaction["status"] == "PENDING":
                        transaction.update(status="CANCELLED", started=True)
                return self.reply(202, {})
        self.reply(404, {"error_code": "NOT_FOUND", "message": "Resource not found"})

    def log_message(self, *args):
        pass


if __name__ == "__main__":
    print(f"Stand-in payment providers on http://127.0.0.1:{PORT}", flush=True)
    ThreadingHTTPServer(("127.0.0.1", PORT), Providers).serve_forever()
