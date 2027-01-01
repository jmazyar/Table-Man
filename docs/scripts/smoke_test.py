#!/usr/bin/env python3
"""End-to-end smoke test for a running TableMan server, run by the Checks workflow on GitHub.

Usage: python docs/scripts/smoke_test.py [base_url]     (default http://localhost:8080)

Uses only the Python standard library. It creates a throwaway restaurant, exercises the owner,
staff and guest flows, and deletes the restaurant at the end. Run it against a test server, not
one in use: it leaves rows in the database if it fails part-way.
"""
import datetime as dt
import json
import os
import socket
import struct
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid
import zlib

BASE = (sys.argv[1] if len(sys.argv) > 1 else "http://localhost:8080").rstrip("/")
passed = 0


def call(method, path, body=None, token=None, expect=200, raw=False, headers=None, data=None):
    global passed
    hdrs = dict(headers or {})
    if body is not None:
        data = json.dumps(body).encode()
        hdrs["Content-Type"] = "application/json"
    if token:
        hdrs["Authorization"] = f"Bearer {token}"
    request = urllib.request.Request(BASE + "/api" + path, data=data, method=method, headers=hdrs)
    try:
        with urllib.request.urlopen(request) as response:
            status, payload = response.status, response.read()
    except urllib.error.HTTPError as error:
        status, payload = error.code, error.read()
    if status != expect:
        raise AssertionError(f"{method} {path}: expected {expect}, got {status}: {payload[:300]!r}")
    passed += 1
    if raw:
        return payload
    return json.loads(payload) if payload else None


def check(condition, message):
    global passed
    if not condition:
        raise AssertionError(message)
    passed += 1


def png():
    """A valid 2x2 PNG."""
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)
    raw = b"".join(b"\x00" + b"\xff\x00\x00" * 2 for _ in range(2))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 2, 2, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")


def multipart(parts):
    boundary = uuid.uuid4().hex
    out = b""
    for name, (filename, content_type, content) in parts.items():
        disposition = f'form-data; name="{name}"' + (f'; filename="{filename}"' if filename else "")
        out += f"--{boundary}\r\nContent-Disposition: {disposition}\r\nContent-Type: {content_type}\r\n\r\n".encode() + content + b"\r\n"
    return out + f"--{boundary}--\r\n".encode(), {"Content-Type": f"multipart/form-data; boundary={boundary}"}


