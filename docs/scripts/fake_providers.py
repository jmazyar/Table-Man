#!/usr/bin/env python3
"""Stand-ins for payment providers, so the Checks workflow can test payments without real
accounts, card readers or the internet. Start TableMan with STRIPE_API_BASE, SUMUP_API_BASE,
MOLLIE_API_BASE and PAYPAL_API_BASE set to http://127.0.0.1:<port>, and RAZORPAY_API_BASE,
MERCADOPAGO_API_BASE and PAYSTACK_API_BASE to http://127.0.0.1:<port>/razorpay, /mercadopago and
/paystack.

Usage: python docs/scripts/fake_providers.py [port]     (default 8090)

Stripe (key sk_test_tableman):
  Checkout: opening a session's payment page (/pay/<id>) marks it paid and sends the browser back
  to its success_url, as Stripe Checkout does.
  Terminal: one location; registration code simulated-wpe adds a simulated reader. The test helper
  present_payment_method pays; with card_present[number]=4000000000000002 the card is declined.
  Codes: a confirmed wechat_pay or paynow PaymentIntent shows a code holding its id; the test hook
  POST /_test/stripe/intents/<id>/succeed pays it. Payment pages may be limited to one method.
Mollie (key test_tableman_mollie_key_0000000000): opening a payment's page (/mollie/<id>) pays it
  and sends the browser back to its redirectUrl.
PayPal (client id tableman-client, secret tableman-secret): opening the approval page
  (/paypal/<id>) approves the order and sends the browser back; capturing it completes it.
Razorpay (key id rzp_test_tableman, secret razorpay-secret), Mercado Pago (access token
TEST-tableman-token) and Paystack (key sk_test_paystack_tableman): opening the payment page pays
and sends the browser back.
SumUp (key sup_sk_test_tableman, merchant MTEST1):
  Pairing code VSOLO123 adds a Virtual Solo. A checkout waits until the test hook
  POST /_test/sumup/<reader id>/<SUCCESSFUL|FAILED> decides it; until then the transaction is not
  found, as with SumUp before the reader has started it.
Uses only the Python standard library.
"""
import base64
import json
import sys
import threading
import urllib.parse
import uuid
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 8090
STRIPE_KEY = "sk_test_tableman"
SUMUP_KEY = "sup_sk_test_tableman"
MOLLIE_KEY = "test_tableman_mollie_key_0000000000"
PAYPAL_CLIENT, PAYPAL_SECRET, PAYPAL_TOKEN = "tableman-client", "tableman-secret", "paypal-token-standin"
MERCHANT = "MTEST1"
lock = threading.Lock()
sessions, readers, intents = {}, {}, {}
solos, transactions = {}, {}
mollie_payments, paypal_orders = {}, {}
RAZORPAY_ID, RAZORPAY_SECRET = "rzp_test_tableman", "razorpay-secret"
MERCADOPAGO_TOKEN, PAYSTACK_KEY = "TEST-tableman-token", "sk_test_paystack_tableman"
payment_links, preferences, mercadopago_payments, paystack_transactions = {}, {}, [], {}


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

    def do_DELETE(self):
        self.route("DELETE")

    def redirect(self, location):
        self.send_response(303)
        self.send_header("Location", location)
        self.send_header("Content-Length", "0")
        self.end_headers()

    def route(self, method):
        url = urllib.parse.urlsplit(self.path)
        path, query = url.path, dict(urllib.parse.parse_qsl(url.query))
        raw = self.body() if method in ("POST", "DELETE") else ""
        with lock:
            if path.startswith("/pay/"):
                return self.checkout_page(path[len("/pay/"):])
            if path.startswith("/_test/stripe/intents/") and path.endswith("/succeed"):
                intent = intents.get(path.split("/")[4])
                if not intent or intent["status"] != "requires_action":
                    return self.stripe_error(400, "This PaymentIntent is not waiting for a code.")
                intent.update(status="succeeded", next_action=None)
                return self.reply(200, intent)
            if path.startswith("/mollie/"):
                payment = mollie_payments.get(path[len("/mollie/"):])
                if not payment:
                    return self.reply(404, {"detail": "No such payment"})
                if payment["status"] == "open":
                    payment["status"] = "paid"
                return self.redirect(payment["redirectUrl"])
            if path.startswith("/paypal/"):
                order = paypal_orders.get(path[len("/paypal/"):])
                if not order:
                    return self.reply(404, {"message": "No such order"})
                if order["status"] == "PAYER_ACTION_REQUIRED":
                    order["status"] = "APPROVED"
                return self.redirect(order["return_url"])
            for prefix in ("razorpay", "mercadopago", "paystack"):
                if path.startswith(f"/{prefix}-page/"):
                    return self.regional_page(prefix, path.split("/")[2])
                if path.startswith(f"/{prefix}/"):
                    body = json.loads(raw) if raw else {}
                    return getattr(self, prefix)(method, path[len(prefix) + 1:], query, body)
            if path == "/v1/oauth2/token":
                return self.paypal_token()
            if path.startswith("/v2/checkout/"):
                if self.key() != PAYPAL_TOKEN:
                    return self.reply(401, {"error": "invalid_token", "error_description": "Token signature verification failed"})
                return self.paypal(method, path, json.loads(raw) if raw else {})
            if path.startswith("/v2/"):
                if self.key() != MOLLIE_KEY:
                    return self.reply(401, {"status": 401, "title": "Unauthorized Request", "detail": "Missing authentication, or failed to authenticate"})
                return self.mollie(method, path, json.loads(raw) if raw else {})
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
        if session["status"] == "open":
            session.update(status="complete", payment_status="paid")
        self.redirect(session["success_url"])

    def stripe(self, method, path, query, form):
        parts = path.strip("/").split("/")
        if path == "/v1/account":
            return self.reply(200, {"id": "acct_standin", "settings": {"dashboard": {"display_name": "Stand-in Stripe"}}})
        if path == "/v1/checkout/sessions":
            return self.create_session(form) if method == "POST" else self.reply(200, {"object": "list", "data": []})
        if parts[:3] == ["v1", "checkout", "sessions"] and len(parts) == 4:
            return self.found(sessions.get(parts[3]))
        if parts[:3] == ["v1", "checkout", "sessions"] and len(parts) == 5 and parts[4] == "expire":
            session = sessions.get(parts[3])
            if session and session["status"] == "open":
                session["status"] = "expired"
            return self.found(session)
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
            kind = form.get("payment_method_types[0]")
            if kind not in ("card_present", "wechat_pay", "paynow") or not form.get("amount", "").isdigit():
                return self.stripe_error(400, "Invalid payment details.")
            intent = {"id": new_id("pi_"), "object": "payment_intent", "amount": int(form["amount"]), "currency": form.get("currency"),
                      "status": "requires_payment_method", "metadata": {"tableman_payment": form.get("metadata[tableman_payment]")}}
            if kind != "card_present":
                if form.get("confirm") != "true" or form.get("payment_method_data[type]") != kind:
                    return self.stripe_error(400, "Confirm the payment with its payment method data.")
                if kind == "wechat_pay" and form.get("payment_method_options[wechat_pay][client]") != "web":
                    return self.stripe_error(400, "payment_method_options[wechat_pay][client] is required.")
                code = f"weixin://wxpay/bizpayurl?pr={intent['id']}" if kind == "wechat_pay" else f"00020101021226{intent['id']}"
                intent.update(status="requires_action", next_action={"type": f"{kind}_display_qr_code", f"{kind}_display_qr_code": {"data": code}})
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
        if form.get("payment_method_types[0]", "card") not in ("card", "alipay", "grabpay", "ideal", "bancontact", "eps", "twint", "klarna"):
            return self.stripe_error(400, "Invalid payment_method_types[0].")
        session_id = "cs_test_" + uuid.uuid4().hex
        session = {
            "id": session_id, "object": "checkout.session", "status": "open", "payment_status": "unpaid",
            "amount_total": int(form["line_items[0][price_data][unit_amount]"]), "currency": form["line_items[0][price_data][currency]"],
            "success_url": form["success_url"], "payment_method_types": [form.get("payment_method_types[0]", "card")],
            "metadata": {"tableman_order": form.get("metadata[tableman_order]"), "tableman_payment": form.get("metadata[tableman_payment]")},
            "url": f"http://127.0.0.1:{PORT}/pay/{session_id}",
        }
        sessions[session_id] = session
        self.reply(200, session)

    def found(self, item):
        return self.reply(200, item) if item else self.stripe_error(404, "No such object")

    # Mollie

    def mollie(self, method, path, body):
        parts = path.strip("/").split("/")
        if path == "/v2/profiles/me":
            return self.reply(200, {"resource": "profile", "id": "pfl_standin", "name": "Stand-in Mollie", "mode": "test"})
        if path == "/v2/payments" and method == "POST":
            amount = body.get("amount") or {}
            value = str(amount.get("value", ""))
            if not amount.get("currency") or "." not in value or len(value.split(".")[1]) != 2 or not body.get("redirectUrl") or not body.get("description"):
                return self.reply(422, {"status": 422, "title": "Unprocessable Entity", "detail": "The amount, description or redirectUrl is invalid"})
            if body.get("method") not in (None, "ideal", "bancontact", "twint", "creditcard"):
                return self.reply(422, {"status": 422, "title": "Unprocessable Entity", "detail": "The payment method is invalid"})
            payment_id = "tr_" + uuid.uuid4().hex[:10]
            payment = {"resource": "payment", "id": payment_id, "status": "open", "amount": amount, "method": body.get("method"),
                       "redirectUrl": body["redirectUrl"], "metadata": body.get("metadata"),
                       "_links": {"checkout": {"href": f"http://127.0.0.1:{PORT}/mollie/{payment_id}", "type": "text/html"}}}
            mollie_payments[payment_id] = payment
            return self.reply(201, payment)
        if len(parts) == 3 and parts[1] == "payments" and parts[2] in mollie_payments:
            payment = mollie_payments[parts[2]]
            if method == "DELETE":
                if payment["status"] != "open":
                    return self.reply(422, {"status": 422, "title": "Unprocessable Entity", "detail": "The payment cannot be canceled"})
                payment["status"] = "canceled"
            return self.reply(200, payment)
        self.reply(404, {"status": 404, "title": "Not Found", "detail": "No such resource"})

    # PayPal

    def paypal_token(self):
        expected = "Basic " + base64.b64encode(f"{PAYPAL_CLIENT}:{PAYPAL_SECRET}".encode()).decode()
        if self.headers.get("Authorization") != expected:
            return self.reply(401, {"error": "invalid_client", "error_description": "Client Authentication failed"})
        self.reply(200, {"access_token": PAYPAL_TOKEN, "token_type": "Bearer", "expires_in": 32400})

    def paypal(self, method, path, body):
        parts = path.strip("/").split("/")
        if path == "/v2/checkout/orders" and method == "POST":
            unit = (body.get("purchase_units") or [{}])[0]
            amount = unit.get("amount") or {}
            context = body.get("payment_source", {}).get("paypal", {}).get("experience_context", {})
            if body.get("intent") != "CAPTURE" or not amount.get("currency_code") or "." not in str(amount.get("value", "")) or not context.get("return_url"):
                return self.reply(422, {"name": "UNPROCESSABLE_ENTITY", "details": [{"description": "The order is invalid."}]})
            order_id = uuid.uuid4().hex[:17].upper()
            order = {"id": order_id, "status": "PAYER_ACTION_REQUIRED", "return_url": context["return_url"], "purchase_units": [{"amount": amount}],
                     "links": [{"rel": "self", "href": f"http://127.0.0.1:{PORT}/v2/checkout/orders/{order_id}"},
                               {"rel": "payer-action", "href": f"http://127.0.0.1:{PORT}/paypal/{order_id}"}]}
            paypal_orders[order_id] = order
            return self.reply(200, order)
        if len(parts) >= 4 and parts[3] in paypal_orders:
            order = paypal_orders[parts[3]]
            if len(parts) == 5 and parts[4] == "capture" and method == "POST":
                if order["status"] == "APPROVED":
                    order["status"] = "COMPLETED"
                    order["purchase_units"][0]["payments"] = {"captures": [{"id": "CAP" + order["id"], "status": "COMPLETED"}]}
                elif order["status"] != "COMPLETED":
                    return self.reply(422, {"name": "UNPROCESSABLE_ENTITY", "details": [{"description": "The payer has not yet approved the order."}]})
            return self.reply(200, order)
        self.reply(404, {"name": "RESOURCE_NOT_FOUND", "message": "The specified resource does not exist."})

    # Razorpay, Mercado Pago and Paystack

    def regional_page(self, provider, reference):
        if provider == "razorpay" and reference in payment_links:
            link = payment_links[reference]
            if link["status"] == "created":
                link["status"] = "paid"
            return self.redirect(link["callback_url"])
        if provider == "mercadopago" and reference in preferences:
            preference = preferences[reference]
            mercadopago_payments.append({"id": len(mercadopago_payments) + 1, "status": "approved", "external_reference": preference["external_reference"]})
            return self.redirect(preference["back_urls"]["success"])
        if provider == "paystack" and reference in paystack_transactions:
            transaction = paystack_transactions[reference]
            transaction["status"] = "success"
            return self.redirect(transaction["callback_url"])
        self.reply(404, {"message": "No such payment page"})

    def razorpay(self, method, path, query, body):
        expected = "Basic " + base64.b64encode(f"{RAZORPAY_ID}:{RAZORPAY_SECRET}".encode()).decode()
        if self.headers.get("Authorization") != expected:
            return self.reply(401, {"error": {"code": "BAD_REQUEST_ERROR", "description": "Authentication failed"}})
        parts = path.strip("/").split("/")
        if path == "/v1/payments":
            return self.reply(200, {"entity": "collection", "count": 0, "items": []})
        if path == "/v1/payment_links" and method == "POST":
            if not isinstance(body.get("amount"), int) or not body.get("currency") or not body.get("callback_url") or not body.get("reference_id"):
                return self.reply(400, {"error": {"code": "BAD_REQUEST_ERROR", "description": "The payment link details are invalid"}})
            link_id = "plink_" + uuid.uuid4().hex[:14]
            link = {"id": link_id, "status": "created", "amount": body["amount"], "currency": body["currency"], "reference_id": body["reference_id"],
                    "callback_url": body["callback_url"], "short_url": f"http://127.0.0.1:{PORT}/razorpay-page/{link_id}"}
            payment_links[link_id] = link
            return self.reply(200, link)
        if len(parts) >= 3 and parts[1] == "payment_links" and parts[2] in payment_links:
            link = payment_links[parts[2]]
            if len(parts) == 4 and parts[3] == "cancel" and method == "POST" and link["status"] == "created":
                link["status"] = "cancelled"
            return self.reply(200, link)
        self.reply(404, {"error": {"code": "BAD_REQUEST_ERROR", "description": "The requested URL was not found on the server."}})

    def mercadopago(self, method, path, query, body):
        if self.key() != MERCADOPAGO_TOKEN:
            return self.reply(401, {"message": "invalid access token", "error": "unauthorized", "status": 401})
        if path == "/users/me":
            return self.reply(200, {"id": 1234, "nickname": "STANDIN_MP"})
        if path == "/checkout/preferences" and method == "POST":
            item = (body.get("items") or [{}])[0]
            if not isinstance(item.get("unit_price"), (int, float)) or not item.get("currency_id") or not body.get("external_reference") \
                    or not body.get("back_urls", {}).get("success") or not body.get("expiration_date_to"):
                return self.reply(400, {"message": "invalid preference", "error": "bad_request", "status": 400})
            preference_id = "pref-" + uuid.uuid4().hex[:12]
            preference = {**body, "id": preference_id, "init_point": f"http://127.0.0.1:{PORT}/mercadopago-page/{preference_id}"}
            preferences[preference_id] = preference
            return self.reply(201, preference)
        if path == "/v1/payments/search":
            found = [p for p in mercadopago_payments if p["external_reference"] == query.get("external_reference")]
            return self.reply(200, {"results": found, "paging": {"total": len(found)}})
        self.reply(404, {"message": "resource not found", "error": "not_found", "status": 404})

    def paystack(self, method, path, query, body):
        if self.key() != PAYSTACK_KEY:
            return self.reply(401, {"status": False, "message": "Invalid key"})
        if path == "/transaction" and method == "GET":
            return self.reply(200, {"status": True, "message": "Transactions retrieved", "data": []})
        if path == "/transaction/initialize" and method == "POST":
            if not isinstance(body.get("amount"), int) or "@" not in str(body.get("email", "")) or not body.get("reference") or not body.get("callback_url"):
                return self.reply(400, {"status": False, "message": "Invalid transaction details"})
            reference = body["reference"]
            paystack_transactions[reference] = {"reference": reference, "status": "abandoned", "amount": body["amount"], "callback_url": body["callback_url"]}
            return self.reply(200, {"status": True, "message": "Authorization URL created", "data": {
                "authorization_url": f"http://127.0.0.1:{PORT}/paystack-page/{reference}", "access_code": uuid.uuid4().hex[:12], "reference": reference}})
        if path.startswith("/transaction/verify/"):
            transaction = paystack_transactions.get(path.split("/")[-1])
            if not transaction:
                return self.reply(400, {"status": False, "message": "Transaction reference not found"})
            return self.reply(200, {"status": True, "message": "Verification successful", "data": transaction})
        self.reply(404, {"status": False, "message": "Not found"})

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
