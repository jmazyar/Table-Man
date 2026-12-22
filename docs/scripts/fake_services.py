#!/usr/bin/env python3
"""Stand-ins for the booking sites, delivery apps and couriers TableMan connects as add-ons (server/src/services.rs), so the
Checks workflow can test them without real accounts. They follow each site's published API where
TableMan uses it. Start TableMan with:

  THEFORK_AUTH_URL=http://127.0.0.1:<port>/thefork/oauth/token
  THEFORK_API_BASE=http://127.0.0.1:<port>/thefork/manager
  OPENTABLE_OAUTH_BASE=http://127.0.0.1:<port>/opentable/oauth
  OPENTABLE_API_BASE=http://127.0.0.1:<port>/opentable/platform
  COLLINS_API_BASE=http://127.0.0.1:<port>/collins/v4
  MERGEPORT_API_BASE=http://127.0.0.1:<port>/mergeport/v4
  IFOOD_API_BASE=http://127.0.0.1:<port>/ifood
  DOORDASH_API_BASE=http://127.0.0.1:<port>/doordash
  HUBRISE_OAUTH_BASE=http://127.0.0.1:<port>/hubrise/oauth   HUBRISE_API_BASE=http://127.0.0.1:<port>/hubrise/v1
  STUART_API_BASE=http://127.0.0.1:<port>/stuart

Usage: python docs/scripts/fake_services.py [port]     (default 8092)

Keys: TheFork client fork-client / fork-secret, restaurant rest-uuid-1. OpenTable client
ot-client / ot-secret, RID 4242. Collins user col-user, key col-key, venue venue-1. Mergeport API key mp-key. iFood client
food-client / food-secret, merchant merchant-1.
Test hooks: POST /_test/<site>/bookings adds a booking (the site's own fields) and returns its id;
POST /_test/<site>/bookings/<id> changes it; GET /_test/<site>/bookings/<id> shows it. For the
delivery apps the same with /orders: POST /_test/mergeport/orders adds an order, POST
/_test/ifood/orders an order with its PLC event; POST /_test/ifood/orders/<id>/cancel adds a CAN
event; GET /_test/<app>/orders/<id> shows its state (Mergeport) or the actions taken (iFood).
DoorDash Drive: GET /_test/doordash/key gives an access key; GET /_test/doordash/latest shows the
last delivery; POST /_test/doordash/deliveries/<id> changes it, such as {"delivery_status": ...}.
HubRise (client hub-client / hub-secret, code hub-code): POST /_test/hubrise/orders adds an order
with its event; POST /_test/hubrise/orders/<id> changes it (with an update event); GET shows it.
Stuart (stu-client / stu-secret): GET /_test/stuart/latest; POST /_test/stuart/jobs/<id> sets
{"status", "delivery_status"}.
Uses only the Python standard library.
"""
import base64
import hashlib
import hmac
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
# DoorDash Drive: deliveries by TableMan's id, and the access key the checks connect with.
doordash, DOORDASH_KEY = {}, {"developer_id": "dev-1", "key_id": "key-1", "secret": b"tableman-signing-secret"}
# HubRise: orders by id, the change events waiting, the callback, the statuses TableMan sent.
hubrise = {"orders": {}, "events": [], "callback": None, "patches": []}
# Stuart: jobs by id.
stuart_jobs = {}
DOORDASH_SIGNING_SECRET = base64.urlsafe_b64encode(DOORDASH_KEY["secret"]).decode().rstrip("=")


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

    def do_PUT(self):
        self.route("PUT")

    def do_DELETE(self):
        self.route("DELETE")

    def route(self, method):
        url = urllib.parse.urlsplit(self.path)
        path, query = url.path, dict(urllib.parse.parse_qsl(url.query))
        self.raw_form = ""
        body = self.body() if method in ("POST", "PATCH", "PUT") else {}
        with lock:
            if path.startswith("/_test/hubrise/") or path.startswith("/_test/stuart/"):
                return self.hub_hook(method, path.split("/")[2:], body)
            if path.startswith("/hubrise/"):
                return self.hubrise(method, path[len("/hubrise"):], body)
            if path.startswith("/stuart/"):
                return self.stuart(method, path[len("/stuart"):], body)
            if path.startswith("/_test/doordash/"):
                return self.doordash_hook(method, path.split("/")[3:], body)
            if path.startswith("/_test/mergeport/") or path.startswith("/_test/ifood/"):
                return self.order_hook(method, path.split("/")[2:], body)
            if path.startswith("/_test/"):
                return self.test_hook(method, path.split("/")[2:], body)
            if path.startswith("/doordash/"):
                return self.doordash(method, path[len("/doordash"):], body)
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

    # DoorDash Drive: a JWT the restaurant signs itself (HS256, "dd-ver" in its header), checked here
    # the way DoorDash does, so the checks test TableMan's signing.
    def doordash_token_ok(self):
        try:
            header, claims, signature = self.bearer().split(".")
            pad = lambda part: part + "=" * (-len(part) % 4)
            expected = hmac.new(DOORDASH_KEY["secret"], f"{header}.{claims}".encode(), hashlib.sha256).digest()
            head, body = json.loads(base64.urlsafe_b64decode(pad(header))), json.loads(base64.urlsafe_b64decode(pad(claims)))
            return (hmac.compare_digest(base64.urlsafe_b64decode(pad(signature)), expected) and head.get("dd-ver") == "DD-JWT-V1" and head.get("alg") == "HS256"
                    and body.get("aud") == "doordash" and body.get("iss") == DOORDASH_KEY["developer_id"] and body.get("kid") == DOORDASH_KEY["key_id"])
        except (ValueError, json.JSONDecodeError):
            return False

    def doordash(self, method, path, body):
        if not self.doordash_token_ok():
            return self.reply(401, {"code": "authentication_error", "message": "The [Authorization] header is invalid"})
        parts = path.strip("/").split("/")
        if parts[:2] != ["drive", "v2"] or len(parts) < 3 or parts[2] != "deliveries":
            return self.reply(404, {"message": "Not found"})
        if len(parts) == 3 and method == "POST":
            for field in ("external_delivery_id", "dropoff_address", "dropoff_phone_number"):
                if not body.get(field):
                    return self.reply(400, {"code": "validation_error", "message": f"{field} is required"})
            if body["external_delivery_id"] in doordash:
                return self.reply(409, {"code": "duplicate_delivery_id", "message": "Duplicate delivery ID"})
            delivery = {**body, "delivery_status": "created", "tracking_url": f"https://track.example/{body['external_delivery_id']}", "fee": 975}
            doordash[body["external_delivery_id"]] = delivery
            return self.reply(200, delivery)
        delivery = doordash.get(parts[3]) if len(parts) >= 4 else None
        if not delivery:
            return self.reply(404, {"code": "not_found", "message": "Delivery not found"})
        if len(parts) == 4 and method == "GET":
            return self.reply(200, delivery)
        if len(parts) == 5 and parts[4] == "cancel" and method == "PUT":
            if delivery["delivery_status"] not in ("created", "confirmed"):
                return self.reply(409, {"code": "cancellation_not_allowed", "message": "Deliveries can't be cancelled after a Dasher is assigned"})
            delivery["delivery_status"] = "cancelled"
            return self.reply(200, delivery)
        return self.reply(404, {"message": "Not found"})

    def doordash_hook(self, method, parts, body):
        if parts == ["key"]:
            return self.reply(200, {"developer_id": DOORDASH_KEY["developer_id"], "key_id": DOORDASH_KEY["key_id"], "signing_secret": DOORDASH_SIGNING_SECRET})
        if parts == ["latest"] and doordash:
            return self.reply(200, list(doordash.values())[-1])
        if len(parts) == 2 and parts[0] == "deliveries" and parts[1] in doordash:
            if method == "POST":
                doordash[parts[1]].update(body)
            return self.reply(200, doordash[parts[1]])
        return self.reply(404, {"message": "No such delivery"})

    # HubRise: a one-time code for a lasting token (client hub-client / hub-secret, code hub-code),
    # a passive callback whose events are polled and deleted, and orders patched with a status.
    def hubrise(self, method, path, body):
        if path == "/oauth/token" and method == "POST":
            form = dict(urllib.parse.parse_qsl(self.raw_form))
            basic = base64.b64encode(b"hub-client:hub-secret").decode()
            if self.headers.get("Authorization") != f"Basic {basic}" or form.get("code") != "hub-code":
                return self.reply(401, {"message": "Invalid authorization code"})
            return self.reply(200, {"access_token": "hub-token", "location_id": "loc-1", "account_id": "acc-1"})
        if self.headers.get("X-Access-Token") != "hub-token":
            return self.reply(401, {"message": "Invalid access token"})
        if path == "/v1/callback" and method == "POST":
            hubrise["callback"] = body
            return self.reply(200, {**body, "location_id": "loc-1"})
        if path == "/v1/callback/events" and method == "GET":
            return self.reply(200, list(hubrise["events"]))
        if path.startswith("/v1/callback/events/") and method == "DELETE":
            event_id = path.rsplit("/", 1)[1]
            hubrise["events"] = [e for e in hubrise["events"] if e["id"] != event_id]
            return self.reply(200, {})
        parts = path.strip("/").split("/")
        if len(parts) == 5 and parts[:2] == ["v1", "locations"] and parts[3] == "orders" and parts[4] in hubrise["orders"]:
            order = hubrise["orders"][parts[4]]
            if method == "PATCH":
                order.update(body)
                hubrise["patches"].append(body)
            return self.reply(200, order)
        return self.reply(404, {"message": "Not found"})

    # Stuart: client credentials for a token (stu-client / stu-secret), then jobs.
    def stuart(self, method, path, body):
        if path == "/oauth/token" and method == "POST":
            form = dict(urllib.parse.parse_qsl(self.raw_form))
            if form.get("grant_type") == "client_credentials" and form.get("client_id") == "stu-client" and form.get("client_secret") == "stu-secret":
                return self.reply(200, {"access_token": "stu-token", "token_type": "Bearer", "expires_in": 2592000, "scope": "api"})
            return self.reply(401, {"error": "invalid_client"})
        if self.bearer() != "stu-token":
            return self.reply(401, {"error": "invalid_token"})
        if path == "/v2/jobs" and method == "POST":
            job = body.get("job", {})
            dropoff = (job.get("dropoffs") or [{}])[0]
            if not dropoff.get("address") or not (job.get("pickups") or [{}])[0].get("address"):
                return self.reply(422, {"error": "RECORD_INVALID", "message": "Address is required"})
            job_id = len(stuart_jobs) + 101
            stuart_jobs[str(job_id)] = {"id": job_id, "status": "searching", "job": job,
                                        "deliveries": [{"id": job_id * 10, "status": "pending", "client_reference": dropoff.get("client_reference"),
                                                        "tracking_url": f"https://stuart.example/track/{job_id}"}]}
            return self.reply(201, stuart_jobs[str(job_id)])
        parts = path.strip("/").split("/")
        job = stuart_jobs.get(parts[2]) if len(parts) >= 3 and parts[:2] == ["v2", "jobs"] else None
        if not job:
            return self.reply(404, {"error": "RECORD_NOT_FOUND"})
        if len(parts) == 3 and method == "GET":
            return self.reply(200, job)
        if len(parts) == 4 and parts[3] == "cancel" and method == "POST":
            job["status"] = "canceled"; job["deliveries"][0]["status"] = "canceled"
            return self.reply(200, {})
        return self.reply(404, {"error": "RECORD_NOT_FOUND"})

    def hub_hook(self, method, parts, body):
        if parts[0] == "hubrise" and parts[1:] == ["orders"] and method == "POST":
            order_id = uuid.uuid4().hex[:5]
            hubrise["orders"][order_id] = {"id": order_id, "location_id": "loc-1", "status": "new", **body}
            hubrise["events"].append({"id": uuid.uuid4().hex[:5], "resource_type": "order", "event_type": "create", "location_id": "loc-1", "order_id": order_id})
            return self.reply(200, {"id": order_id})
        if parts[0] == "hubrise" and len(parts) == 3 and parts[1] == "orders" and parts[2] in hubrise["orders"]:
            if method == "POST":
                hubrise["orders"][parts[2]].update(body)
                hubrise["events"].append({"id": uuid.uuid4().hex[:5], "resource_type": "order", "event_type": "update", "location_id": "loc-1", "order_id": parts[2]})
            return self.reply(200, {**hubrise["orders"][parts[2]], "callback": hubrise["callback"], "events_waiting": len(hubrise["events"])})
        if parts[0] == "stuart" and len(parts) == 3 and parts[1] == "jobs" and parts[2] in stuart_jobs:
            if method == "POST":
                stuart_jobs[parts[2]]["status"] = body.get("status", stuart_jobs[parts[2]]["status"])
                stuart_jobs[parts[2]]["deliveries"][0]["status"] = body.get("delivery_status", stuart_jobs[parts[2]]["deliveries"][0]["status"])
            return self.reply(200, stuart_jobs[parts[2]])
        if parts[0] == "stuart" and parts[1:] == ["latest"] and stuart_jobs:
            return self.reply(200, list(stuart_jobs.values())[-1])
        return self.reply(404, {"message": "No such thing"})

    def log_message(self, *args):
        pass


if __name__ == "__main__":
    print(f"Stand-in booking sites and delivery apps on http://127.0.0.1:{PORT}", flush=True)
    ThreadingHTTPServer(("127.0.0.1", PORT), Services).serve_forever()