def main():
    suffix = uuid.uuid4().hex[:8]
    owner_email = f"owner-{suffix}@example.com"
    call("GET", "/health")

    # Owner account and settings
    token = call("POST", "/register", {"email": owner_email, "password": "owner-pass-1", "name": "Smoke Test Bistro"})["token"]
    call("POST", "/register", {"email": owner_email, "password": "owner-pass-1", "name": "Again"}, expect=409)
    call("POST", "/login", {"email": owner_email, "password": "wrong-password"}, expect=401)
    token = call("POST", "/login", {"email": owner_email, "password": "owner-pass-1"})["token"]
    call("GET", "/me", expect=401)
    me = call("GET", "/me", token=token)
    call("GET", "/network", expect=401)
    network = call("GET", "/network", token=token)
    check("address" in network and network["devices"] == [] and "loopback_only" in network, "network address is reported, this computer is not listed")
    check(me["role"] == "owner" and me["tables_count"] == 1, "new owner profile")
    slug = me["slug"]
    call("PUT", "/me", {"name": "Smoke Test Bistro", "tables_count": 4, "currency": "EUR", "delivery_enabled": True,
                        "accept_cash": True, "accept_card": True, "country_code": "DE"}, token=token)
    # The kind of place: unknown until chosen, one of a fixed list, kept when left out
    check(call("GET", "/me", token=token)["shop_kind"] is None, "a new restaurant has no kind yet")
    call("PUT", "/me", {"name": "Smoke Test Bistro", "tables_count": 4, "shop_kind": "takeaway"}, token=token)
    check(call("GET", "/me", token=token)["shop_kind"] == "takeaway", "the kind of place is saved")
    call("PUT", "/me", {"name": "Smoke Test Bistro", "tables_count": 4, "shop_kind": "spaceship"}, token=token, expect=400)
    call("PUT", "/me", {"name": "Smoke Test Bistro", "tables_count": 4, "shop_kind": "restaurant"}, token=token)
    call("PUT", "/me", {"name": "Smoke Test Bistro", "tables_count": 4}, token=token)
    check(call("GET", "/me", token=token)["shop_kind"] == "restaurant", "leaving the kind out keeps it")
    call("PUT", "/design", {"hero_color": "#246076", "hero_message": "Welcome!", "hero_style": "coastal"}, token=token)
    call("PUT", "/design", {"hero_color": "#246076", "hero_message": "Welcome!", "guest_layout": "magazine"}, token=token, expect=400)
    call("PUT", "/design", {"hero_color": "#246076", "hero_message": "Welcome!", "hero_style": "night", "guest_layout": "gallery"}, token=token)
    check(call("GET", f"/public/{me['slug']}")["guest_layout"] == "gallery", "the guest page layout is public")
    # The brand kit: the restaurant's own colour, light or dark, and a logo that also makes the icons
    design = {"hero_color": "#246076", "hero_message": "Welcome!", "hero_style": "night", "guest_layout": "gallery"}
    call("PUT", "/design", {**design, "brand_color": "red"}, token=token, expect=400)
    call("PUT", "/design", {**design, "brand_color": "#B3402A", "brand_mode": "sepia"}, token=token, expect=400)
    call("PUT", "/design", {**design, "brand_color": "#B3402A", "brand_mode": "auto"}, token=token)
    brand = call("GET", f"/public/{slug}")
    check(brand["brand_color"] == "#b3402a" and brand["brand_mode"] == "auto" and brand["logo_url"] is None, "the own colour and mode are public")
    call("PUT", "/design", design, token=token)
    check(call("GET", "/me", token=token)["brand_color"] == "#b3402a", "a design without brand fields keeps them")
    body, hdrs = multipart({"photo": ("logo.png", "image/png", png())})
    call("PUT", "/design/logo", token=token, data=body, headers=hdrs)
    logo_url = call("GET", f"/public/{slug}")["logo_url"]
    check(logo_url and logo_url.startswith(f"/api/public/{slug}/logo?v="), "logo url")
    check(urllib.request.urlopen(BASE + logo_url).read()[:4] == b"\x89PNG", "logo served")
    icon = urllib.request.urlopen(f"{BASE}/api/public/{slug}/icon/192").read()
    check(icon[:4] == b"\x89PNG" and int.from_bytes(icon[16:20], "big") == 192, "a 192 pixel icon made from the logo")
    call("GET", f"/public/{slug}/icon/100", expect=404)
    installed = json.loads(urllib.request.urlopen(f"{BASE}/manifest.webmanifest?start=/r/{slug}").read())
    check(all(f"/api/public/{slug}/icon/" in i["src"] for i in installed["icons"]), "the guest page installs with the logo as its icon")
    check(f"/api/public/{slug}/icon/180" in urllib.request.urlopen(f"{BASE}/r/{slug}").read().decode(), "the guest page's tab and home screen icon is the logo")
    call("DELETE", "/design/logo", token=token)
    call("PUT", "/design", {**design, "brand_color": ""}, token=token)
    brand = call("GET", "/me", token=token)
    check(brand["logo_url"] is None and brand["brand_color"] is None, "logo and own colour removed")
    call("GET", f"/public/{slug}/logo", expect=404)

    # Menu
    soup = call("POST", "/menu", {"name": "Soup", "price": 550, "category": "Starters"}, token=token)["id"]
    body, hdrs = multipart({"item": (None, "application/json", json.dumps({"name": "Steak", "price": 2400, "category": "Mains"}).encode()),
                            "photo": ("steak.png", "image/png", png())})
    steak = call("POST", "/menu", token=token, data=body, headers=hdrs)["id"]
    body, hdrs = multipart({"photo": ("bad.png", "image/png", b"not an image")})
    call("PUT", f"/menu/{soup}/photo", token=token, data=body, headers=hdrs, expect=400)
    cake = call("POST", "/menu", {"name": "Cake", "price": 400, "category": "Desserts"}, token=token)["id"]
    # A whole menu at once, as the quick start sends it: all or nothing
    call("POST", "/menu/many", {"items": [{"name": "Tea", "price": 250, "category": "Drinks"}, {"name": "", "price": 100}]}, token=token, expect=400)
    call("POST", "/menu/many", {"items": []}, token=token, expect=400)
    added = call("POST", "/menu/many", {"items": [{"name": "Tea", "price": 250, "category": "Drinks"}, {"name": "Coffee", "price": 280, "category": "Drinks", "description": "Espresso"}]}, token=token)
    check([i["name"] for i in added][-2:] == ["Tea", "Coffee"] and added[-1]["description"] == "Espresso", "a whole menu added at once, in order")
    for item in added[-2:]:
        call("DELETE", f"/menu/{item['id']}", token=token)
    call("POST", f"/menu/{cake}/move", {"direction": "up"}, token=token)
    check([i["id"] for i in call("GET", "/menu", token=token)] == [soup, cake, steak], "menu reordered")
    public = call("GET", f"/public/{slug}")
    check(public["email_enabled"] is False and public["reservation_duration"] == 90, "email status and seating time are public")
    menu = public["menu"]
    photo_url = next(i["photo_url"] for i in menu if i["id"] == steak)
    check(photo_url and photo_url.startswith(f"/api/public/{slug}/menu/"), "photo url")
    check(urllib.request.urlopen(BASE + photo_url).read()[:4] == b"\x89PNG", "photo served")
    call("DELETE", f"/menu/{steak}/photo", token=token)
    call("PUT", f"/menu/{cake}/availability", {"available": False}, token=token)

    # Switching off guest ordering and online reservations
    call("PUT", "/me", {"name": "Smoke Test Bistro", "tables_count": 4, "ordering_enabled": False, "reservations_enabled": False}, token=token)
    switched = call("GET", f"/public/{slug}")
    check(switched["ordering_enabled"] is False and switched["reservations_enabled"] is False, "switches are public")
    call("POST", f"/public/{slug}/orders", {"items": [soup]}, expect=400)
    call("POST", f"/public/{slug}/reservations", {"guest_name": "Off", "contact": "off@example.com", "party_size": 2,
                                                 "starts_at": "2099-06-01T19:00:00Z"}, expect=400)
    call("PUT", "/me", {"name": "Smoke Test Bistro", "tables_count": 4, "ordering_enabled": True, "reservations_enabled": True}, token=token)
    check(call("GET", f"/public/{slug}")["ordering_enabled"] is True, "ordering switched back on")

    # Guest orders and tracking
    call("POST", f"/public/{slug}/orders", {"items": [cake]}, expect=400)  # sold out
    call("POST", f"/public/{slug}/orders", {"table_number": 9, "items": [soup]}, expect=404)
    call("POST", f"/public/{slug}/orders", {"items": [soup], "fulfillment": "delivery"}, expect=400)  # no address
    order = call("POST", f"/public/{slug}/orders", {"table_number": 2, "items": [soup, soup, steak], "payment_method": "card", "note": "No pepper"})
    check(len(order["token"]) > 20 and order["status"] == "new", "order token")
    tracked = call("GET", f"/public/{slug}/orders/{order['token']}")
    check(tracked["total"] == 3500 and len(tracked["items"]) == 3, "order total from stored prices")
    call("GET", f"/public/{slug}/orders/not-a-token", expect=404)
    takeaway = call("POST", f"/public/{slug}/orders", {"items": [steak], "fulfillment": "takeaway", "payment_method": "cash"})
    active = call("GET", "/orders?active=true", token=token)
    check({o["id"] for o in active} == {order["id"], takeaway["id"]} and active[0]["note"] == "No pepper", "active orders")
    for status in ["accepted", "preparing", "ready"]:
        call("PUT", f"/orders/{order['id']}", {"status": status}, token=token)
    call("PUT", f"/orders/{order['id']}", {"status": "eaten"}, token=token, expect=400)
    check(call("GET", f"/public/{slug}/orders/{order['token']}")["status"] == "ready", "guest sees status")
    call("PUT", f"/orders/{takeaway['id']}", {"status": "completed"}, token=token)
    call("PUT", f"/orders/{takeaway['id']}/payment", {"payment_status": "paid", "payment_method": "cash"}, token=token)

    # Table service, floor, bill and settle
    first = call("POST", f"/public/{slug}/requests", {"table_number": 2, "request_type": "bill"})
    again = call("POST", f"/public/{slug}/requests", {"table_number": 2, "request_type": "bill"})
    check(first["id"] == again["id"], "duplicate request reuses the open one")
    call("POST", f"/public/{slug}/requests", {"table_number": 2, "request_type": "dance"}, expect=400)
    # A tablet that lost the answer sends the order again with the same code: one order, not two.
    request_id = f"smoke-{uuid.uuid4()}"
    staff_order = call("POST", "/orders", {"table_number": 2, "items": [soup], "note": "Extra bread", "request_id": request_id}, token=token)
    repeat = call("POST", "/orders", {"table_number": 2, "items": [soup], "note": "Extra bread", "request_id": request_id}, token=token)
    check(repeat["id"] == staff_order["id"] and repeat.get("repeated") is True and not staff_order.get("repeated"), "order sent twice with one code")
    call("POST", "/orders", {"table_number": 2, "items": [soup], "request_id": "bad id!"}, token=token, expect=400)
    table2 = call("GET", "/tables", token=token)[1]
    check(table2["active_orders"] == 2 and table2["open_requests"] == 1 and table2["unpaid_total"] == 3500 + 550, "table summary")
    bill = call("GET", "/tables/2/bill", token=token)
    check(bill["totals"][0]["total"] == 4050 and len(bill["orders"]) == 2, "bill")
    call("PUT", "/tables/2", {"status": "occupied"}, token=token)
    check(call("POST", "/tables/2/settle", {"payment_method": "card"}, token=token)["orders_paid"] == 2, "settled")
    table2 = call("GET", "/tables", token=token)[1]
    check(table2["status"] == "cleaning" and table2["open_requests"] == 0 and table2["unpaid_total"] == 0, "table after settle")
    check(call("GET", f"/public/{slug}/orders/{order['token']}")["status"] == "completed", "served order completed on settle")
    call("PUT", f"/orders/{staff_order['id']}", {"status": "completed"}, token=token)

    # Reservations with opening hours and capacity
    call("PUT", "/reservation-settings", {"timezone": "Europe/Berlin", "duration_minutes": 120, "capacity": 6, "auto_confirm": False,
                                          "hours": [{"weekday": d, "opens": "12:00", "closes": "22:00"} for d in range(1, 8)]}, token=token)
    call("PUT", "/reservation-settings", {"timezone": "Mars/Base", "duration_minutes": 120, "auto_confirm": False, "hours": []}, token=token, expect=400)
    day = (dt.date.today() + dt.timedelta(days=3)).isoformat()
    slots = call("GET", f"/public/{slug}/availability?date={day}&party=2")
    check(slots["hours_configured"] and slots["slots"][0]["label"] == "12:00" and slots["slots"][-1]["label"] == "20:00", "slots")
    seven = slots["slots"][14]["starts_at"]  # 19:00
    check(slots["slots"][14]["label"] == "19:00", "19:00 slot")
    booking = call("POST", f"/public/{slug}/reservations", {"guest_name": "Ann", "contact": "ann@example.com", "party_size": 4, "starts_at": seven, "note": "Window"})
    check(booking["status"] == "pending", "pending booking")
    call("POST", f"/public/{slug}/reservations", {"guest_name": "Bob", "contact": "bob@example.com", "party_size": 3, "starts_at": seven}, expect=409)
    call("POST", f"/public/{slug}/reservations", {"guest_name": "Big", "contact": "big@example.com", "party_size": 7, "starts_at": seven}, expect=400)
    night = dt.datetime.fromisoformat(seven.replace("Z", "+00:00")) + dt.timedelta(hours=4)
    call("POST", f"/public/{slug}/reservations", {"guest_name": "Late", "contact": "late@example.com", "party_size": 2, "starts_at": night.isoformat()}, expect=400)
    labels = [s["label"] for s in call("GET", f"/public/{slug}/availability?date={day}&party=3")["slots"]]
    check("19:00" not in labels and "17:30" not in labels and "17:00" in labels and "20:30" not in labels, "capacity hides overlapping slots")
    guest_view = call("GET", f"/public/{slug}/reservations/{booking['token']}")
    check(guest_view["party_size"] == 4 and guest_view["status"] == "pending", "guest reservation view")
    upcoming = call("GET", "/reservations", token=token)
    check(upcoming[0]["note"] == "Window", "staff sees reservation")
    call("PUT", f"/reservations/{upcoming[0]['id']}", {"status": "confirmed", "table_number": 3}, token=token)
    call("PUT", f"/reservations/{upcoming[0]['id']}", {"table_number": 99}, token=token, expect=404)
    check(call("GET", f"/public/{slug}/reservations/{booking['token']}")["status"] == "confirmed", "guest sees confirmation")
    call("POST", f"/public/{slug}/reservations/{booking['token']}/cancel")
    call("POST", f"/public/{slug}/reservations/{booking['token']}/cancel", expect=400)
    phone = call("POST", "/reservations", {"guest_name": "Phone", "contact": "+49 30 1234", "party_size": 10,
                                            "starts_at": (dt.datetime.now(dt.timezone.utc) + dt.timedelta(days=1)).isoformat(), "table_number": 1}, token=token)
    check(phone["status"] == "confirmed", "staff booking confirmed")

    # Team accounts and roles
    staff_email, manager_email = f"staff-{suffix}@example.com", f"manager-{suffix}@example.com"
    call("POST", "/staff", {"name": "Sam", "email": owner_email, "password": "staff-pass-1", "role": "staff"}, token=token, expect=409)
    sam = call("POST", "/staff", {"name": "Sam", "email": staff_email, "password": "staff-pass-1", "role": "staff"}, token=token)["id"]
    call("POST", "/staff", {"name": "Mia", "email": manager_email, "password": "manager-pass-1", "role": "manager"}, token=token)
    staff_token = call("POST", "/login", {"email": staff_email, "password": "staff-pass-1"})["token"]
    manager_token = call("POST", "/login", {"email": manager_email, "password": "manager-pass-1"})["token"]
    check(call("GET", "/me", token=staff_token)["role"] == "staff", "staff role")
    call("GET", "/orders", token=staff_token)
    call("PUT", f"/menu/{cake}/availability", {"available": True}, token=staff_token)
    call("POST", "/menu", {"name": "Nope", "price": 1}, token=staff_token, expect=403)

    # Add-ons: listed for managers, switched on and off, and what is off is refused
    call("GET", "/addons", token=staff_token, expect=403)
    addons = call("GET", "/addons", token=token)
    state = {a["id"]: a for a in addons["addons"]}
    check(state["checkout"]["on"] and state["ordering"]["on"] and not state["waitlist"]["on"], "add-ons start with their defaults")
    check(state["mollie"]["here"] and not state["razorpay"]["here"] and not state["stripe"]["switch"], "services follow the country")
    call("PUT", "/addons/stripe", {"on": True}, token=token, expect=400)
    call("PUT", "/addons/nothing", {"on": True}, token=token, expect=404)
    call("PUT", "/addons/checkout", {"on": True}, token=staff_token, expect=403)
    call("PUT", "/addons/tips", {"on": True}, token=token)
    off = {a["id"]: a for a in call("PUT", "/addons/checkout", {"on": False}, token=token)["addons"]}
    check(not off["checkout"]["on"] and not off["tips"]["on"], "tips go off with the checkout screen")
    call("PUT", "/addons/tips", {"on": True}, token=token, expect=400)
    check("checkout" not in call("GET", "/me", token=token)["addons"], "the profile lists the add-ons that are on")
    call("PUT", "/addons/checkout", {"on": True}, token=token)
    call("PUT", "/addons/languages", {"on": False}, token=token)
    check(call("GET", f"/public/{slug}")["menu_languages"]["extra"] == [], "no extra languages while the add-on is off")
    call("PUT", "/addons/languages", {"on": True}, token=token)
    call("PUT", "/addons/google", {"on": False}, token=token)
    check(call("GET", f"/public/{slug}")["google_review_url"] is None, "no review button while Google is off")
    call("PUT", "/addons/google", {"on": True}, token=token)
    call("PUT", "/addons/waitlist", {"on": True}, token=token)
    check(call("GET", f"/public/{slug}")["waitlist_enabled"] is True, "an add-on with an older switch turns it on")
    call("PUT", "/addons/waitlist", {"on": False}, token=token)
    call("GET", "/reports", token=staff_token, expect=403)
    call("GET", "/staff", token=manager_token, expect=403)
    call("DELETE", "/me", {"password": "manager-pass-1"}, token=manager_token, expect=403)
    call("GET", "/reports", token=manager_token)
    call("PUT", f"/staff/{sam}", {"name": "Sam", "role": "manager"}, token=token)
    check(call("GET", "/me", token=staff_token)["role"] == "manager", "role change applies immediately")
    call("PUT", f"/staff/{sam}/password", {"password": "new-staff-pass"}, token=token)
    call("GET", "/me", token=staff_token, expect=401)
    call("DELETE", f"/staff/{sam}", token=token)
    call("POST", "/login", {"email": staff_email, "password": "new-staff-pass"}, expect=401)

    # Reports and export
    report = call("GET", "/reports", token=token)
    eur = report["totals"][0]
    check(eur["order_count"] == 3 and eur["total"] == 2400 + 3500 + 550 and eur["paid_total"] == eur["total"], "report totals")
    check(report["top_items"][0]["name"] == "Soup" and report["top_items"][0]["quantity"] == 3, "top items")
    csv = call("GET", "/reports/orders.csv", token=token, raw=True).decode("utf-8-sig")
    check(csv.startswith("order_id,") and csv.count("\r\n") == 4 and '"No pepper"' in csv, "csv export")
    call("GET", "/reports?from=2030-01-02&to=2030-01-01", token=token, expect=400)

    # Backup and restore
    call("GET", "/backup", token=manager_token, expect=403)
    body, hdrs = multipart({"photo": ("cake.png", "image/png", png())})
    call("PUT", f"/menu/{cake}/photo", token=token, data=body, headers=hdrs)
    backup = call("GET", "/backup", token=token)
    check(backup["tableman_backup"] == 1 and backup["restaurant"]["slug"] == slug and len(backup["menu"]) == 3 and len(backup["orders"]) == 3
          and len(backup["staff"]) == 1 and len(backup["opening_hours"]) == 7, "backup contents")
    check(sum(1 for i in backup["menu"] if i["photo"]) == 1, "backup includes photos")
    call("DELETE", f"/menu/{soup}", token=token)
    call("POST", "/backup", {"password": "wrong", "backup": backup}, token=token, expect=401)
    call("POST", "/backup", {"password": "owner-pass-1", "backup": {"tableman_backup": 99}}, token=token, expect=400)
    call("POST", "/backup", {"password": "owner-pass-1", "backup": {"hello": 1}}, token=token, expect=400)
    restored = call("POST", "/backup", {"password": "owner-pass-1", "backup": backup}, token=token)
    check(restored["restored"]["menu"] == 3, "restore reports counts")
    menu = call("GET", "/menu", token=token)
    check([i["name"] for i in menu] == ["Soup", "Cake", "Steak"], "menu restored in order")
    cake_photo = next(i["photo_url"] for i in call("GET", f"/public/{slug}")["menu"] if i["name"] == "Cake")
    check(urllib.request.urlopen(BASE + cake_photo).read()[:4] == b"\x89PNG", "restored photo served")
    tracked = call("GET", f"/public/{slug}/orders/{order['token']}")
    check(tracked["total"] == 3500 and tracked["status"] == "completed", "guest order link works after restore")
    report = call("GET", "/reports", token=token)
    check(report["totals"][0]["order_count"] == 3 and report["top_items"][0]["name"] == "Soup", "reports after restore")
    check(len(call("GET", "/reservation-settings", token=token)["hours"]) == 7, "opening hours restored")
    call("GET", "/me", token=manager_token, expect=401)  # restored team members sign in again
    manager_token = call("POST", "/login", {"email": manager_email, "password": "manager-pass-1"})["token"]
    check(call("GET", "/me", token=manager_token)["role"] == "manager", "team restored with passwords")
    other = call("POST", "/register", {"email": f"other-{suffix}@example.com", "password": "other-pass-1", "name": "Other"})["token"]
    call("POST", "/backup", {"password": "other-pass-1", "backup": backup}, token=other, expect=409)
    check(call("GET", "/me", token=other)["name"] == "Other", "failed restore changes nothing")
    call("DELETE", "/me", {"password": "other-pass-1"}, token=other)

    google_details(token, slug)
    menu_languages(token, slug, menu)
    waitlist(token, manager_token, slug)
    split_bill(manager_token, menu)
    small_business(token, manager_token, menu)
    kiosk(token, manager_token, menu)

    # Online payments, against the stand-in Stripe of fake_providers.py (STRIPE_STAND_IN is its address)
    if os.environ.get("STRIPE_STAND_IN"):
        online_payments(token, manager_token, slug, menu[0]["id"])
        card_readers(token, manager_token, menu[0]["id"])
        checkout(token, manager_token, menu[0]["id"])

    # Passwords
    call("POST", "/password/forgot", {"email": owner_email})
    call("POST", "/password/forgot", {"email": f"nobody-{suffix}@example.com"})
    call("POST", "/password/reset", {"token": "invalid", "password": "whatever-123"}, expect=400)
    call("PUT", "/password", {"current_password": "wrong", "new_password": "owner-pass-2"}, token=token, expect=401)
    new_token = call("PUT", "/password", {"current_password": "owner-pass-1", "new_password": "owner-pass-2"}, token=token)["token"]
    call("GET", "/me", token=token, expect=401)
    call("GET", "/me", token=new_token)

    # Delete the restaurant
    call("DELETE", "/me", {"password": "owner-pass-1"}, token=new_token, expect=401)
    call("DELETE", "/me", {"password": "owner-pass-2"}, token=new_token)
    call("GET", f"/public/{slug}", expect=404)
    call("POST", "/login", {"email": manager_email, "password": "manager-pass-1"}, expect=401)
    print(f"OK: {passed} checks passed against {BASE}")


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None


