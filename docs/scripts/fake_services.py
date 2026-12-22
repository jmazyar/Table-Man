#!/usr/bin/env python3
"""Stand-ins for the booking sites and delivery apps TableMan connects as add-ons (server/src/services.rs), so the
Checks workflow can test them without real accounts. They follow each site's published API where
TableMan uses it. Start TableMan with:

  THEFORK_AUTH_URL=http://127.0.0.1:<port>/thefork/oauth/token
  THEFORK_API_BASE=http://127.0.0.1:<port>/thefork/manager
  OPENTABLE_OAUTH_BASE=http://127.0.0.1:<port>/opentable/oauth
  OPENTABLE_API_BASE=http://127.0.0.1:<port>/opentable/platform
  COLLINS_API_BASE=http://127.0.0.1:<port>/collins/v4
  MERGEPORT_API_BASE=http://127.0.0.1:<port>/mergeport/v4
  IFOOD_API_BASE=http://127.0.0.1:<port>/ifood

Usage: python docs/scripts/fake_services.py [port]     (default 8092)

Keys: TheFork client fork-client / fork-secret, restaurant rest-uuid-1. OpenTable client
ot-client / ot-secret, RID 4242. Collins user col-user, key col-key, venue venue-1. Mergeport API key mp-key. iFood client
food-client / food-secret, merchant merchant-1.
Test hooks: POST /_test/<site>/bookings adds a booking (the site's own fields) and returns its id;
POST /_test/<site>/bookings/<id> changes it; GET /_test/<site>/bookings/<id> shows it. For the
delivery apps the same with /orders: POST /_test/mergeport/orders adds an order, POST
/_test/ifood/orders an order with its PLC event; POST /_test/ifood/orders/<id>/cancel adds a CAN
event; GET /_test/<app>/orders/<id> shows its state (Mergeport) or the actions taken (iFood).
Uses only the Python standard library.
"""
import base64
import json
import sys
import threading
import urllib.parse
import uuid
from datetime import datetime, timezone
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 8092
lock = threading.Lock()
# site -> id -> booking (the site's own fields); TheFork keeps customers apart, OpenTable guests.
bookings = {"thefork": {}, "opentable": {}, "collins": {}}
customers, guests = {}, {}
mergeport_orders, ifood_orders, ifood_events, ifood_acked = {}, {}, [], set()


def now():
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.000Z")