def online_payments(token, manager_token, slug, dish):
    settings = call("GET", "/payments", token=token)
    check(settings["providers"][0] == {"provider": "stripe", "connected": False, "online_enabled": False}, "Stripe starts disconnected")
    call("GET", "/payments", token=manager_token, expect=403)
    call("PUT", "/payments/stripe", {"secret_key": "pk_test_public"}, token=token, expect=400)
    call("PUT", "/payments/stripe", {"secret_key": "sk_test_wrong"}, token=token, expect=400)
    call("PUT", "/payments/stripe", {"online_enabled": True}, token=token, expect=400)  # no key yet
    call("PUT", "/payments/nowhere", {"secret_key": "sk_test_tableman"}, token=token, expect=404)
    stripe = call("PUT", "/payments/stripe", {"secret_key": "sk_test_tableman"}, token=token)["providers"][0]
    check(stripe["connected"] and stripe["test_mode"] and stripe["online_enabled"] and stripe["account_name"] == "Stand-in Stripe"
          and stripe["key_hint"] == "sk_test_…eman" and "secret" not in json.dumps(stripe), f"Stripe connected, key never shown: {stripe}")
    check(call("GET", f"/public/{slug}")["online_payment"] is True, "guests are offered online payment")

    back = f"{BASE}/r/{slug}?table=1"
    order = {"items": [dish, dish], "payment_method": "online"}
    call("POST", "/orders", order, token=token, expect=400)  # staff take payment in person
    call("POST", f"/public/{slug}/orders", order, expect=400)  # no return address
    call("POST", f"/public/{slug}/orders", {**order, "return_url": f"https://elsewhere.example/r/{slug}"}, expect=400)
    placed = call("POST", f"/public/{slug}/orders", {**order, "return_url": back})
    check(placed["status"] == "awaiting_payment" and placed["payment_url"].startswith(os.environ["STRIPE_STAND_IN"]), "online order waits for payment")
    check(all(o["id"] != placed["id"] for o in call("GET", "/orders?active=1", token=token)), "unpaid online order is not sent to the kitchen")
    check(call("GET", f"/public/{slug}/orders/{placed['token']}")["status"] == "awaiting_payment", "guest sees it waits for payment")
    again = call("POST", f"/public/{slug}/orders/{placed['token']}/pay", {"return_url": back})
    check(again["payment_url"] != placed["payment_url"], "a guest can open a new payment page")

    try:
        urllib.request.build_opener(NoRedirect).open(placed["payment_url"])
        raise AssertionError("the stand-in payment page did not send the guest back")
    except urllib.error.HTTPError as error:
        check(error.code == 303 and error.headers["Location"] == back, "the guest comes back to the guest page")
    tracked = call("GET", f"/public/{slug}/orders/{placed['token']}")
    check(tracked["status"] == "new" and tracked["payment_status"] == "paid" and tracked["payment_method"] == "online"
          and "owner_id" not in tracked, "paid online order goes to the kitchen")
    check(any(o["id"] == placed["id"] and o["payment_status"] == "paid" for o in call("GET", "/orders?active=1", token=token)), "kitchen sees the paid order")
    call("POST", f"/public/{slug}/orders/{placed['token']}/pay", {"return_url": back}, expect=400)  # already paid

    stripe = call("PUT", "/payments/stripe", {"online_enabled": False}, token=token)["providers"][0]
    check(stripe["connected"] and not stripe["online_enabled"], "online payment switched off")
    check(call("GET", f"/public/{slug}")["online_payment"] is False, "guests are no longer offered online payment")
    call("POST", f"/public/{slug}/orders", {**order, "return_url": back}, expect=400)
    call("DELETE", "/payments/stripe", token=token)
    check(not call("GET", "/payments", token=token)["providers"][0]["connected"], "Stripe disconnected")

    # Mollie, then PayPal, take online payments instead: one provider at a time
    call("PUT", "/payments/stripe", {"secret_key": "sk_test_tableman"}, token=token)
    call("PUT", "/payments/mollie", {"secret_key": "sk_test_tableman"}, token=token, expect=400)
    call("PUT", "/payments/mollie", {"secret_key": "test_wrong_key"}, token=token, expect=400)
    providers = call("PUT", "/payments/mollie", {"secret_key": MOLLIE_KEY}, token=token)["providers"]
    mollie = provider(providers, "mollie")
    check(mollie["connected"] and mollie["test_mode"] and mollie["online_enabled"] and mollie["account_name"] == "Stand-in Mollie"
          and mollie["key_hint"] == "test_…0000" and not provider(providers, "stripe")["online_enabled"], "Mollie takes over online payment")
    placed = call("POST", f"/public/{slug}/orders", {**order, "return_url": back})
    check(placed["status"] == "awaiting_payment" and "/mollie/" in placed["payment_url"], "online order paid with Mollie")
    check(follow(placed["payment_url"]) == back, "back from Mollie's page")
    check(call("GET", f"/public/{slug}/orders/{placed['token']}")["payment_status"] == "paid", "Mollie payment recorded")

    call("PUT", "/payments/paypal", {"secret_key": "tableman-secret"}, token=token, expect=400)  # no client id
    call("PUT", "/payments/paypal", {"client_id": "tableman-client", "secret_key": "wrong"}, token=token, expect=400)
    providers = call("PUT", "/payments/paypal", {"client_id": "tableman-client", "secret_key": "tableman-secret"}, token=token)["providers"]
    paypal = provider(providers, "paypal")
    check(paypal["online_enabled"] and not provider(providers, "mollie")["online_enabled"] and "tableman-secret" not in json.dumps(providers)
          and paypal["merchant_code"] == "…ient", "PayPal takes over online payment, secret never shown")
    placed = call("POST", f"/public/{slug}/orders", {**order, "return_url": back})
    check("/paypal/" in placed["payment_url"], "online order paid with PayPal")
    check(call("GET", f"/public/{slug}/orders/{placed['token']}")["payment_status"] == "unpaid", "not paid before approval")
    check(follow(placed["payment_url"]) == back, "back from PayPal's page")
    check(call("GET", f"/public/{slug}/orders/{placed['token']}")["payment_status"] == "paid", "approved PayPal payment captured")
    providers = call("PUT", "/payments/mollie", {"online_enabled": True}, token=token)["providers"]
    check([p["provider"] for p in providers if p["online_enabled"]] == ["mollie"], "switching back to Mollie")

    # Razorpay, Mercado Pago and Paystack: payment pages, each found by its own reference
    for name, keys, wrong in REGIONAL:
        call("PUT", f"/payments/{name}", {**keys, "secret_key": "nonsense"}, token=token, expect=400)
        call("PUT", f"/payments/{name}", {**keys, **wrong}, token=token, expect=400)
        providers = call("PUT", f"/payments/{name}", keys, token=token)["providers"]
        connected = provider(providers, name)
        check(connected["online_enabled"] and connected["test_mode"] and keys["secret_key"] not in json.dumps(providers)
              and [p["provider"] for p in providers if p["online_enabled"]] == [name], f"{name} connected for online payment")
        placed = call("POST", f"/public/{slug}/orders", {**order, "return_url": back})
        check(f"/{name}-page/" in placed["payment_url"], f"online order paid with {name}")
        check(call("GET", f"/public/{slug}/orders/{placed['token']}")["payment_status"] == "unpaid", f"{name}: not paid yet")
        check(follow(placed["payment_url"]) == back, f"back from {name}'s page")
        tracked = call("GET", f"/public/{slug}/orders/{placed['token']}")
        check(tracked["payment_status"] == "paid" and tracked["status"] == "new", f"{name} payment recorded")
    for name in ("mollie", "paypal", "stripe", "razorpay", "mercadopago", "paystack"):
        call("DELETE", f"/payments/{name}", token=token)
    check(call("GET", f"/public/{slug}")["online_payment"] is False, "no online payment without accounts")


MOLLIE_KEY = "test_tableman_mollie_key_0000000000"
# Provider, keys the stand-in accepts, and keys of the right form that it refuses.
REGIONAL = [
    ("razorpay", {"client_id": "rzp_test_tableman", "secret_key": "razorpay-secret"}, {"secret_key": "wrong-secret"}),
    ("mercadopago", {"secret_key": "TEST-tableman-token"}, {"secret_key": "TEST-wrong-token"}),
    ("paystack", {"secret_key": "sk_test_paystack_tableman"}, {"secret_key": "sk_test_wrong"}),
]


def provider(providers, name):
    return next(p for p in providers if p["provider"] == name)


def follow(url):
    """Opens a stand-in payment page, as the guest would, and returns where it sends them back to."""
    try:
        urllib.request.build_opener(NoRedirect).open(url)
    except urllib.error.HTTPError as error:
        if error.code == 303:
            return error.headers["Location"]
        raise
    raise AssertionError(f"{url} did not send the guest back")


def menu_languages(token, slug, menu):
    """The menu in other languages: the restaurant's languages, category names and a dish's translations."""
    languages = call("GET", "/menu/languages", token=token)
    check(languages["base"] == "en" and languages["extra"] == [] and any(l["code"] == "zh-Hans" for l in languages["known"]), "one language at first")
    call("PUT", "/menu/languages", {"base": "en", "extra": ["xx"]}, token=token, expect=400)
    call("PUT", "/menu/languages", {"base": "xx", "extra": []}, token=token, expect=400)
    languages = call("PUT", "/menu/languages", {"base": "en", "extra": ["de", "zh-Hans", "en", "de"],
                                                "categories": {"de": {"Starters": "Vorspeisen", "Mains": " "}, "fr": {"Starters": "Entrées"}}}, token=token)
    check(languages["extra"] == ["de", "zh-Hans"] and languages["categories"] == {"de": {"Starters": "Vorspeisen"}}
          and languages["names"] == {"en": "English", "de": "Deutsch", "zh-Hans": "简体中文"}, "languages and category names saved")
    soup = next(i for i in menu if i["name"] == "Soup")
    fields = {"name": "Soup", "price": soup["price"], "category": soup["category"], "description": soup["description"], "allergens": soup["allergens"]}
    call("PUT", f"/menu/{soup['id']}", {**fields, "translations": {"xx": {"name": "?"}}}, token=token, expect=400)
    call("PUT", f"/menu/{soup['id']}", {**fields, "translations": {"de": {"name": " Suppe ", "description": ""}, "zh-Hans": {"name": "汤"}}}, token=token)
    call("PUT", f"/menu/{soup['id']}", fields, token=token)  # saving without translations keeps them
    public = call("GET", f"/public/{slug}")
    item = next(i for i in public["menu"] if i["id"] == soup["id"])
    check(item["name"] == "Soup" and item["translations"] == {"de": {"name": "Suppe"}, "zh-Hans": {"name": "汤"}}
          and public["menu_languages"]["extra"] == ["de", "zh-Hans"] and public["menu_languages"]["categories"]["de"]["Starters"] == "Vorspeisen",
          "guests get the translations")
    order = call("POST", f"/public/{slug}/orders", {"items": [soup["id"]], "fulfillment": "takeaway"})
    check(call("GET", f"/public/{slug}/orders/{order['token']}")["items"][0]["name"] == "Soup", "the kitchen sees the menu's own language")


def waitlist(token, manager_token, slug):
    """Walk-in guests: joining from the door, their place in line, staff calling and seating them."""
    check(call("GET", f"/public/{slug}/waitlist") == {"enabled": False, "waiting": 0}, "no waitlist at first")
    call("POST", f"/public/{slug}/waitlist", {"guest_name": "Ann", "party_size": 2}, expect=400)
    me = call("GET", "/me", token=token)
    call("PUT", "/me", {"name": me["name"], "tables_count": me["tables_count"], "waitlist_enabled": True}, token=token)
    check(call("GET", f"/public/{slug}")["waitlist_enabled"] is True, "waitlist on")
    first = call("POST", f"/public/{slug}/waitlist", {"guest_name": "Ann", "party_size": 2, "contact": "ann@example.com"})
    second = call("POST", f"/public/{slug}/waitlist", {"guest_name": "Ben", "party_size": 4})
    call("POST", f"/public/{slug}/waitlist", {"guest_name": " ", "party_size": 2}, expect=400)
    call("POST", f"/public/{slug}/waitlist", {"guest_name": "Zero", "party_size": 0}, expect=400)
    place = call("GET", f"/public/{slug}/waitlist/{second['token']}")
    check(place["status"] == "waiting" and place["ahead"] == 1 and place["party_size"] == 4 and "contact" not in place and "owner_id" not in place, "place in line")
    check(call("GET", f"/public/{slug}/waitlist")["waiting"] == 2, "guests see how many are waiting")
    board = call("GET", "/waitlist", token=manager_token)
    check([e["guest_name"] for e in board["active"]] == ["Ann", "Ben"] and "public_token" not in board["active"][0], "staff see the line")
    ann = board["active"][0]["id"]
    call("PUT", f"/waitlist/{ann}", {"status": "called", "table_number": 99}, token=manager_token, expect=404)
    call("PUT", f"/waitlist/{ann}", {"status": "gone"}, token=manager_token, expect=400)
    call("PUT", f"/waitlist/{ann}", {"status": "called", "table_number": 3}, token=manager_token)
    place = call("GET", f"/public/{slug}/waitlist/{first['token']}")
    check(place["status"] == "called" and place["table_number"] == 3 and place["called_at"], "the guest is told their table is ready")
    check(call("GET", f"/public/{slug}/waitlist/{second['token']}")["ahead"] == 0, "next in line")
    call("POST", f"/public/{slug}/waitlist/{second['token']}/leave")
    call("POST", f"/public/{slug}/waitlist/{second['token']}/leave", expect=400)
    call("PUT", f"/waitlist/{ann}", {"status": "seated"}, token=manager_token)
    call("POST", "/waitlist", {"guest_name": "Walk-in", "party_size": 3}, token=manager_token)
    board = call("GET", "/waitlist", token=manager_token)
    check([e["guest_name"] for e in board["active"]] == ["Walk-in"] and {e["status"] for e in board["done"]} == {"seated", "left"}, "seated and gone")
    call("GET", f"/public/{slug}/waitlist/not-a-real-token", expect=404)


def split_bill(manager_token, menu):
    """A table's bill split at the checkout: one guest's own items, an equal share, then the rest, all in cash; the day's takings."""
    soup, cake, steak = (next(i for i in menu if i["name"] == name) for name in ("Soup", "Cake", "Steak"))
    before = call("GET", "/reports/day", token=manager_token)
    first = call("POST", "/orders", {"table_number": 2, "items": [soup["id"], soup["id"], steak["id"]]}, token=manager_token)
    second = call("POST", "/orders", {"table_number": 2, "items": [cake["id"]]}, token=manager_token)
    owed = first["total"] + second["total"]
    bill = call("GET", "/checkout/bill?table=2", token=manager_token)
    check(bill["total"] == owed and bill["paid"] == 0 and bill["by_item"], "the bill before splitting")

    def confirm(payment):
        paid = call("POST", f"/terminal-payments/{payment['id']}/cash", {"password": "manager-pass-1"}, token=manager_token)
        check(paid["status"] == "paid", "a share paid in cash")
        return paid

    # One guest pays for their own soup and the cake.
    mine = [{"name": "Soup", "price": soup["price"], "count": 1}, {"name": "Cake", "price": cake["price"], "count": 1}]
    started = call("POST", "/terminal-payments", {"method": "cash", "table_number": 2, "items": mine}, token=manager_token)
    check(started["amount"] == soup["price"] + cake["price"] and started["split"] == {"items": [[first["id"], 0], [second["id"], 0]]}, "paying for one's own items")
    call("POST", "/terminal-payments", {"method": "cash", "table_number": 2, "people": 2}, token=manager_token, expect=409)
    paid = confirm(started)
    receipt = call("GET", f"/receipts/{paid['receipt_token']}")
    check(receipt["split"] == "items" and receipt["amount"] == soup["price"] + cake["price"]
          and sorted(line["name"] for line in receipt["lines"]) == ["Cake", "Soup"], "the receipt lists the guest's items")
    left = owed - soup["price"] - cake["price"]
    bill = call("GET", "/checkout/bill?table=2", token=manager_token)
    check(bill["total"] == left and bill["paid"] == soup["price"] and bill["by_item"]
          and next(line for line in bill["lines"] if line["name"] == "Soup")["paid"] == 1, "items marked paid, the cake's order paid off")
    check(next(t for t in call("GET", "/tables", token=manager_token) if t["table_number"] == 2)["unpaid_total"] == left, "the table shows what is left")
    call("POST", "/terminal-payments", {"method": "cash", "table_number": 2, "items": [{"name": "Soup", "price": soup["price"], "count": 2}]},
         token=manager_token, expect=400)
    call("POST", "/terminal-payments", {"method": "cash", "table_number": 2, "people": 99}, token=manager_token, expect=400)

    # The other two share the rest equally.
    share = (left + 1) // 2
    started = call("POST", "/terminal-payments", {"method": "cash", "table_number": 2, "people": 2}, token=manager_token)
    check(started["amount"] == share, "an equal share")
    paid = confirm(started)
    receipt = call("GET", f"/receipts/{paid['receipt_token']}")
    check(receipt["split"] == "equal" and receipt["amount"] == share and receipt["bill_total"] == first["total"], "the receipt shows the share of the bill")
    bill = call("GET", "/checkout/bill?table=2", token=manager_token)
    check(bill["total"] == left - share and not bill["by_item"], "after an equal share, no more paying by item")
    call("POST", "/terminal-payments", {"method": "cash", "table_number": 2, "items": [{"name": "Steak", "price": steak["price"], "count": 1}]},
         token=manager_token, expect=400)

    # The last guest pays the rest.
    started = call("POST", "/terminal-payments", {"method": "cash", "table_number": 2}, token=manager_token)
    check(started["amount"] == left - share and started["split"] is None, "paying the rest")
    confirm(started)
    check(call("GET", "/checkout/bill?table=2", token=manager_token)["lines"] == [], "the bill is paid")
    orders = {o["id"]: o for o in call("GET", "/orders", token=manager_token)}
    check(all(orders[o["id"]]["payment_status"] == "paid" and orders[o["id"]]["payment_method"] == "cash" for o in (first, second)), "orders paid in cash")

    # The end of the day: every share counts as cash taken today.
    after = call("GET", "/reports/day", token=manager_token)
    cash = lambda report: next((t for t in report["takings"] if t["method"] == "cash"), {"amount": 0, "payments": 0})
    check(after["expected_cash"] - before["expected_cash"] == owed and cash(after)["payments"] - cash(before)["payments"] == 3
          and after["takings_total"] - before["takings_total"] == owed and after["close"] is None, "the day's cash takings")
    call("POST", "/reports/day/close", {"note": "no count"}, token=manager_token, expect=400)
    call("GET", "/reports/day?date=2999-01-01", token=manager_token, expect=400)
    closed = call("POST", "/reports/day/close", {"counted_cash": after["expected_cash"] - 500, "note": "Paid out for milk"}, token=manager_token)
    check(closed["close"]["difference"] == -500 and closed["close"]["closed_by"] == "Mia" and closed["close"]["note"] == "Paid out for milk", "the day closed with a cash count")
    closed = call("POST", "/reports/day/close", {"counted_cash": after["expected_cash"]}, token=manager_token)
    check(closed["close"]["difference"] == 0 and closed["close"]["note"] is None, "counting again replaces the count")
    call("POST", "/reports/day/print", {}, token=manager_token, expect=400)  # no receipt printer yet

    # Who had what: three guests share a steak, the first also had a soup; each pays their own.
    order = call("POST", "/orders", {"table_number": 2, "items": [steak["id"], soup["id"]]}, token=manager_token)
    third = lambda owed, guests: (owed + guests - 1) // guests
    parts = []
    for picks in ([{"name": "Steak", "price": steak["price"], "of": 3}, {"name": "Soup", "price": soup["price"], "count": 1, "of": 1}],
                  [{"name": "Steak", "price": steak["price"], "of": 3}], [{"name": "Steak", "price": steak["price"], "of": 3}]):
        started = call("POST", "/terminal-payments", {"method": "cash", "table_number": 2, "shares": picks}, token=manager_token)
        parts.append(started["amount"])
        receipt = call("GET", f"/receipts/{confirm(started)['receipt_token']}")
        check(receipt["split"] == "items" and any(line["name"] == "Steak (1/3)" for line in receipt["lines"]), "the receipt shows a third of the steak")
        bill = call("GET", "/checkout/bill?table=2", token=manager_token)
        check(bill["lines"] == [] or bill["by_item"], "still split by item")
        steak_line = next((line for line in bill["lines"] if line["name"] == "Steak"), None)
        if steak_line and steak_line["paid"] < steak_line["count"]:
            paid_so_far = sum(parts) - soup["price"]
            check(steak_line["shared"] == [{"of": 3, "left": 3 - len(parts), "owed": steak["price"] - paid_so_far}],
                  f"the bill shows what is left of the shared steak: {steak_line}")
    first_third = third(steak["price"], 3)
    second_third = third(steak["price"] - first_third, 2)
    check(parts == [first_third + soup["price"], second_third, steak["price"] - first_third - second_third] and sum(parts) == order["total"], "each pays their part of the steak")
    check(call("GET", "/checkout/bill?table=2", token=manager_token)["lines"] == [], "the shared bill is paid")
    call("POST", "/terminal-payments", {"method": "cash", "table_number": 2, "shares": [{"name": "Steak", "price": steak["price"], "of": 3}], "people": 2},
         token=manager_token, expect=400)


def kiosk(token, manager_token, menu):
    """The self-order kiosk and self-checkout: settings, orders with the day's number, paying at the kiosk or the
    counter, the number printed, and barcodes."""
    soup = next(i for i in menu if i["name"] == "Soup")
    cake = next(i for i in menu if i["name"] == "Cake")
    order = {"items": [soup["id"], soup["id"]], "fulfillment": "eat_in", "pay": "counter"}
    call("POST", "/kiosk/orders", order, token=manager_token, expect=403)  # the add-on starts off
    call("PUT", "/addons/kiosk", {"on": True}, token=token)
    check(call("GET", "/kiosk", token=manager_token) == {"card": True, "qr": True, "counter": True, "print": True, "eat_in": True, "takeaway": True},
          "the kiosk offers everything at first")
    call("PUT", "/kiosk", {"takeaway": False}, token=manager_token)
    call("PUT", "/kiosk", {"card": False, "qr": False, "counter": False}, token=manager_token, expect=400)
    call("PUT", "/kiosk", {"eat_in": False}, token=manager_token, expect=400)

    # Paying at the counter: straight to the kitchen, unpaid, with the day's next number
    first = call("POST", "/kiosk/orders", {**order, "request_id": "kiosk-smoke-1"}, token=manager_token)
    check(first["status"] == "new" and first["number"] >= 1, "a kiosk order paid at the counter goes to the kitchen")
    again = call("POST", "/kiosk/orders", {**order, "request_id": "kiosk-smoke-1"}, token=manager_token)
    check(again["id"] == first["id"] and again["number"] == first["number"] and again["repeated"], "an order sent twice is placed once")
    call("POST", "/kiosk/orders", {**order, "fulfillment": "takeaway"}, token=manager_token, expect=400)
    listed = next(o for o in call("GET", "/orders?active=true", token=manager_token) if o["id"] == first["id"])
    check(listed["source"] == "kiosk" and listed["daily_number"] == first["number"] and listed["payment_status"] == "unpaid", "the kitchen sees the kiosk and the number")

    # Paying at the kiosk: the kitchen sees it once paid (cash confirmed by staff stands in for a card here)
    now = call("POST", "/kiosk/orders", {"items": [cake["id"]], "fulfillment": "eat_in", "pay": "now"}, token=manager_token)
    check(now["status"] == "awaiting_payment" and now["number"] == first["number"] + 1, "an order paid at the kiosk waits, with the next number")
    check(all(o["id"] != now["id"] for o in call("GET", "/orders?active=true", token=manager_token)), "the kitchen does not see it yet")
    started = call("POST", "/terminal-payments", {"method": "cash", "order_id": now["id"]}, token=manager_token)
    call("POST", f"/terminal-payments/{started['id']}/cash", {"password": "manager-pass-1"}, token=manager_token)
    paid = next(o for o in call("GET", "/orders?active=true", token=manager_token) if o["id"] == now["id"])
    check(paid["status"] == "new" and paid["payment_status"] == "paid", "paid, it goes to the kitchen")
    # Given up before paying, or paid at the counter after all
    dropped = call("POST", "/kiosk/orders", {"items": [cake["id"]], "fulfillment": "eat_in", "pay": "now"}, token=manager_token)
    check(call("POST", f"/kiosk/orders/{dropped['id']}/cancel", token=manager_token)["status"] == "cancelled", "an unpaid kiosk order is dropped")
    call("POST", f"/kiosk/orders/{dropped['id']}/counter", token=manager_token, expect=400)
    later = call("POST", "/kiosk/orders", {"items": [cake["id"]], "fulfillment": "eat_in", "pay": "now"}, token=manager_token)
    check(call("POST", f"/kiosk/orders/{later['id']}/counter", token=manager_token)["status"] == "new", "paying at the counter after all")
    call("POST", f"/kiosk/orders/{first['id']}/cancel", token=manager_token)
    check(next(o for o in call("GET", "/orders", token=manager_token) if o["id"] == first["id"])["status"] == "new", "a placed order is not dropped")

    # The number on the receipt printer
    call("POST", f"/kiosk/orders/{first['id']}/print", token=manager_token, expect=400)  # no printer yet
    printer, listener, printed = printer_listener()
    call("PUT", "/checkout", {"receipt_printer": f"127.0.0.1:{printer.getsockname()[1]}"}, token=manager_token)
    call("POST", f"/kiosk/orders/{first['id']}/print", token=manager_token)
    listener.join(10)
    printer.close()
    check(printed and b"Your number" in printed[0] and str(first["number"]).encode() in printed[0] and b"Please pay at the counter." in printed[0], "the number printed")
    call("PUT", "/checkout", {"receipt_printer": ""}, token=manager_token)

    # Barcodes for the self-checkout: one dish each, scanned goods are handed over already
    call("PUT", f"/menu/{soup['id']}", {"name": "Soup", "price": soup["price"], "category": soup["category"], "barcode": "4006381333931"}, token=token)
    call("PUT", f"/menu/{cake['id']}", {"name": "Cake", "price": cake["price"], "category": cake["category"], "barcode": "4006381333931"}, token=token, expect=400)
    call("PUT", f"/menu/{cake['id']}", {"name": "Cake", "price": cake["price"], "category": cake["category"], "barcode": "has space"}, token=token, expect=400)
    check(next(i for i in call("GET", "/menu", token=manager_token) if i["id"] == soup["id"])["barcode"] == "4006381333931", "the barcode is saved")
    call("PUT", f"/menu/{soup['id']}", {"name": "Soup", "price": soup["price"], "category": soup["category"]}, token=token)
    check(next(i for i in call("GET", "/menu", token=token) if i["id"] == soup["id"])["barcode"] == "4006381333931", "leaving the barcode out keeps it")
    scanned = call("POST", "/kiosk/orders", {"items": [soup["id"]], "scan": True, "pay": "counter"}, token=manager_token)
    check(scanned["status"] == "ready" and scanned["number"] > now["number"], "self-checkout goods wait at the counter, with a number")
    call("PUT", f"/orders/{scanned['id']}/payment", {"payment_status": "paid", "payment_method": "cash"}, token=manager_token)
    check(any(o["id"] == scanned["id"] for o in call("GET", "/orders?status=completed", token=manager_token)), "paid at the counter, they are done")
    call("PUT", f"/menu/{soup['id']}", {"name": "Soup", "price": soup["price"], "category": soup["category"], "barcode": ""}, token=token)
    check(next(i for i in call("GET", "/menu", token=token) if i["id"] == soup["id"])["barcode"] is None, "the barcode is removed")
    call("PUT", "/kiosk", {"takeaway": True}, token=manager_token)
    call("PUT", "/addons/kiosk", {"on": False}, token=token)


def included_tax(amount, rate):
    """The tax included in a price, as checkout.rs rounds it."""
    return (amount * rate * 2 + 10000 + rate) // (2 * (10000 + rate)) if rate > 0 else 0


def printer_listener():
    """A stand-in network printer: returns the socket, its address and the list that receives what is printed."""
    printer = socket.socket()
    printer.bind(("127.0.0.1", 0))
    printer.listen(1)
    printed = []

    def receive():
        connection, _ = printer.accept()
        with connection:
            data = b""
            while chunk := connection.recv(4096):
                data += chunk
            printed.append(data)
    listener = threading.Thread(target=receive, daemon=True)
    listener.start()
    return printer, listener, printed