class Services(BaseHTTPRequestHandler):
    def reply(self, status, body):
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def body(self):
        length = int(self.headers.get("Content-Length") or 0)
        raw = self.rfile.read(length).decode() if length else ""
        self.raw_form = raw
        return json.loads(raw) if raw.strip().startswith(("{", "[")) else {}

    def bearer(self):
        return (self.headers.get("Authorization") or "").removeprefix("Bearer ")

    def do_GET(self):
        self.route("GET")

    def do_POST(self):
        self.route("POST")

    def do_PATCH(self):
        self.route("PATCH")

    def route(self, method):
        url = urllib.parse.urlsplit(self.path)
        path, query = url.path, dict(urllib.parse.parse_qsl(url.query))
        self.raw_form = ""
        body = self.body() if method in ("POST", "PATCH") else {}
        with lock:
            if path.startswith("/_test/mergeport/") or path.startswith("/_test/ifood/"):
                return self.order_hook(method, path.split("/")[2:], body)
            if path.startswith("/_test/"):
                return self.test_hook(method, path.split("/")[2:], body)
            if path.startswith("/mergeport/v4/"):
                return self.mergeport(method, path[len("/mergeport/v4"):], body)
            if path.startswith("/ifood/"):
                return self.ifood(method, path[len("/ifood"):], body)
            if path.startswith("/thefork/"):
                return self.thefork(method, path[len("/thefork"):], query, body)
            if path.startswith("/opentable/"):
                return self.opentable(method, path[len("/opentable"):], query)
            if path.startswith("/collins/v4/"):
                return self.collins(method, path[len("/collins/v4"):], query, body)
        self.reply(404, {"message": "Not found"})

    def test_hook(self, method, parts, body):
        site = parts[0]
        if site not in bookings:
            return self.reply(404, {"message": "No such site"})
        store = bookings[site]
        if len(parts) == 2 and method == "POST":
            booking_id = str(uuid.uuid4()) if site != "opentable" else str(len(store) + 1000)
            if site == "thefork":
                customer = body.pop("customer", {})
                customer_id = str(uuid.uuid4())
                customers[customer_id] = {"customerUuid": customer_id, **customer}
                store[booking_id] = {"reservationUuid": booking_id, "restaurantUuid": "rest-uuid-1", "status": "RECORDED",
                                     "customerUuid": customer_id, "updatedAt": now(), **body}
            elif site == "opentable":
                guest = body.pop("guest", {})
                guest_id = str(len(guests) + 1)
                guests[guest_id] = {"id": guest_id, **guest}
                store[booking_id] = {"id": int(booking_id), "rid": 4242, "state": "Confirmed", "updated_at_utc": now(),
                                     "guest": f"http://127.0.0.1:{PORT}/opentable/platform/sync/v2/guests/{guest_id}", **body}
            else:
                store[booking_id] = {"_id": booking_id, "venue_id": "venue-1", "status": "complete", "last_updated": now(), **body}
            return self.reply(200, {"id": booking_id})
        if len(parts) == 3 and parts[2] in store:
            if method == "POST":
                store[parts[2]].update(body)
            return self.reply(200, store[parts[2]])
        return self.reply(404, {"message": "No such booking"})

    # TheFork: OAuth client credentials, then reservation ids, each reservation and its customer.
    def thefork(self, method, path, query, body):
        if path == "/oauth/token" and method == "POST":
            if body.get("client_id") == "fork-client" and body.get("client_secret") == "fork-secret" and body.get("grant_type") == "client_credentials":
                return self.reply(200, {"access_token": "fork-token", "token_type": "Bearer", "expires_in": 8600})
            return self.reply(401, {"error": "access_denied", "error_description": "Unauthorized"})
        if not path.startswith("/manager/"):
            return self.reply(404, {"message": "Not found"})
        if self.bearer() != "fork-token":
            return self.reply(401, {"message": "Unauthorized"})
        path = path[len("/manager"):]
        parts = path.strip("/").split("/")
        store = bookings["thefork"]
        if path == "/v1/reservations" and method == "GET":
            if query.get("restaurantUuid") != "rest-uuid-1":
                return self.reply(404, {"message": "Restaurant not found"})
            ids = list(store)
            return self.reply(200, {"data": ids, "totalCount": len(ids), "page": 1, "limit": int(query.get("limit", 100))})
        if len(parts) == 3 and parts[1] == "reservations" and method == "GET":
            found = store.get(parts[2])
            return self.reply(200, found) if found else self.reply(404, {"message": "Reservation not found"})
        if len(parts) == 4 and parts[1] == "reservations" and parts[3] == "cancel" and method == "PATCH":
            found = store.get(parts[2])
            if not found:
                return self.reply(404, {"message": "Reservation not found"})
            found.update(status="CANCELED", updatedAt=now())
            return self.reply(200, found)
        if len(parts) == 3 and parts[1] == "customers" and method == "GET":
            found = customers.get(parts[2])
            return self.reply(200, found) if found else self.reply(404, {"message": "Customer not found"})
        return self.reply(404, {"message": "Not found"})

    # OpenTable: a token for Basic credentials, then the Sync API's reservations and guests.
    def opentable(self, method, path, query):
        if path == "/oauth/api/v2/oauth/token" and method == "POST":
            expected = "Basic " + base64.b64encode(b"ot-client:ot-secret").decode()
            if query.get("grant_type") == "client_credentials" and self.headers.get("Authorization") == expected:
                return self.reply(200, {"access_token": "v2-ot-token", "scope": "DEFAULT", "token_type": "Bearer", "expires_in": 172799})
            return self.reply(401, {"error": "invalid_client"})
        if self.bearer() != "v2-ot-token":
            return self.reply(401 if self.bearer() else 400, {"message": "Unauthorized"})
        if path == "/platform/sync/v2/reservations" and method == "GET":
            if query.get("rid") != "4242":
                return self.reply(403, {"message": "Not permitted for this rid"})
            items = list(bookings["opentable"].values())
            return self.reply(200, {"hasNextPage": False, "nextPageUrl": None, "offset": 0, "limit": int(query.get("limit", 1000)), "items": items})
        if path.startswith("/platform/sync/v2/guests/") and method == "GET":
            found = guests.get(path.rsplit("/", 1)[1])
            return self.reply(200, found) if found else self.reply(404, {"message": "Guest not found"})
        return self.reply(404, {"message": "Not found"})

    # Collins: "user:key" in Authorization; bookings searched by venue, changed by POST.
    def collins(self, method, path, query, body):
        if self.headers.get("Authorization") != "col-user:col-key":
            return self.reply(401, {"status": 401, "message": "Unauthorized"})
        store = bookings["collins"]
        if path == "/bookings" and method == "GET":
            if query.get("venue_id") != "venue-1":
                return self.reply(403, {"status": 403, "message": "No access to this venue"})
            return self.reply(200, {"status": 200, "payload": {"bookings": list(store.values())}})
        if path.startswith("/bookings/") and method == "POST":
            found = store.get(path.rsplit("/", 1)[1])
            if not found:
                return self.reply(404, {"status": 404, "message": "Booking not found"})
            found.update(body, last_updated=now())
            return self.reply(200, {"status": 200, "payload": {"booking": found}})
        return self.reply(404, {"message": "Not found"})

    def order_hook(self, method, parts, body):
        app, store = parts[0], (mergeport_orders if parts[0] == "mergeport" else ifood_orders)
        if len(parts) == 2 and method == "POST":
            order_id = str(uuid.uuid4())
            if app == "mergeport":
                store[order_id] = {"id": order_id, "status": "receivedByProvider", "creationDate": now(), **body}
            else:
                store[order_id] = {"order": {"id": order_id, **body}, "actions": []}
                ifood_events.append({"id": str(uuid.uuid4()), "code": "PLC", "fullCode": "PLACED", "orderId": order_id, "merchantId": "merchant-1"})
            return self.reply(200, {"id": order_id})
        if len(parts) >= 3 and parts[2] in store:
            if len(parts) == 4 and parts[3] == "cancel":
                if app == "mergeport":
                    store[parts[2]]["status"] = "canceledByProvider"
                else:
                    ifood_events.append({"id": str(uuid.uuid4()), "code": "CAN", "fullCode": "CANCELLED", "orderId": parts[2], "merchantId": "merchant-1"})
            return self.reply(200, store[parts[2]])
        return self.reply(404, {"message": "No such order"})

    # Mergeport: the API key itself in Authorization; active orders polled, states set by PATCH.
    def mergeport(self, method, path, body):
        if self.headers.get("Authorization") != "mp-key":
            return self.reply(401, {"message": "Unauthorized"})
        if path == "/pos/orders" and method == "GET":
            active = [o for o in mergeport_orders.values() if o["status"] not in ("canceledByPOS", "rejectedByPOS", "delivered", "pickedUp")]
            return self.reply(200, active)
        if path.startswith("/pos/orders/") and method == "PATCH":
            order = mergeport_orders.get(path.rsplit("/", 1)[1])
            if not order:
                return self.reply(404, {"message": "Order not found"})
            order["status"] = body.get("state", order["status"])
            return self.reply(200, order)
        return self.reply(404, {"message": "Not found"})

    # iFood: a token for the client's credentials, then events polled and acknowledged, orders read
    # and confirmed.
    def ifood(self, method, path, body):
        if path == "/authentication/v1.0/oauth/token" and method == "POST":
            form = dict(urllib.parse.parse_qsl(self.raw_form))
            if form.get("grantType") == "client_credentials" and form.get("clientId") == "food-client" and form.get("clientSecret") == "food-secret":
                return self.reply(200, {"accessToken": "food-token", "type": "bearer", "expiresIn": 21600})
            return self.reply(401, {"error": {"code": "Unauthorized", "message": "Invalid credentials"}})
        if self.bearer() != "food-token":
            return self.reply(401, {"message": "Unauthorized"})
        if path == "/merchant/v1.0/merchants/merchant-1/status" and method == "GET":
            return self.reply(200, [{"operation": "DELIVERY", "available": True, "state": "OK"}])
        if path == "/events/v1.0/events:polling" and method == "GET":
            if self.headers.get("x-polling-merchants") != "merchant-1":
                return self.reply(403, {"message": "Merchant not permitted"})
            waiting = [e for e in ifood_events if e["id"] not in ifood_acked]
            if not waiting:
                self.send_response(204)
                self.send_header("Content-Length", "0")
                self.end_headers()
                return None
            return self.reply(200, waiting)
        if path == "/events/v1.0/events/acknowledgment" and method == "POST":
            ifood_acked.update(e["id"] for e in (body if isinstance(body, list) else []))
            return self.reply(202, {})
        parts = path.strip("/").split("/")
        if len(parts) >= 4 and parts[:3] == ["order", "v1.0", "orders"] and parts[3] in ifood_orders:
            record = ifood_orders[parts[3]]
            if len(parts) == 4 and method == "GET":
                return self.reply(200, record["order"])
            if len(parts) == 5 and parts[4] == "cancellationReasons":
                return self.reply(200, [{"cancelCodeId": "501", "description": "Problemas de sistema"}])
            if len(parts) == 5 and method == "POST":
                record["actions"].append(parts[4])
                return self.reply(202, {})
        return self.reply(404, {"message": "Not found"})

    def log_message(self, *args):
        pass


if __name__ == "__main__":
    print(f"Stand-in booking sites and delivery apps on http://127.0.0.1:{PORT}", flush=True)
    ThreadingHTTPServer(("127.0.0.1", PORT), Services).serve_forever()