def small_business(token, manager_token, menu):
    """Free tools for a small restaurant: tax and tips, bank transfer codes, kitchen tickets, the bookings calendar,
    the email account and cloud copies of backups."""
    soup = next(i for i in menu if i["name"] == "Soup")
    me = call("GET", "/me", token=token)

    # Tax included in prices, and tips
    call("PUT", "/me", {"name": me["name"], "tables_count": me["tables_count"], "tax_rate": 9000}, token=token, expect=400)
    call("PUT", "/me", {"name": me["name"], "tables_count": me["tables_count"], "tax_rate": 1900, "tax_label": "VAT", "tips_enabled": True}, token=token)
    me = call("GET", "/me", token=token)
    check(me["tax_rate"] == 1900 and me["tax_label"] == "VAT" and me["tips_enabled"] is True, "tax and tips saved")
    check(call("GET", "/checkout", token=manager_token)["tips_enabled"] is True, "the checkout screen offers tips")

    # Bank transfer codes for the restaurant's own account: no provider, staff confirm them
    settings = call("GET", "/checkout", token=manager_token)
    check(settings["bank_scheme"] == "epc" and settings["bank"] is None and "bank:epc" not in [m["id"] for m in settings["methods"]], "no bank code before the details")
    call("PUT", "/checkout", {"bank": {"name": "Smoke Test Bistro", "iban": "DE89 3704 0044 0532 0130 01"}}, token=manager_token, expect=400)
    settings = call("PUT", "/checkout", {"bank": {"name": "Smoke Test Bistro", "iban": "de89 3704 0044 0532 0130 00"}}, token=manager_token)
    check(settings["bank"]["iban"] == "DE89370400440532013000" and "bank:epc" in [m["id"] for m in settings["methods"]], "bank details checked and saved")
    before = call("GET", "/reports/day", token=manager_token)
    order = call("POST", "/orders", {"table_number": 3, "items": [soup["id"], soup["id"]]}, token=manager_token)
    call("POST", "/terminal-payments", {"method": "bank:epc", "order_id": order["id"], "tip": order["total"] + 1}, token=manager_token, expect=400)
    started = call("POST", "/terminal-payments", {"method": "bank:epc", "order_id": order["id"], "tip": 100}, token=manager_token)
    amount = order["total"] + 100
    check(started["status"] == "pending" and started["amount"] == amount and started["tip"] == 100
          and started["qr"].startswith("BCD\n002\n1\nSCT\n") and "\nDE89370400440532013000\n" in started["qr"]
          and f"\nEUR{amount // 100}.{amount % 100:02d}\n" in started["qr"] and f"TM{started['id']}" in started["qr"], "a SEPA transfer code with the amount and a reference")
    check(call("GET", f"/terminal-payments/{started['id']}", token=manager_token)["status"] == "pending", "the transfer waits for staff")
    call("POST", f"/terminal-payments/{started['id']}/cash", {"password": "wrong"}, token=manager_token, expect=400)
    paid = call("POST", f"/terminal-payments/{started['id']}/cash", {"password": "manager-pass-1"}, token=manager_token)
    check(paid["status"] == "paid" and next(o for o in call("GET", "/orders", token=token) if o["id"] == order["id"])["payment_method"] == "transfer", "transfer confirmed by staff")
    receipt = call("GET", f"/receipts/{paid['receipt_token']}")
    check(receipt["amount"] == amount and receipt["tip"] == 100 and receipt["method"] == "Bank transfer"
          and receipt["tax"] == {"label": "VAT", "rate": 1900, "amount": included_tax(order["total"], 1900), "added": False}, "the receipt shows the tip and the VAT included")
    after = call("GET", "/reports/day", token=manager_token)
    transfer = next((t for t in after["takings"] if t["method"] == "transfer"), None)
    check(transfer and transfer["amount"] == amount and transfer["label"] == "Bank transfer" and after["tips"] - before["tips"] == 100
          and after["tax"]["label"] == "VAT" and after["tax"]["amount"] - before["tax"]["amount"] == included_tax(order["total"], 1900), "the day's bank transfers, tips and tax")
    # The printed bill carries a transfer code for what is left at the table
    order = call("POST", "/orders", {"table_number": 3, "items": [soup["id"]]}, token=manager_token)
    bill = call("GET", "/checkout/bill?table=3", token=manager_token)
    check(bill["total"] == order["total"] and bill["restaurant"] == me["name"] and bill["bank_reference"] == f"TB{order['id']}"
          and bill["bank_code"].startswith("BCD\n002\n1\nSCT\n") and "\nDE89370400440532013000\n" in bill["bank_code"]
          and f"\nEUR{order['total'] // 100}.{order['total'] % 100:02d}\n" in bill["bank_code"] and f"TB{order['id']} Table 3" in bill["bank_code"]
          and bill["tax"] == {"label": "VAT", "rate": 1900, "amount": included_tax(order["total"], 1900), "added": False}, "the bill's bank transfer code")
    call("POST", "/checkout/bill/print?table=3", {}, token=manager_token, expect=400)
    call("POST", "/tables/3/settle", {"payment_method": "wire"}, token=manager_token, expect=400)
    check(call("POST", "/tables/3/settle", {"payment_method": "transfer"}, token=manager_token)["orders_paid"] == 1
          and next(o for o in call("GET", "/orders", token=token) if o["id"] == order["id"])["payment_method"] == "transfer", "table settled by bank transfer")
    settings = call("PUT", "/checkout", {"bank": {}}, token=manager_token)
    check(settings["bank"] is None and "bank:epc" not in [m["id"] for m in settings["methods"]], "bank details removed")
    order = call("POST", "/orders", {"table_number": 3, "items": [soup["id"]]}, token=manager_token)
    check(call("GET", "/checkout/bill?table=3", token=manager_token)["bank_code"] is None, "no transfer code without bank details")
    call("POST", "/tables/3/settle", {"payment_method": "cash"}, token=manager_token)

    # Dong: VietQR codes in whole dong; cash and bank codes only
    call("PUT", "/me", {"name": me["name"], "tables_count": me["tables_count"], "currency": "VND"}, token=token)
    call("PUT", "/checkout", {"bank": {"bank": "9704", "account": "0071001234567"}}, token=manager_token, expect=400)
    settings = call("PUT", "/checkout", {"bank": {"bank": "970436", "account": "0071 0012 34567"}}, token=manager_token)
    ids = [m["id"] for m in settings["methods"]]
    check(settings["bank_scheme"] == "vietqr" and ids == ["bank:vietqr", "cash"], "VietQR and cash in dong")
    order = call("POST", "/orders", {"table_number": 3, "items": [soup["id"]]}, token=manager_token)
    code = call("GET", "/checkout/bill?table=3", token=manager_token)["bank_code"]
    dong = str((order["total"] + 50) // 100)
    check(order["currency"] == "VND" and code.startswith("000201010212") and "0006970436" in code and f"54{len(dong):02d}{dong}5802VN" in code, "a VietQR code for the bill")
    call("POST", "/tables/3/settle", {"payment_method": "other"}, token=manager_token)
    call("PUT", "/checkout", {"bank": {}}, token=manager_token)
    call("PUT", "/me", {"name": me["name"], "tables_count": me["tables_count"], "currency": "EUR"}, token=token)

    # Tax added on top of menu prices, as sales tax in the United States
    call("PUT", "/me", {"name": me["name"], "tables_count": me["tables_count"], "tax_rate": 888, "tax_label": "Sales tax", "tax_added": True}, token=token)
    check(call("GET", "/me", token=token)["tax_added"] is True, "tax added on top saved")
    added = (soup["price"] * 888 + 5000) // 10000
    order = call("POST", "/orders", {"items": [soup["id"], soup["id"]], "fulfillment": "takeaway"}, token=manager_token)
    check(order["total"] == 2 * (soup["price"] + added), "the order total includes the tax added on top")
    started = call("POST", "/terminal-payments", {"method": "cash", "order_id": order["id"]}, token=manager_token)
    check(started["amount"] == order["total"], "the bill includes the tax")
    paid = call("POST", f"/terminal-payments/{started['id']}/cash", {"password": "manager-pass-1"}, token=manager_token)
    receipt = call("GET", f"/receipts/{paid['receipt_token']}")
    check(receipt["tax"] == {"label": "Sales tax", "rate": 888, "amount": 2 * added, "added": True}
          and receipt["lines"][0]["net"] == soup["price"] and receipt["lines"][0]["price"] == soup["price"] + added, "the receipt shows menu prices and the tax added")
    call("PUT", "/me", {"name": me["name"], "tables_count": me["tables_count"], "tax_rate": 0, "tax_label": "", "tips_enabled": False, "tax_added": False}, token=token)

    # The setup checklist is kept with the restaurant: counted from its data, or marked by hand
    setup = call("GET", "/setup", token=token)
    check(setup["dishes"] > 0 and setup["orders"] > 0 and "qr" not in setup["marked"] and "backup" in setup["marked"], f"setup progress counted: {setup}")
    call("PUT", "/setup", {"step": "nonsense"}, token=manager_token, expect=400)
    check("qr" in call("PUT", "/setup", {"step": "qr"}, token=manager_token)["marked"], "a step marked done")
    check("qr" not in call("PUT", "/setup", {"step": "qr", "done": False}, token=manager_token)["marked"], "a step marked not done")

    # A bill paid twice shows on the dashboard until a manager marks it refunded
    check(call("GET", "/payments/attention", token=token) == [], "no payments to refund yet")
    order = call("POST", "/orders", {"items": [soup["id"]], "fulfillment": "takeaway"}, token=manager_token)
    second = call("POST", "/terminal-payments", {"method": "bank:epc", "order_id": order["id"]}, token=manager_token)
    call("POST", "/terminal-payments", {"method": "cash", "order_id": order["id"]}, token=manager_token, expect=409)  # one at a time
    # Meanwhile someone marks the order paid by hand, then the guest's transfer arrives too.
    call("PUT", f"/orders/{order['id']}/payment", {"payment_status": "paid", "payment_method": "cash"}, token=manager_token)
    call("POST", f"/terminal-payments/{second['id']}/cash", {"password": "manager-pass-1"}, token=manager_token)
    attention = call("GET", "/payments/attention", token=manager_token)
    check(len(attention) == 1 and attention[0]["id"] == second["id"] and attention[0]["reason"] == "paid_twice"
          and attention[0]["refund"] == order["total"] and attention[0]["order_id"] == order["id"], f"the second payment needs a refund: {attention}")
    call("POST", f"/payments/attention/{second['id']}/resolve", {}, token=manager_token)
    call("POST", f"/payments/attention/{second['id']}/resolve", {}, token=manager_token, expect=404)
    check(call("GET", "/payments/attention", token=token) == [], "a refunded payment leaves the list")

    # Kitchen tickets on a network printer, printed when the kitchen accepts an order
    printer, listener, printed = printer_listener()
    call("PUT", "/checkout", {"kitchen_printer": "printer/../x"}, token=manager_token, expect=400)
    settings = call("PUT", "/checkout", {"kitchen_printer": f"127.0.0.1:{printer.getsockname()[1]}"}, token=manager_token)
    check(settings["kitchen_printer"].startswith("127.0.0.1:"), "kitchen printer saved")
    order = call("POST", "/orders", {"table_number": 1, "items": [soup["id"], soup["id"]], "note": "No onions, please"}, token=manager_token)
    call("PUT", f"/orders/{order['id']}", {"status": "accepted"}, token=manager_token)
    listener.join(10)
    printer.close()
    check(printed and b"Table 1" in printed[0] and b"2 x Soup" in printed[0] and b"NOTE: No onions, please" in printed[0]
          and printed[0].endswith(b"\x1dVB\x00"), "kitchen ticket printed")
    call("PUT", "/checkout", {"kitchen_printer": ""}, token=manager_token)
    call("POST", f"/orders/{order['id']}/ticket", token=manager_token, expect=400)  # no printer now
    call("PUT", f"/orders/{order['id']}", {"status": "cancelled"}, token=manager_token)

    # The bookings calendar: a private address for Google Calendar, Apple Calendar or Outlook
    when = (dt.datetime.now(dt.timezone.utc) + dt.timedelta(days=3)).replace(hour=18, minute=0, second=0, microsecond=0)
    call("POST", "/reservations", {"guest_name": "Calendar, Ann", "contact": "ann@example.com", "party_size": 2,
                                   "starts_at": when.strftime("%Y-%m-%dT%H:%M:%SZ")}, token=manager_token)
    link = call("GET", "/reservations/calendar", token=manager_token)
    check(link["url"].endswith(".ics") and call("GET", "/reservations/calendar", token=manager_token)["url"] == link["url"], "the calendar address stays the same")
    path = link["url"].split("/api", 1)[1]
    calendar = call("GET", path, raw=True).decode()
    check(calendar.startswith("BEGIN:VCALENDAR\r\n") and calendar.endswith("END:VCALENDAR\r\n") and "SUMMARY:2 · Calendar\\, Ann" in calendar
          and f"DTSTART:{when.strftime('%Y%m%dT%H%M%SZ')}" in calendar and "STATUS:CONFIRMED" in calendar, "the booking is in the calendar")
    renewed = call("POST", "/reservations/calendar", {}, token=manager_token)
    check(renewed["url"] != link["url"], "a new calendar address")
    call("GET", path, expect=404)
    call("GET", path.replace(".ics", "x.ics"), expect=404)

    # Booking sites, against the stand-ins of fake_services.py (SERVICES_STAND_IN is their address)
    sites = os.environ.get("SERVICES_STAND_IN")
    slug = call("GET", "/me", token=token)["slug"]
    if sites:
        def site(method, path, body=None):
            request = urllib.request.Request(sites + path, data=json.dumps(body or {}).encode() if method == "POST" else None,
                                             method=method, headers={"Content-Type": "application/json"})
            with urllib.request.urlopen(request, timeout=10) as response:
                return json.loads(response.read())

        def bookings_from(service):
            return [r for r in call("GET", "/reservations", token=manager_token) if r.get("external_service") == service]

        soon = (dt.datetime.now(dt.timezone.utc) + dt.timedelta(days=4)).replace(hour=19, minute=0, second=0, microsecond=0)
        fork_id = site("POST", "/_test/thefork/bookings", {"mealDate": soon.strftime("%Y-%m-%dT%H:%M:%SZ"), "partySize": 4, "customerNote": "Window please",
                                                             "customer": {"firstName": "Lena", "lastName": "Fork", "phone": "+49 30 1234"}})["id"]
        call("PUT", "/addons/thefork/connect", {"restaurant_uuid": "rest-uuid-1", "client_id": "fork-client", "client_secret": "wrong"}, token=manager_token, expect=400)
        call("PUT", "/addons/thefork/connect", {"restaurant_uuid": "rest-uuid-1", "client_id": "fork-client"}, token=manager_token, expect=400)
        connected = {a["id"]: a for a in call("PUT", "/addons/thefork/connect",
                                              {"restaurant_uuid": "rest-uuid-1", "client_id": "fork-client", "client_secret": "fork-secret"}, token=manager_token)["addons"]}
        fork = connected["thefork"]
        check(fork["on"] and fork["service"]["connected"] and not fork["service"]["problem"], "TheFork connects with its keys")
        check(all(f["value"] is None for f in fork["service"]["fields"] if f["secret"]), "the secret is never sent back")
        found = bookings_from("thefork")
        check(len(found) == 1 and found[0]["guest_name"] == "Lena Fork" and found[0]["party_size"] == 4 and found[0]["contact"] == "+49 30 1234"
              and found[0]["status"] == "confirmed" and found[0]["note"] == "Window please", "TheFork's booking arrives when it is connected")
        check(call("POST", "/addons/thefork/sync", {}, token=manager_token)["changed"] == 0 and len(bookings_from("thefork")) == 1, "a booking arrives once")
        site("POST", f"/_test/thefork/bookings/{fork_id}", {"partySize": 5})
        check(call("POST", "/addons/thefork/sync", {}, token=manager_token)["changed"] == 1 and bookings_from("thefork")[0]["party_size"] == 5, "changes on TheFork follow")
        call("PUT", f"/reservations/{found[0]['id']}", {"status": "seated"}, token=manager_token)
        call("POST", "/addons/thefork/sync", {}, token=manager_token)
        check(bookings_from("thefork")[0]["status"] == "seated", "a seated table stays seated")
        call("PUT", f"/reservations/{found[0]['id']}", {"status": "cancelled"}, token=manager_token)
        for _ in range(20):
            if site("GET", f"/_test/thefork/bookings/{fork_id}")["status"] == "CANCELED":
                break
            time.sleep(0.25)
        check(site("GET", f"/_test/thefork/bookings/{fork_id}")["status"] == "CANCELED", "cancelling here cancels on TheFork")

        site("POST", "/_test/opentable/bookings", {"scheduled_time_utc": soon.strftime("%Y-%m-%dT%H:%M:%SZ"), "party_size": 2, "guest_request": "Birthday",
                                                    "guest": {"first_name": "Omar", "last_name": "Table", "email": "omar@example.com"}})
        call("PUT", "/addons/opentable/connect", {"rid": "1", "client_id": "ot-client", "client_secret": "ot-secret"}, token=manager_token, expect=400)
        call("PUT", "/addons/opentable/connect", {"rid": "4242", "client_id": "ot-client", "client_secret": "ot-secret"}, token=manager_token)
        found = bookings_from("opentable")
        check(len(found) == 1 and found[0]["guest_name"] == "Omar Table" and found[0]["contact"] == "omar@example.com" and found[0]["party_size"] == 2,
              "OpenTable's booking arrives with the guest's details")

        site("POST", "/_test/collins/bookings", {"date": soon.strftime("%Y-%m-%d"), "time": "20:00", "num_people": 6, "first_name": "Cleo",
                                                  "last_name": "Collins", "phone": "+44 20 7946", "status": "new"})
        call("PUT", "/addons/collins/connect", {"venue_id": "venue-1", "user_id": "col-user", "api_key": "col-key"}, token=manager_token)
        found = bookings_from("collins")
        check(len(found) == 1 and found[0]["status"] == "pending" and found[0]["party_size"] == 6, "Collins's new booking waits for confirmation")
        page = {a["id"]: a for a in call("DELETE", "/addons/collins/connect", token=manager_token)["addons"]}
        check(not page["collins"]["on"] and len(bookings_from("collins")) == 1, "disconnecting keeps the bookings")
        call("POST", "/addons/collins/sync", {}, token=manager_token, expect=400)
        call("DELETE", "/addons/thefork/connect", token=manager_token)
        call("DELETE", "/addons/opentable/connect", token=manager_token)

        # Delivery apps: orders straight to the kitchen, paid in the app; the app hears what the kitchen does
        def orders_from(service):
            return [o for o in call("GET", "/orders", token=manager_token) if o.get("source") == service]

        mp_id = site("POST", "/_test/mergeport/orders", {
            "orderId": "W-981", "orderReference": "4821", "providerName": "Wolt", "notes": "No onions",
            "items": [{"orderItemId": "a", "orderItemName": "Margherita", "quantity": 2, "rowTotal": {"value": 1900, "currency": "EUR"}},
                      {"orderItemId": "b", "orderItemName": "Extra cheese", "parentId": "a", "quantity": 2, "rowTotal": {"value": 0, "currency": "EUR"}},
                      {"orderItemId": "c", "orderItemName": "Cola", "quantity": 1, "singlePrice": {"value": 300, "currency": "EUR"}}],
            "deliveryInfo": {"firstName": "Mia", "lastName": "Wolt", "phone": "+49 151 000", "street": "Hauptstr.", "number": "5", "zip": "10115", "city": "Berlin"}})["id"]
        call("PUT", "/addons/mergeport/connect", {"api_key": "wrong"}, token=manager_token, expect=400)
        call("PUT", "/addons/mergeport/connect", {"api_key": "mp-key"}, token=manager_token)
        found = orders_from("mergeport")
        check(len(found) == 1 and found[0]["total"] == 2200 and found[0]["fulfillment"] == "delivery" and found[0]["payment_status"] == "paid"
              and found[0]["payment_method"] == "delivery_app" and "Wolt #4821" in found[0]["note"] and found[0]["delivery_address"] == "Hauptstr. 5 10115 Berlin"
              and [i["name"] for i in found[0]["items"]].count("Margherita (Extra cheese)") == 2, "the Wolt order is in the kitchen, paid in the app")
        call("POST", "/addons/mergeport/sync", {}, token=manager_token)
        check(len(orders_from("mergeport")) == 1, "an order arrives once")
        call("PUT", f"/orders/{found[0]['id']}", {"status": "accepted"}, token=manager_token)
        for _ in range(20):
            if site("GET", f"/_test/mergeport/orders/{mp_id}")["status"] == "acceptedByPOS":
                break
            time.sleep(0.25)
        check(site("GET", f"/_test/mergeport/orders/{mp_id}")["status"] == "acceptedByPOS", "accepting it tells Mergeport")
        site("POST", f"/_test/mergeport/orders/{mp_id}/cancel")
        call("POST", "/addons/mergeport/sync", {}, token=manager_token)
        check(orders_from("mergeport")[0]["status"] == "cancelled", "the app's cancellation reaches the kitchen")
        call("DELETE", "/addons/mergeport/connect", token=manager_token)

        food_id = site("POST", "/_test/ifood/orders", {"displayId": "7731", "orderType": "TAKEOUT", "customer": {"name": "João", "phone": {"number": "0800 123"}},
                                                        "items": [{"name": "Açaí", "quantity": 2, "unitPrice": 12.5, "totalPrice": 25.0, "observations": "sem granola"}]})["id"]
        call("PUT", "/addons/ifood/connect", {"merchant_id": "merchant-1", "client_id": "food-client", "client_secret": "nope"}, token=manager_token, expect=400)
        call("PUT", "/addons/ifood/connect", {"merchant_id": "merchant-1", "client_id": "food-client", "client_secret": "food-secret"}, token=manager_token)
        found = orders_from("ifood")
        check(len(found) == 1 and found[0]["total"] == 2500 and found[0]["fulfillment"] == "takeaway" and "iFood #7731" in found[0]["note"]
              and found[0]["items"][0]["name"] == "Açaí – sem granola", "the iFood order is in the kitchen")
        call("POST", "/addons/ifood/sync", {}, token=manager_token)
        check(len(orders_from("ifood")) == 1, "iFood's events are acknowledged once")
        call("PUT", f"/orders/{found[0]['id']}", {"status": "accepted"}, token=manager_token)
        for _ in range(20):
            if "confirm" in site("GET", f"/_test/ifood/orders/{food_id}")["actions"]:
                break
            time.sleep(0.25)
        check("confirm" in site("GET", f"/_test/ifood/orders/{food_id}")["actions"], "accepting it confirms it on iFood")
        call("DELETE", "/addons/ifood/connect", token=manager_token)

        # Staff typing in an order from an app's own tablet: one tap for the app, the number optional
        dish = next(d for d in call("GET", "/menu", token=manager_token) if d["available"])
        typed = call("POST", "/orders", {"items": [dish["id"]], "fulfillment": "takeaway", "app": "glovo", "app_order": "G-77"}, token=manager_token)
        found = next(o for o in call("GET", "/orders", token=manager_token) if o["id"] == typed["id"])
        check(found["payment_status"] == "paid" and found["payment_method"] == "delivery_app" and found["external_service"] == "glovo"
              and found["external_id"] == "G-77" and found["status"] == "new", "an app order typed in is paid in the app")
        call("POST", "/orders", {"items": [dish["id"]], "fulfillment": "takeaway", "app": "glovo", "app_order": "G-77"}, token=manager_token, expect=409)
        call("POST", "/orders", {"items": [dish["id"]], "fulfillment": "takeaway", "app": "glovo"}, token=manager_token)
        call("POST", "/orders", {"items": [dish["id"]], "app": "glovo", "payment_method": "cash"}, token=manager_token, expect=400)
        call("POST", "/orders", {"items": [dish["id"]], "table_number": 1, "app": "glovo"}, token=manager_token, expect=400)
        call("POST", "/orders", {"items": [dish["id"]], "app": "Not An App!"}, token=manager_token, expect=400)
        call("POST", f"/public/{slug}/orders", {"items": [dish["id"]], "fulfillment": "takeaway", "app": "glovo"}, expect=400)

        # Couriers for the restaurant's own deliveries: DoorDash Drive, with a token TableMan signs itself
        profile = call("GET", "/me", token=manager_token)
        call("PUT", "/me", {"name": profile["name"], "tables_count": profile["tables_count"], "delivery_enabled": True,
                            "address": "1 Market Street, Springfield", "phone": "+1 555 0100"}, token=token)
        def delivery_order(name):
            call("POST", f"/public/{slug}/orders", {"items": [dish["id"]], "fulfillment": "delivery", "delivery_name": name,
                                                   "delivery_phone": "+1 555 0199", "delivery_address": "9 Elm Road, Springfield", "payment_method": "cash"})
            return next(o for o in call("GET", "/orders", token=manager_token) if o.get("delivery_name") == name)
        dora = delivery_order("Dora Dash")
        call("POST", f"/orders/{dora['id']}/courier", {"service": "doordash_drive"}, token=manager_token, expect=400)  # not connected
        key = site("GET", "/_test/doordash/key")
        call("PUT", "/addons/doordash_drive/connect", {**key, "signing_secret": "d3Jvbmctc2VjcmV0"}, token=manager_token, expect=400)
        call("PUT", "/addons/doordash_drive/connect", key, token=manager_token)
        sent = call("POST", f"/orders/{dora['id']}/courier", {"service": "doordash_drive"}, token=manager_token)
        trip = site("GET", "/_test/doordash/latest")
        check(sent["courier_status"] == "requested" and sent["courier_url"].startswith("https://track.example/")
              and trip["pickup_address"] == "1 Market Street, Springfield" and trip["dropoff_address"] == "9 Elm Road, Springfield"
              and trip["dropoff_phone_number"] == "+1 555 0199" and trip["order_value"] == dora["total"], "a courier is requested for the delivery")
        call("POST", f"/orders/{dora['id']}/courier", {"service": "doordash_drive"}, token=manager_token, expect=409)
        site("POST", f"/_test/doordash/deliveries/{trip['external_delivery_id']}", {"delivery_status": "picked_up"})
        check(call("POST", "/addons/doordash_drive/sync", {}, token=manager_token)["changed"] == 1, "the courier's progress is fetched")
        dora = next(o for o in call("GET", "/orders", token=manager_token) if o["id"] == dora["id"])
        check(dora["courier_status"] == "picked_up" and dora["status"] != "completed", "picked up, on the way")
        call("DELETE", f"/orders/{dora['id']}/courier", token=manager_token, expect=400)  # too late to call off
        site("POST", f"/_test/doordash/deliveries/{trip['external_delivery_id']}", {"delivery_status": "delivered"})
        call("POST", "/addons/doordash_drive/sync", {}, token=manager_token)
        dora = next(o for o in call("GET", "/orders", token=manager_token) if o["id"] == dora["id"])
        check(dora["courier_status"] == "delivered" and dora["status"] == "completed", "a delivered order is completed")
        dan = delivery_order("Dan Cancel")
        call("POST", f"/orders/{dan['id']}/courier", {"service": "doordash_drive"}, token=manager_token)
        call("DELETE", f"/orders/{dan['id']}/courier", token=manager_token)
        check(site("GET", "/_test/doordash/latest")["delivery_status"] == "cancelled"
              and next(o for o in call("GET", "/orders", token=manager_token) if o["id"] == dan["id"])["courier_status"] == "cancelled", "a courier is called off")
        call("PUT", f"/orders/{dan['id']}", {"status": "cancelled"}, token=manager_token)
        call("DELETE", "/addons/doordash_drive/connect", token=manager_token)

        # Stuart: the same, with a token for its client keys
        call("PUT", "/addons/stuart/connect", {"client_id": "stu-client", "client_secret": "nope"}, token=manager_token, expect=400)
        call("PUT", "/addons/stuart/connect", {"client_id": "stu-client", "client_secret": "stu-secret"}, token=manager_token)
        stu = delivery_order("Stu Art")
        sent = call("POST", f"/orders/{stu['id']}/courier", {"service": "stuart"}, token=manager_token)
        job = site("GET", "/_test/stuart/latest")
        check(sent["courier_status"] == "requested" and job["job"]["dropoffs"][0]["address"] == "9 Elm Road, Springfield"
              and job["job"]["pickups"][0]["contact"]["phone"] == "+1 555 0100", "a Stuart courier is requested")
        site("POST", f"/_test/stuart/jobs/{job['id']}", {"status": "in_progress", "delivery_status": "waiting_at_pickup"})
        call("POST", "/addons/stuart/sync", {}, token=manager_token)
        check(next(o for o in call("GET", "/orders", token=manager_token) if o["id"] == stu["id"])["courier_status"] == "at_pickup", "the Stuart courier is here")
        site("POST", f"/_test/stuart/jobs/{job['id']}", {"status": "finished", "delivery_status": "delivered"})
        call("POST", "/addons/stuart/sync", {}, token=manager_token)
        check(next(o for o in call("GET", "/orders", token=manager_token) if o["id"] == stu["id"])["status"] == "completed", "a Stuart delivery completes the order")
        call("DELETE", "/addons/stuart/connect", token=manager_token)

        # HubRise: a one-time code becomes a lasting token; orders from any app it connects are polled
        hub_id = site("POST", "/_test/hubrise/orders", {
            "channel": "Uber Eats", "collection_code": "UE-55", "service_type": "collection", "customer_notes": "Ring twice",
            "customer": {"first_name": "Hana", "last_name": "Hub", "phone": "+33 6 00"},
            "items": [{"product_name": "Burger", "sku_name": "Double", "price": "8.50 EUR", "quantity": "2", "subtotal": "19.00 EUR",
                       "options": [{"name": "Bacon", "price": "1.00 EUR"}, {"name": "Onions", "removed": True}]}]})["id"]
        call("PUT", "/addons/hubrise/connect", {"client_id": "hub-client", "client_secret": "hub-secret", "code": "wrong"}, token=manager_token, expect=400)
        page = call("PUT", "/addons/hubrise/connect", {"client_id": "hub-client", "client_secret": "hub-secret", "code": "hub-code"}, token=manager_token)
        hub = next(a for a in page["addons"] if a["id"] == "hubrise")
        check(hub["on"] and "hub-token" not in json.dumps(page) and hub["service"]["authorize"].startswith("https://"), "HubRise is connected, its token stays hidden")
        state = site("GET", f"/_test/hubrise/orders/{hub_id}")
        check(state["callback"] == {"url": None, "events": {"order": ["create", "update"]}} and state["events_waiting"] == 0, "a passive callback, its events read and deleted")
        found = orders_from("hubrise")
        check(len(found) == 1 and found[0]["total"] == 1900 and found[0]["fulfillment"] == "takeaway" and "Uber Eats #UE-55" in found[0]["note"]
              and found[0]["items"][0]["name"] == "Burger Double (Bacon, no Onions)", f"the Uber Eats order came through HubRise: {found}")
        call("PUT", f"/orders/{found[0]['id']}", {"status": "accepted"}, token=manager_token)
        for _ in range(20):
            if site("GET", f"/_test/hubrise/orders/{hub_id}")["status"] == "accepted":
                break
            time.sleep(0.25)
        state = site("GET", f"/_test/hubrise/orders/{hub_id}")
        check(state["status"] == "accepted" and state.get("confirmed_time"), "accepting it tells HubRise, with a time")
        site("POST", f"/_test/hubrise/orders/{hub_id}", {"status": "cancelled"})
        call("POST", "/addons/hubrise/sync", {}, token=manager_token)
        check(orders_from("hubrise")[0]["status"] == "cancelled", "a cancellation through HubRise reaches the kitchen")
        call("DELETE", "/addons/hubrise/connect", token=manager_token)

    # The menu put in a new order at once, as dragged on a touch screen
    ids = [d["id"] for d in call("GET", "/menu", token=manager_token)]
    call("PUT", "/menu/order", {"ids": ids[::-1]}, token=manager_token)
    check([d["id"] for d in call("GET", "/menu", token=manager_token)] == ids[::-1], "the menu takes a dragged order")
    call("PUT", "/menu/order", {"ids": ids[1:]}, token=manager_token, expect=400)
    call("PUT", "/menu/order", {"ids": ids}, token=manager_token)

    # Settings of the installation: only the person who set TableMan up changes them
    other = call("POST", "/register", {"email": f"installer-{uuid.uuid4().hex[:8]}@example.com", "password": "other-pass-1", "name": "Other"})["token"]
    check(call("GET", "/me", token=other)["installation_owner"] is False, "a second restaurant does not set up the installation")
    call("GET", "/installation/email", token=other, expect=403)
    call("PUT", "/installation/backup-folder", {"folder": ""}, token=other, expect=403)
    call("DELETE", "/me", {"password": "other-pass-1"}, token=other)
    call("GET", "/installation/email", token=manager_token, expect=403)
    if not me["installation_owner"]:
        return  # another restaurant set this TableMan up

    # The email account, with a test email
    email = call("GET", "/installation/email", token=token)
    check(email["from_environment"] is False and email["enabled"] is False, "no email account yet")
    call("PUT", "/installation/email", {"host": "smtp example", "port": 587, "username": "bookings@example.com"}, token=token, expect=400)
    unused = socket.socket()
    unused.bind(("127.0.0.1", 0))
    port = unused.getsockname()[1]
    unused.close()
    email = call("PUT", "/installation/email", {"host": "127.0.0.1", "port": port, "security": "none", "username": "",
                                              "from_name": "Smoke Test Bistro", "from_address": "bookings@example.com"}, token=token)
    check(email["enabled"] is True and email["password_set"] is False and email["from_address"] == "bookings@example.com", "email account saved")
    failed = call("POST", "/installation/email/test", {"to": "owner@example.com"}, token=token, expect=400)
    check(failed["detail"].startswith("The test email was not sent"), "a failed test email says why")
    check(call("DELETE", "/installation/email", token=token)["enabled"] is False, "email account removed")

    # Copies of the daily backups in a folder that a cloud drive app keeps in the cloud
    folder = call("GET", "/installation/backup-folder", token=token)
    copies = os.path.join(os.environ.get("RUNNER_TEMP") or os.path.dirname(os.path.abspath(__file__)), f"cloud-{uuid.uuid4().hex[:8]}")
    os.makedirs(copies)
    try:
        if not folder["sqlite"]:
            call("PUT", "/installation/backup-folder", {"folder": copies}, token=token, expect=400)
            return
        call("PUT", "/installation/backup-folder", {"folder": "relative/folder"}, token=token, expect=400)
        call("PUT", "/installation/backup-folder", {"folder": os.path.join(copies, "missing")}, token=token, expect=400)
        folder = call("PUT", "/installation/backup-folder", {"folder": copies}, token=token)
        check(folder["folder"] == copies and any(name.startswith("tableman-") and name.endswith(".db") for name in os.listdir(copies)), "the latest backup copied to the folder")
        check(call("PUT", "/installation/backup-folder", {"folder": ""}, token=token)["folder"] is None, "copies stopped")
    finally:
        for name in os.listdir(copies):
            os.remove(os.path.join(copies, name))
        os.rmdir(copies)


def google_details(token, slug):
    """Details for Google in the guest page itself: title, description and schema.org data."""
    me = call("GET", "/me", token=token)
    settings = {"name": me["name"], "tables_count": me["tables_count"], "address": " 1 Test Street, Berlin ", "phone": "+49 30 1234",
                "cuisine": "Soup </script><b>"}
    call("PUT", "/me", {**settings, "address": "x" * 301}, token=token, expect=400)
    call("PUT", "/me", settings, token=token)
    me = call("GET", "/me", token=token)
    check(me["address"] == "1 Test Street, Berlin" and me["phone"] == "+49 30 1234", "details for Google saved")
    check(call("GET", f"/public/{slug}")["address"] == "1 Test Street, Berlin", "guests see the address")
    html = urllib.request.urlopen(f"{BASE}/r/{slug}").read().decode()
    check(f"<title>{me['name']} · Menu" in html and 'property="og:title"' in html and "team tools for restaurants" not in html,
          f"guest page title and preview: {html[html.find('<title>'):html.find('</title>') + 8]!r}")
    check("</script><b>" not in html and "<b>" not in html, "details cannot break out of the page")
    start = html.index('<script type="application/ld+json">') + len('<script type="application/ld+json">')
    data = json.loads(html[start:html.index("</script>", start)])
    sections = data["hasMenu"]["hasMenuSection"]
    check(data["@type"] == "Restaurant" and data["name"] == me["name"] and data["url"].endswith(f"/r/{slug}")
          and data["address"]["streetAddress"] == "1 Test Street, Berlin" and data["telephone"] == "+49 30 1234"
          and data["servesCuisine"] == "Soup </script><b>", "structured data describes the restaurant")
    items = [i for section in sections for i in section["hasMenuItem"]]
    check(items and all(i["offers"]["priceCurrency"] == me["currency"] and "." in i["offers"]["price"] for i in items), "menu with prices")
    check(len(data["openingHoursSpecification"]) == 7 and "schema.org/" in data["openingHoursSpecification"][0]["dayOfWeek"], "opening hours")
    check(f'href="/manifest.webmanifest?start=%2Fr%2F{slug}"' in html, "the guest page installs as its own app")
    app = json.loads(urllib.request.urlopen(f"{BASE}/manifest.webmanifest?start=/r/{slug}").read())
    check(app["name"] == me["name"] and app["start_url"] == f"/r/{slug}" and app["id"] == f"/r/{slug}", "added to a home screen, it opens the menu")
    kitchen = json.loads(urllib.request.urlopen(f"{BASE}/manifest.webmanifest?start=" + urllib.parse.quote("/?kitchen=1", safe="")).read())
    elsewhere = json.loads(urllib.request.urlopen(f"{BASE}/manifest.webmanifest?start=https://elsewhere.example/").read())
    check(kitchen["start_url"] == "/?kitchen=1" and elsewhere["start_url"] == "/?owner=1", "the kitchen display installs as its own app; other addresses open the dashboard")
    bookings = json.loads(urllib.request.urlopen(f"{BASE}/manifest.webmanifest?start=" + urllib.parse.quote("/?owner=1#reservations", safe="")).read())
    check(bookings["start_url"] == "/?owner=1#reservations" and bookings["name"] == "TableMan bookings" and bookings["id"] != kitchen["id"], "each area installs as its own app")
    check(urllib.request.urlopen(f"{BASE}/icon-192.png").read()[:4] == b"\x89PNG" and urllib.request.urlopen(f"{BASE}/apple-touch-icon.png").read()[:4] == b"\x89PNG", "home screen icons served")
    other = urllib.request.urlopen(f"{BASE}/r/no-such-restaurant-here").read().decode()
    check("<title>TableMan</title>" in other and "ld+json" not in other, "unknown restaurant gets the plain app")
    # Search Console's tag, robots.txt and the sitemap
    call("PUT", "/me", {**settings, "google_verification": "<script>"}, token=token, expect=400)
    call("PUT", "/me", {**settings, "google_verification": '<meta name="google-site-verification" content="abc-DEF_123" />'}, token=token)
    check(call("GET", "/me", token=token)["google_verification"] == "abc-DEF_123", "Search Console code kept from the pasted tag")
    html = urllib.request.urlopen(f"{BASE}/r/{slug}").read().decode()
    check('<meta name="google-site-verification" content="abc-DEF_123">' in html, "Search Console tag on the guest page")
    robots = urllib.request.urlopen(f"{BASE}/robots.txt").read().decode()
    check("Disallow: /api/" in robots and "Sitemap: " in robots and robots.rstrip().endswith("/sitemap.xml"), "robots.txt")
    sitemap = urllib.request.urlopen(f"{BASE}/sitemap.xml").read().decode()
    check(sitemap.startswith("<?xml") and f"/r/{slug}</loc>" in sitemap, "sitemap lists the guest page")
    call("PUT", "/me", {**settings, "address": "", "phone": "", "cuisine": "", "google_verification": ""}, token=token)
    me = call("GET", "/me", token=token)
    check(me["address"] is None and me["phone"] is None and me["cuisine"] is None and me["google_verification"] is None, "details for Google cleared")


def stand_in(path, form=b"", key="sk_test_tableman"):
    """Calls the stand-in provider directly, as a guest's card or a reader would."""
    request = urllib.request.Request(os.environ["STRIPE_STAND_IN"] + path, data=form, method="POST",
                                     headers={"Authorization": f"Bearer {key}", "Content-Type": "application/x-www-form-urlencoded"})
    with urllib.request.urlopen(request) as response:
        return json.loads(response.read())


def card_readers(token, manager_token, dish):
    check(call("GET", "/terminals", token=token) == {"readers": [], "problems": []}, "no readers without an account")
    call("PUT", "/payments/stripe", {"secret_key": "sk_test_tableman"}, token=token)
    call("PUT", "/payments/sumup", {"secret_key": "sk_test_tableman", "merchant_code": "MTEST1"}, token=token, expect=400)
    call("PUT", "/payments/sumup", {"secret_key": "sup_sk_wrong", "merchant_code": "MTEST1"}, token=token, expect=400)
    call("PUT", "/payments/sumup", {"secret_key": "sup_sk_test_tableman", "merchant_code": "NOPE1"}, token=token, expect=400)
    call("PUT", "/payments/sumup", {"secret_key": "sup_sk_test_tableman", "merchant_code": ""}, token=token, expect=400)
    sumup = next(p for p in call("PUT", "/payments/sumup", {"secret_key": "sup_sk_test_tableman", "merchant_code": "mtest1"}, token=token)["providers"]
                 if p["provider"] == "sumup")
    check(sumup["connected"] and sumup["merchant_code"] == "MTEST1" and not sumup["online_enabled"], "SumUp connected for card readers only")

    call("POST", "/terminals/pair", {"provider": "stripe", "code": "simulated-wpe", "label": "Counter"}, token=manager_token, expect=403)
    call("POST", "/terminals/pair", {"provider": "stripe", "code": "wrong-code", "label": "Counter"}, token=token, expect=400)
    call("POST", "/terminals/pair", {"provider": "sumup", "code": "WRONG123", "label": "Bar"}, token=token, expect=400)
    call("POST", "/terminals/pair", {"provider": "stripe", "code": "simulated-wpe", "label": "Counter"}, token=token)
    readers = call("POST", "/terminals/pair", {"provider": "sumup", "code": "vsolo123", "label": "Bar"}, token=token)["readers"]
    stripe_reader = next(r for r in readers if r["provider"] == "stripe")
    solo = next(r for r in readers if r["provider"] == "sumup")
    check(len(readers) == 2 and stripe_reader["label"] == "Counter" and stripe_reader["online"] and stripe_reader["simulated"]
          and solo["label"] == "Bar" and solo["simulated"], "readers paired and listed")
    check(len(call("GET", "/terminals", token=manager_token)["readers"]) == 2, "staff see the readers")

    # A table's bill on the Stripe reader; an order added while the guest pays stays on the bill
    check(call("GET", "/tables/4/bill", token=token)["orders"] == [], "table 4 starts without a bill")
    call("POST", "/terminal-payments", {"reader": stripe_reader["id"], "table_number": 4}, token=token, expect=400)  # nothing to pay
    first = call("POST", "/orders", {"table_number": 4, "items": [dish, dish]}, token=manager_token)
    started = call("POST", "/terminal-payments", {"reader": stripe_reader["id"], "table_number": 4}, token=manager_token)
    bill = call("GET", "/tables/4/bill", token=token)
    check(started["status"] == "pending" and started["amount"] == bill["totals"][0]["total"], "charging the bill on the reader")
    call("POST", "/terminal-payments", {"reader": stripe_reader["id"], "table_number": 4}, token=token, expect=409)  # reader busy
    check(call("GET", f"/terminal-payments/{started['id']}", token=token)["status"] == "pending", "waiting for the card")
    late = call("POST", "/orders", {"table_number": 4, "items": [dish]}, token=manager_token)
    paid = call("POST", f"/terminal-payments/{started['id']}/simulate", token=token)
    check(paid["status"] == "paid", "simulated tap pays")
    bill = call("GET", "/tables/4/bill", token=token)
    check([o["id"] for o in bill["orders"]] == [late["id"]], "only the orders on the bill when charging are paid")
    check(next(o for o in call("GET", "/orders", token=token) if o["id"] == first["id"])["payment_method"] == "card", "paid by card")

    # The rest on the SumUp reader: paying the whole bill settles the table
    started = call("POST", "/terminal-payments", {"reader": solo["id"], "table_number": 4}, token=token)
    check(call("GET", f"/terminal-payments/{started['id']}", token=token)["status"] == "pending", "SumUp waits for the reader")
    call("POST", f"/terminal-payments/{started['id']}/simulate", token=token, expect=400)  # only Stripe from here
    stand_in(f"/_test/sumup/{solo['id'].split(':')[1]}/SUCCESSFUL")
    check(call("GET", f"/terminal-payments/{started['id']}", token=token)["status"] == "paid", "SumUp payment recorded")
    check(call("GET", "/tables/4/bill", token=token)["orders"] == [], "bill fully paid")
    check(next(t for t in call("GET", "/tables", token=token) if t["table_number"] == 4)["status"] == "cleaning", "paid table marked for cleaning")

    # One order: a declined card, then a cancelled payment, leave it unpaid
    order = call("POST", "/orders", {"items": [dish], "fulfillment": "takeaway"}, token=manager_token)
    started = call("POST", "/terminal-payments", {"reader": stripe_reader["id"], "order_id": order["id"]}, token=token)
    stand_in(f"/v1/test_helpers/terminal/readers/{stripe_reader['id'].split(':')[1]}/present_payment_method", b"card_present%5Bnumber%5D=4000000000000002")
    failed = call("GET", f"/terminal-payments/{started['id']}", token=token)
    check(failed["status"] == "failed" and "declined" in failed["message"], "declined card reported")
    started = call("POST", "/terminal-payments", {"reader": stripe_reader["id"], "order_id": order["id"]}, token=token)
    check(call("POST", f"/terminal-payments/{started['id']}/cancel", token=token)["status"] == "cancelled", "payment cancelled")
    check(next(o for o in call("GET", "/orders", token=token) if o["id"] == order["id"])["payment_status"] == "unpaid", "order still unpaid")
    started = call("POST", "/terminal-payments", {"reader": solo["id"], "order_id": order["id"]}, token=token)
    stand_in(f"/_test/sumup/{solo['id'].split(':')[1]}/FAILED")
    check(call("GET", f"/terminal-payments/{started['id']}", token=token)["status"] == "failed", "SumUp decline reported")

    call("GET", "/terminal-payments/999999", token=token, expect=404)
    call("POST", "/terminal-payments", {"reader": "stripe:../v1/account", "order_id": order["id"]}, token=token, expect=400)
    call("DELETE", "/payments/sumup", token=token)
    call("DELETE", "/payments/stripe", token=token)
    check(call("GET", "/terminals", token=token)["readers"] == [], "readers gone with their accounts")


def checkout(token, manager_token, dish):
    """The checkout screen: bills, ways to pay by currency, codes, cash, receipts and a receipt printer."""
    methods = call("GET", "/checkout", token=manager_token)["methods"]
    check([m["id"] for m in methods] == ["cash"], "without accounts, only cash")
    call("PUT", "/payments/stripe", {"secret_key": "sk_test_tableman"}, token=token)
    call("PUT", "/payments/mollie", {"secret_key": MOLLIE_KEY, "online_enabled": False}, token=token)
    settings = call("GET", "/checkout", token=manager_token)
    ids = [m["id"] for m in settings["methods"]]
    check(settings["currency"] == "EUR" and ids[:3] == ["card", "stripe:wechat_pay", "stripe:alipay"] and "stripe:ideal" in ids
          and "mollie:ideal" not in ids and "stripe:paynow" not in ids and "stripe:twint" not in ids and ids[-1] == "cash", "methods for euros, each once")
    call("PUT", "/checkout", {"hidden": ["stripe:alipay"]}, token=token)
    check(next(m for m in call("GET", "/checkout", token=token)["methods"] if m["id"] == "stripe:alipay")["hidden"], "a method left off the screen")
    call("PUT", "/checkout", {"hidden": []}, token=manager_token)
    call("PUT", "/checkout", {"receipt_printer": "printer/../x"}, token=token, expect=400)

    # WeChat Pay: the code shown on the screen, paid in the app
    call("GET", "/checkout/bill?table=4", token=manager_token)
    first = call("POST", "/orders", {"table_number": 4, "items": [dish, dish, dish]}, token=manager_token)
    bill = call("GET", "/checkout/bill?table=4", token=manager_token)
    check(bill["lines"][0]["count"] == 3 and bill["total"] == first["total"] and bill["title"] == "Table 4", "the bill to review")
    call("GET", "/checkout/bill", token=manager_token, expect=400)
    call("POST", "/terminal-payments", {"method": "stripe:nothing", "table_number": 4}, token=manager_token, expect=400)
    call("POST", "/terminal-payments", {"method": "card", "table_number": 4}, token=manager_token, expect=400)  # card needs a reader
    started = call("POST", "/terminal-payments", {"method": "stripe:wechat_pay", "table_number": 4, "receipt_base": BASE}, token=manager_token)
    check(started["status"] == "pending" and started["qr"].startswith("weixin://") and started["amount"] == first["total"], "WeChat Pay code shown")
    check(call("GET", f"/terminal-payments/{started['id']}", token=manager_token)["status"] == "pending", "waiting for the scan")
    stand_in(f"/_test/stripe/intents/{started['qr'].split('pr=')[1]}/succeed")
    paid = call("GET", f"/terminal-payments/{started['id']}", token=manager_token)
    check(paid["status"] == "paid" and call("GET", "/checkout/bill?table=4", token=token)["lines"] == [], "WeChat Pay payment recorded")
    check(next(o for o in call("GET", "/orders", token=token) if o["id"] == first["id"])["payment_method"] == "online", "order paid online")
    receipt = call("GET", f"/receipts/{paid['receipt_token']}")
    check(receipt["status"] == "paid" and receipt["method"] == "WeChat Pay" and receipt["lines"][0]["count"] == 3
          and receipt["amount"] == first["total"] and receipt["restaurant"]["name"], "receipt for the guest's phone")
    call("GET", "/receipts/not-a-real-receipt-token", expect=404)

    # Alipay: a code that opens a payment page on the phone, which comes back to the receipt
    order = call("POST", "/orders", {"items": [dish], "fulfillment": "takeaway"}, token=manager_token)
    started = call("POST", "/terminal-payments", {"method": "stripe:alipay", "order_id": order["id"], "receipt_base": BASE}, token=manager_token)
    check(started["qr"].startswith(os.environ["STRIPE_STAND_IN"]), "Alipay opens a payment page")
    check(follow(started["qr"]) == f"{BASE}/?receipt={started['receipt_token']}", "back to the receipt after paying")
    check(call("GET", f"/receipts/{started['receipt_token']}")["status"] == "paid", "the receipt page checks the payment")

    # iDEAL through Mollie, cancelled on the screen
    order = call("POST", "/orders", {"items": [dish], "fulfillment": "takeaway"}, token=manager_token)
    started = call("POST", "/terminal-payments", {"method": "mollie:ideal", "order_id": order["id"], "receipt_base": BASE}, token=manager_token)
    check("/mollie/" in started["qr"], "Mollie payment page")
    check(call("POST", f"/terminal-payments/{started['id']}/cancel", token=manager_token)["status"] == "cancelled", "code cancelled")
    check(call("GET", f"/checkout/bill?order={order['id']}", token=manager_token)["total"] == order["total"], "cancelled order still owed")

    # Cash, confirmed by staff with their password
    started = call("POST", "/terminal-payments", {"method": "cash", "order_id": order["id"]}, token=manager_token)
    check(started["status"] == "pending" and not started["qr"], "cash waits for staff")
    call("POST", f"/terminal-payments/{started['id']}/cash", {"password": "wrong"}, token=manager_token, expect=400)
    paid = call("POST", f"/terminal-payments/{started['id']}/cash", {"password": "manager-pass-1"}, token=manager_token)
    check(paid["status"] == "paid" and next(o for o in call("GET", "/orders", token=token) if o["id"] == order["id"])["payment_method"] == "cash", "cash confirmed")
    call("POST", "/checkout/unlock", {"password": "wrong"}, token=manager_token, expect=400)
    call("POST", "/checkout/unlock", {"password": "manager-pass-1"}, token=manager_token)

    # The receipt on a network receipt printer
    printer, listener, printed = printer_listener()
    call("POST", f"/terminal-payments/{paid['id']}/print", token=manager_token, expect=400)  # no printer yet
    settings = call("PUT", "/checkout", {"receipt_printer": f"127.0.0.1:{printer.getsockname()[1]}"}, token=manager_token)
    check(settings["receipt_printer"].startswith("127.0.0.1:"), "receipt printer saved")
    call("POST", f"/terminal-payments/{paid['id']}/print", token=manager_token)
    listener.join(10)
    printer.close()
    check(printed and b"Smoke Test Bistro" in printed[0] and b"TOTAL EUR" in printed[0] and printed[0].endswith(b"\x1dVB\x00"), "receipt printed")
    call("PUT", "/checkout", {"receipt_printer": ""}, token=token)

    # In rupees: UPI and more through Razorpay; WeChat Pay and iDEAL are not offered
    me = call("GET", "/me", token=token)
    call("PUT", "/payments/razorpay", REGIONAL[0][1], token=token)
    call("PUT", "/me", {"name": me["name"], "tables_count": me["tables_count"], "currency": "INR"}, token=token)
    ids = [m["id"] for m in call("GET", "/checkout", token=manager_token)["methods"]]
    check("razorpay:link" in ids and "stripe:card" in ids and "stripe:wechat_pay" not in ids and "stripe:ideal" not in ids, "methods for rupees")
    order = call("POST", "/orders", {"items": [dish], "fulfillment": "takeaway"}, token=manager_token)
    started = call("POST", "/terminal-payments", {"method": "razorpay:link", "order_id": order["id"], "receipt_base": BASE}, token=manager_token)
    check(started["currency"] == "INR" and "/razorpay-page/" in started["qr"], "UPI payment page through Razorpay")
    check(follow(started["qr"]) == f"{BASE}/?receipt={started['receipt_token']}", "back to the receipt from Razorpay")
    receipt = call("GET", f"/receipts/{started['receipt_token']}")
    check(receipt["status"] == "paid" and receipt["method"] == "UPI · cards · net banking", "Razorpay payment on the receipt")
    call("PUT", "/me", {"name": me["name"], "tables_count": me["tables_count"], "currency": "EUR"}, token=token)
    for name in ("mollie", "stripe", "razorpay"):
        call("DELETE", f"/payments/{name}", token=token)


if __name__ == "__main__":
    started = time.time()
    try:
        main()
    except Exception as error:
        message = f"FAILED after {passed} checks: {error}" if isinstance(error, AssertionError) \
            else f"FAILED after {passed} checks: {type(error).__name__}: {error}"
        print(message)
        if os.environ.get("GITHUB_ACTIONS"):
            # Also as an annotation, which shows on the run's page without opening the log.
            print(f"::error title=Smoke test::{message.replace('%', '%25').replace(chr(10), ' ')[:900]}")
        sys.exit(1)
    print(f"Finished in {time.time() - started:.1f}s")
