"""Browser test for a running TableMan server, run by the Checks workflow on GitHub.

Usage: python docs/scripts/ui_test.py <base_url>     (screenshots go to $SCREENSHOTS)

Like the smoke test, it creates data, so do not point it at a restaurant in use.
"""
import base64, os, random, re, struct, sys, uuid, zlib
from playwright.sync_api import sync_playwright, expect

BASE = (sys.argv[1] if len(sys.argv) > 1 else "http://localhost:8080").rstrip("/")
OUT = os.environ.get("SCREENSHOTS", ".cache/ui-screenshots")
os.makedirs(OUT, exist_ok=True)
errors = []

def api(page, method, path, body=None):
    """Calls the API as the signed-in owner of the page."""
    return page.evaluate("""async ([method, path, body]) => {
      const r = await fetch('/api' + path, {method, headers: {'Content-Type': 'application/json', Authorization: 'Bearer ' + localStorage.getItem('tableman_token')},
        body: body === null ? undefined : JSON.stringify(body)});
      const text = await r.text();
      if (!r.ok) throw new Error(`${method} ${path}: ${r.status} ${text}`);
      return text ? JSON.parse(text) : null;
    }""", [method, path, body])

def dish_png(cloth, food, garnish, seed):
    """A simple drawn dish on a plate, as a PNG, for the menu photos in the screenshots."""
    width, height, cx, cy = 480, 360, 240, 180
    rnd = random.Random(seed)
    dots = [(rnd.uniform(-75, 75), rnd.uniform(-75, 75), rnd.uniform(5, 12), rnd.choice(garnish)) for _ in range(30)]
    dots = [d for d in dots if d[0] ** 2 + d[1] ** 2 < 82 ** 2]
    light = tuple(min(255, v + 12) for v in cloth)
    rows = []
    for y in range(height):
        row = bytearray([0])
        for x in range(width):
            dx, dy = x - cx, y - cy
            r = (dx * dx + dy * dy) ** .5
            c = light if (x // 30 + y // 30) % 2 else cloth
            if ((dx - 12) ** 2 + (dy - 16) ** 2) ** .5 < 156:
                c = tuple(int(v * .7) for v in c)
            if r < 150:
                shade = 1 - max(0, r - 112) / 38 * .14
                c = tuple(int(v * shade) for v in (248, 246, 240))
            if r < 106:
                c = tuple(int(v * (1 - r / 106 * .18)) for v in food)
                for ox, oy, size, colour in dots:
                    if (dx - ox) ** 2 + (dy - oy) ** 2 < size * size:
                        c = colour
                if (dx + 38) ** 2 + (dy + 40) ** 2 < 18 ** 2:
                    c = tuple(min(255, v + 30) for v in c)
            row += bytes(c)
        rows.append(bytes(row))
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(b"".join(rows), 9)) + chunk(b"IEND", b""))

def upload_photo(page, item, data):
    page.evaluate("""async ([id, b64]) => {
      const bytes = Uint8Array.from(atob(b64), c => c.charCodeAt(0));
      const body = new FormData();
      body.append('photo', new Blob([bytes], {type: 'image/png'}), 'dish.png');
      const r = await fetch(`/api/menu/${id}/photo`, {method: 'PUT', headers: {Authorization: 'Bearer ' + localStorage.getItem('tableman_token')}, body});
      if (!r.ok) throw new Error(`photo ${id}: ${r.status} ${await r.text()}`);
    }""", [item, base64.b64encode(data).decode()])

def watch(page, label):
    page.on("pageerror", lambda e: errors.append(f"[{label}] pageerror: {e}"))
    # The connection test takes the browser offline on purpose: the browser's own note that a
    # request found no network is expected there, and is not a fault of TableMan.
    page.on("console", lambda m: m.type == "error" and "ERR_INTERNET_DISCONNECTED" not in m.text
            and errors.append(f"[{label}] console: {m.text}"))

with sync_playwright() as p:
    browser = p.chromium.launch()
    ctx = browser.new_context(viewport={"width": 1366, "height": 900})
    page = ctx.new_page(); watch(page, "owner")
    page.goto(f"{BASE}/?owner=1")
    page.get_by_role("button", name="New to TableMan? Create an account").click()
    email = f"ui-{uuid.uuid4().hex[:6]}@example.com"
    page.get_by_label("Restaurant name").fill("Garden Table")
    page.get_by_label("Email").fill(email)
    page.get_by_label("Password").fill("ui-password-1")
    page.get_by_role("button", name="Create account").click()
    expect(page.get_by_role("heading", name="Garden Table")).to_be_visible()
    token = page.evaluate("localStorage.getItem('tableman_token')")

    # A new restaurant starts with the quick start: details, the menu as text, how guests pay
    expect(page.get_by_role("heading", name="Your restaurant")).to_be_visible()
    page.get_by_label("Country").select_option(label="Germany")
    expect(page.get_by_label("Currency")).to_have_value("EUR")
    page.get_by_label("Restaurant with tables").check()
    page.get_by_role("button", name="Save and continue").click()
    # What you need: the guest add-ons; the waitlist starts off
    expect(page.get_by_role("heading", name="What you need")).to_be_visible()
    expect(page.get_by_text("We switched on what a restaurant usually needs.")).to_be_visible()
    waitlist = page.get_by_role("switch", name=re.compile("^Waitlist"))
    expect(waitlist).to_have_attribute("aria-checked", "false")
    waitlist.click()
    expect(waitlist).to_have_attribute("aria-checked", "true")
    page.get_by_role("button", name="Continue").click()
    expect(page.get_by_role("heading", name="Your menu")).to_be_visible()
    page.get_by_label("Your menu").fill("Starters:\nGarlic bread 4,50\nMains:\nMargherita 9.50 - tomato, mozzarella, basil")
    expect(page.locator(".menu-paste-preview")).to_contain_text("2 dishes in 2 categories")
    expect(page.locator(".menu-paste-preview")).to_contain_text("Garlic bread")
    page.screenshot(path=f"{OUT}/quick-start.png", full_page=True)
    page.get_by_label("Your menu").fill("")
    page.get_by_role("button", name="Skip for now").click()
    expect(page.get_by_role("heading", name="How guests pay")).to_be_visible()
    expect(page.get_by_role("heading", name="Bank transfer code (SEPA)")).to_be_visible()
    page.get_by_role("button", name="Save and finish").click()
    expect(page.get_by_role("heading", name="You are ready for your first guests")).to_be_visible()

    # Settings: tables and reservation hours
    page.goto(f"{BASE}/?owner=1#settings"); page.reload()
    page.get_by_label("Number of tables").fill("6")
    expect(page.get_by_label("Restaurant with tables")).to_be_checked()
    page.get_by_role("button", name="Save settings").click()
    expect(page.get_by_text("Settings saved.")).to_be_visible()
    page.get_by_role("button", name="+ Add hours").first.click()
    page.get_by_role("button", name="Copy Monday to every day").click()
    page.get_by_role("button", name="Use this device").click()
    page.get_by_role("button", name="Save reservation settings").click()
    expect(page.get_by_text("Reservation settings saved.")).to_be_visible()
    page.evaluate("window.scrollTo(0, 0)"); page.wait_for_timeout(300)  # the sticky tab bar stays at the top
    page.screenshot(path=f"{OUT}/settings.png", full_page=True)

    # Add-ons: the page lists the groups; turning Google off hides its page under More
    page.goto(f"{BASE}/?owner=1#addons"); page.reload()
    expect(page.get_by_role("heading", name="Taking payment")).to_be_visible()
    expect(page.get_by_role("switch", name=re.compile("^Waitlist"))).to_have_attribute("aria-checked", "true")
    page.screenshot(path=f"{OUT}/addons.png", full_page=True)
    google = page.get_by_role("switch", name=re.compile("^Google"))
    google.click(); expect(google).to_have_attribute("aria-checked", "false")
    page.goto(f"{BASE}/?owner=1#manage")
    expect(page.locator(".manage-tile", has_text="Add-ons")).to_be_visible()
    expect(page.locator(".manage-tile", has_text="Google")).to_have_count(0)
    page.goto(f"{BASE}/?owner=1#addons")
    google = page.get_by_role("switch", name=re.compile("^Google"))
    google.click(); expect(google).to_have_attribute("aria-checked", "true")

    # Menu
    page.goto(f"{BASE}/?owner=1#menu"); page.reload()
    for name, cat, price in [("Tomato soup", "Starters", "5.50"), ("Risotto", "Mains", "14"), ("Tiramisu", "Desserts", "6.20")]:
        form = page.locator("form", has=page.get_by_role("heading", name="Add an item"))
        form.get_by_label("Name").fill(name); form.get_by_label("Category").fill(cat); form.get_by_label(re.compile("^Price")).fill(price)
        form.get_by_role("button", name="Add to menu").click()
        expect(page.get_by_text("Item added.")).to_be_visible()
        page.wait_for_timeout(300)
    page.get_by_role("button", name="Move Tiramisu up").click(); page.wait_for_timeout(400)
    page.screenshot(path=f"{OUT}/menu.png", full_page=True)

    me = page.evaluate("fetch('/api/me',{headers:{Authorization:'Bearer '+localStorage.getItem('tableman_token')}}).then(r=>r.json())")
    slug = me["slug"]

    # Guest at table 3 orders
    guest = browser.new_context(viewport={"width": 390, "height": 844}, is_mobile=True, has_touch=True).new_page(); watch(guest, "guest")
    guest.goto(f"{BASE}/r/{slug}?table=3#guest-menu")
    expect(guest.get_by_role("heading", name="Garden Table")).to_be_visible()
    guest.get_by_role("button", name="Add Risotto").click()
    guest.get_by_role("button", name="Add Risotto").click()
    guest.get_by_role("button", name="Add Tomato soup").click()
    guest.get_by_label("Card in person").check()
    guest.get_by_label(re.compile("Note for the kitchen")).fill("One risotto without cheese")
    guest.get_by_role("button", name="Place order").click()
    expect(guest.get_by_text(re.compile(r"Order #\d+ sent"))).to_be_visible()
    expect(guest.get_by_text("Order status")).to_be_visible()
    guest.get_by_role("button", name="Request water").click()
    expect(guest.get_by_text(re.compile("Your request was sent"))).to_be_visible()
    guest.screenshot(path=f"{OUT}/guest-order-mobile.png", full_page=True)

    # Guest books a table
    guest.goto(f"{BASE}/r/{slug}#book"); guest.reload()
    import datetime
    day = (datetime.date.today() + datetime.timedelta(days=2)).isoformat()
    guest.get_by_label("Date", exact=True).fill(day)
    guest.locator(".slot-grid button").nth(2).click()
    guest.get_by_label("Your name").fill("Ann Guest")
    guest.get_by_label("Email or phone").fill("ann@example.com")
    guest.get_by_role("button", name="Request table").click()
    expect(guest.get_by_text(re.compile("Request sent"))).to_be_visible()
    expect(guest.get_by_text("Your reservations")).to_be_visible()
    guest.screenshot(path=f"{OUT}/guest-booking-mobile.png", full_page=True)

    # A walk-in joins the waitlist
    guest.goto(f"{BASE}/r/{slug}#wait"); guest.reload()
    wait = guest.locator("#wait")
    wait.get_by_label("Name").fill("Ben")
    wait.get_by_label("How many?").fill("4")
    wait.get_by_role("button", name="Join the waitlist").click()
    expect(wait.get_by_text("You are next")).to_be_visible()
    guest.screenshot(path=f"{OUT}/guest-waitlist-mobile.png", full_page=True)

    # Owner: kitchen, floor, reservations, reports, every tab
    for tab in ["floor", "kitchen", "orders", "reservations", "manage", "service", "menu", "tables", "reports", "day", "design", "settings", "staff", "backup", "account", "checkout", "google", "payments"]:
        page.goto(f"{BASE}/?owner=1#{tab}"); page.reload(); page.wait_for_timeout(900)
        if tab in ("floor", "kitchen", "reservations", "manage", "reports", "staff"):
            page.screenshot(path=f"{OUT}/tab-{tab}.png", full_page=True)

    # Staff tell the walk-in their table is ready; the guest's page says so
    page.goto(f"{BASE}/?owner=1#waitlist"); page.reload()
    expect(page.get_by_text("1. Ben · 4 guests")).to_be_visible()
    page.get_by_label("Table for Ben").select_option("5")
    page.get_by_role("button", name="Table ready").click()
    expect(page.locator(".waitlist-called")).to_contain_text("Told their table is ready")
    expect(page.get_by_text("1 party told their table is ready.")).to_be_visible()
    page.screenshot(path=f"{OUT}/tab-waitlist.png", full_page=True)
    guest.reload()
    expect(guest.get_by_role("heading", name="Your table is ready!")).to_be_visible()
    # The start: one tile per screen. A device kept on one screen shows only that screen
    page.goto(f"{BASE}/?owner=1"); page.reload()
    expect(page.get_by_role("heading", name="What are you working on?")).to_be_visible()
    expect(page.locator(".dashboard-nav")).to_have_count(0)
    expect(page.get_by_role("heading", name="Today")).to_be_visible()
    expect(page.locator(".today-connection")).to_have_text("Connected to TableMan")
    expect(page.locator(".today-list, .today-calm").first).to_be_visible()
    page.screenshot(path=f"{OUT}/home.png", full_page=True)
    page.get_by_label(re.compile("^Keep this device on the screen I choose")).check()
    page.locator(".screen-tile", has_text="Kitchen").first.click()
    expect(page.locator(".screen-chip")).to_have_text("Kitchen")
    expect(page.locator(".dashboard-nav")).to_have_count(0)
    page.get_by_role("link", name="Screens").click()
    expect(page.get_by_text(re.compile("This device is kept on"))).to_be_visible()
    page.get_by_role("button", name="Stop keeping it there").click()
    page.goto(f"{BASE}/?owner=1#kitchen"); page.reload()
    expect(page.locator(".dashboard-nav")).to_be_visible()
    # "More": setup checklist and the management tiles
    page.goto(f"{BASE}/?owner=1#manage"); page.reload()
    expect(page.get_by_role("heading", name="Ready for service")).to_be_visible()
    expect(page.get_by_text("When you have time:")).to_be_visible()
    expect(page.locator(".manage-tile", has_text="Links & QR")).to_be_visible()
    page.locator(".manage-tile", has_text="Reports").click()
    expect(page.get_by_role("link", name="← More")).to_be_visible()
    page.goto(f"{BASE}/?owner=1#backup"); page.reload()
    expect(page.get_by_role("button", name="Save backup")).to_be_visible()
    with page.expect_download() as saved:
        page.get_by_role("button", name="Save backup").click()
    check_backup = saved.value.suggested_filename
    assert check_backup.startswith("tableman-") and check_backup.endswith(".json"), check_backup
    expect(page.get_by_text("Backup saved to your downloads.")).to_be_visible()
    expect(page.get_by_text("Last backup file saved:")).to_be_visible()
    page.goto(f"{BASE}/?owner=1#kitchen"); page.reload()
    expect(page.get_by_text("One risotto without cheese")).to_be_visible()
    expect(page.locator(".dashboard-nav .badge").first).to_be_visible()
    page.get_by_role("button", name="Accept").click(); page.wait_for_timeout(800)
    expect(page.get_by_role("button", name="Start preparing")).to_be_visible()
    # Dragging a ticket to another stage moves it, as its buttons do
    page.locator(".kitchen-ticket").first.drag_to(page.locator('[data-drop="ready"]'), source_position={"x": 12, "y": 12})
    expect(page.get_by_role("button", name="Mark served")).to_be_visible()

    page.goto(f"{BASE}/?owner=1#floor"); page.reload()
    page.get_by_role("button", name=re.compile("^Table 3,")).click()
    expect(page.get_by_role("heading", name="Open bill")).to_be_visible()
    expect(page.get_by_text("Status: occupied")).to_be_visible()
    page.screenshot(path=f"{OUT}/floor-panel.png", full_page=True)
    # An order being typed is kept on this device: it survives a reload until it is sent or dropped
    page.get_by_role("button", name=re.compile("^Add Tomato soup")).click()
    expect(page.locator(".floor-send-summary")).to_contain_text("1 item")
    page.reload()
    expect(page.get_by_role("button", name=re.compile("^Table 3,.*an order not sent yet"))).to_be_visible()
    page.get_by_role("button", name=re.compile("^Table 3,")).click()
    expect(page.get_by_text(re.compile("Not sent yet: this order was kept on this device"))).to_be_visible()
    expect(page.locator(".floor-cart")).to_contain_text("Tomato soup")
    page.get_by_role("button", name="Start over").click()
    expect(page.locator(".floor-draft-note")).to_have_count(0)
    expect(page.locator(".floor-send-summary")).to_have_text("No dishes yet")
    # Without a connection a bar says so; when it is back, "Connected again"
    page.context.set_offline(True)
    page.locator(".head-actions").get_by_role("button", name="Refresh").click()
    expect(page.locator(".connection-bar.offline")).to_contain_text("Cannot reach TableMan")
    page.context.set_offline(False)
    page.locator(".connection-bar").get_by_role("button", name="Try now").click()
    expect(page.locator(".connection-bar.back")).to_contain_text("Connected again")

    page.goto(f"{BASE}/?owner=1#reservations"); page.reload()
    # Dragging a booking onto a status or a table changes it, as its buttons and lists do
    # (the drop targets appear only once a drag has started, so the mouse moves by hand)
    def drag_booking(booking, target):
        box = booking.bounding_box()
        page.mouse.move(box["x"] + 12, box["y"] + 12); page.mouse.down()
        page.mouse.move(box["x"] + 40, box["y"] + 40, steps=4)
        drop = page.locator(f'[data-drop="{target}"]').bounding_box()
        page.mouse.move(drop["x"] + drop["width"] / 2, drop["y"] + drop["height"] / 2, steps=6); page.mouse.up()
    drag_booking(page.locator("[data-draggable]", has=page.get_by_role("button", name="Confirm")).first, "status:confirmed")
    expect(page.get_by_role("button", name="Confirm")).to_have_count(0)
    drag_booking(page.locator("[data-draggable]").first, "table:2")
    expect(page.get_by_label("Table").first).to_have_value("2")

    # Orders: a held order shows where it can go; let go elsewhere, nothing changes
    page.goto(f"{BASE}/?owner=1#orders"); page.reload()
    box = page.locator("[data-draggable]").first.bounding_box()
    page.mouse.move(box["x"] + 12, box["y"] + 12); page.mouse.down()
    page.mouse.move(box["x"] + 40, box["y"] + 40, steps=4)
    expect(page.locator('.drop-bar [data-drop="status:cancelled"]')).to_be_visible()
    page.mouse.move(box["x"] + 12, box["y"] + 12, steps=4); page.mouse.up()
    expect(page.locator(".drop-bar")).to_have_count(0)

    page.goto(f"{BASE}/?owner=1#staff"); page.reload()
    page.get_by_label("Name").fill("Sam Server"); page.get_by_label("Email").fill(f"sam-{email}")
    page.get_by_label("Temporary password").fill("sam-password-1")
    page.get_by_role("button", name="Add account").click()
    expect(page.get_by_text(re.compile("can now sign in"))).to_be_visible()

    # Staff member sees a reduced dashboard
    staff = browser.new_context(viewport={"width": 1280, "height": 900}).new_page(); watch(staff, "staff")
    staff.goto(f"{BASE}/?owner=1")
    staff.get_by_label("Email").fill(f"sam-{email}"); staff.get_by_label("Password").fill("sam-password-1")
    staff.get_by_role("button", name="Sign in").click()
    expect(staff.get_by_text(re.compile("Signed in as Sam Server"))).to_be_visible()
    expect(staff.get_by_role("heading", name="What are you working on?")).to_be_visible()
    tabs = staff.locator(".screen-tile strong").all_inner_texts()
    staff.screenshot(path=f"{OUT}/staff-dashboard.png")

    # Kitchen screen
    ks = ctx.new_page(); watch(ks, "kitchen-screen")
    ks.goto(f"{BASE}/?kitchen=1"); ks.wait_for_timeout(1200)
    ks.screenshot(path=f"{OUT}/kitchen-screen.png")

    # Checkout screen: two guests split table 3's bill; each pays in cash, staff confirm, the receipt
    # shows; staff leave with their password
    co = ctx.new_page(); watch(co, "checkout")
    co.goto(f"{BASE}/?checkout=1")
    expect(co.get_by_role("heading", name="Find your bill")).to_be_visible()
    co.get_by_role("button", name=re.compile("^Table 3")).click()
    expect(co.get_by_role("heading", name="Table 3")).to_be_visible()
    co.screenshot(path=f"{OUT}/checkout-review.png")
    co.get_by_role("button", name="Split the bill").click()
    expect(co.get_by_role("heading", name=re.compile("^Split "))).to_be_visible()
    co.screenshot(path=f"{OUT}/checkout-split.png")
    co.get_by_role("button", name=re.compile("^Pay one share")).click()
    co.get_by_role("button", name=re.compile("^Cash")).click()
    co.get_by_role("button", name="Staff: cash received").click()
    co.get_by_label("Password").fill("ui-password-1")
    co.get_by_role("button", name="Confirm").click()
    expect(co.get_by_role("heading", name="Paid. Thank you!")).to_be_visible()
    co.get_by_role("button", name="Next guest").click()
    expect(co.get_by_role("heading", name="Table 3")).to_be_visible()
    co.get_by_role("button", name=re.compile("^Pay ")).click()
    co.get_by_role("button", name=re.compile("^Cash")).click()
    co.get_by_role("button", name="Staff: cash received").click()
    co.get_by_label("Password").fill("ui-password-1")
    co.get_by_role("button", name="Confirm").click()
    expect(co.get_by_role("heading", name="Paid. Thank you!")).to_be_visible()
    expect(co.get_by_label("Receipt", exact=True)).to_be_visible()
    co.screenshot(path=f"{OUT}/checkout-paid.png")
    co.get_by_role("button", name="Staff", exact=True).click()
    co.get_by_label("Password").fill("ui-password-1")
    co.get_by_role("button", name="Leave").click()
    expect(co.get_by_role("heading", name="Garden Table")).to_be_visible()

    # A second bill with a tip, paid with a bank transfer code (SEPA GiroCode) that staff confirm
    api(page, "PUT", "/me", {"name": "Garden Table", "tables_count": 6, "tips_enabled": True})
    api(page, "PUT", "/checkout", {"bank": {"name": "Garden Table", "iban": "DE89 3704 0044 0532 0130 00"}})
    dishes = {item["name"]: item for item in api(page, "GET", "/menu")}
    api(page, "POST", "/orders", {"table_number": 2, "items": [dishes["Risotto"]["id"], dishes["Tiramisu"]["id"]]})
    co = ctx.new_page(); watch(co, "checkout-bank")
    co.goto(f"{BASE}/?checkout=1")
    co.get_by_role("button", name=re.compile("^Table 2")).click()
    co.get_by_role("button", name=re.compile("^Pay ")).click()
    expect(co.get_by_role("heading", name="Would you like to add a tip?")).to_be_visible()
    co.screenshot(path=f"{OUT}/checkout-tip.png")
    co.get_by_role("button", name=re.compile("^10 %")).click()
    co.get_by_role("button", name=re.compile("^Bank transfer")).click()
    expect(co.get_by_role("button", name="Staff: payment received")).to_be_visible()
    co.wait_for_timeout(500)
    co.screenshot(path=f"{OUT}/checkout-bank.png")
    co.get_by_role("button", name="Staff: payment received").click()
    co.get_by_label("Password").fill("ui-password-1")
    co.get_by_role("button", name="Confirm").click()
    expect(co.get_by_role("heading", name="Paid. Thank you!")).to_be_visible()

    # Who had what: two guests shared the risotto, the second also had the tiramisu; each pays their own
    api(page, "POST", "/orders", {"table_number": 5, "items": [dishes["Risotto"]["id"], dishes["Tiramisu"]["id"]]})
    co.get_by_role("button", name="Done").click()
    co.get_by_role("button", name=re.compile("^Table 5")).click()
    co.get_by_role("button", name="Split the bill").click()
    co.get_by_role("button", name="Say who had what").click()
    expect(co.get_by_role("heading", name="Who had what?")).to_be_visible()
    co.get_by_role("button", name="Everyone shared Risotto").click()
    co.get_by_role("button", name="Guest 2 had Tiramisu").click()
    co.get_by_role("button", name="Show what each of us pays").click()
    expect(co.get_by_role("heading", name="Each of you pays your own")).to_be_visible()
    risotto, tiramisu = dishes["Risotto"]["price"], dishes["Tiramisu"]["price"]
    for guest, amount in ((1, (risotto + 1) // 2), (2, risotto - (risotto + 1) // 2 + tiramisu)):
        co.get_by_role("button", name=re.compile(f"^Guest {guest}: pay")).click()
        co.get_by_role("button", name="No tip").click()
        co.get_by_role("button", name=re.compile("^Bank transfer")).click()
        expect(co.get_by_role("heading", name=re.compile(f"{amount // 100}[.,]{amount % 100:02d}"))).to_be_visible()
        co.get_by_role("button", name="Staff: payment received").click()
        co.get_by_label("Password").fill("ui-password-1")
        co.get_by_role("button", name="Confirm").click()
        expect(co.get_by_role("heading", name="Paid. Thank you!")).to_be_visible()
        expect(co.get_by_label("Receipt", exact=True)).to_contain_text("Risotto (1/2)")
        if guest == 1:
            co.get_by_role("button", name="Next guest").click()
            expect(co.locator(".guest-paid")).to_have_count(1)
    co.close()

    # A bill printed at the table carries the bank transfer code; staff settle it as a transfer
    api(page, "POST", "/orders", {"table_number": 4, "items": [dishes["Tomato soup"]["id"]]})
    page.goto(f"{BASE}/?owner=1#floor"); page.reload()
    page.get_by_role("button", name=re.compile("^Table 4,")).click()
    page.get_by_role("button", name="Print bill").click()
    expect(page.get_by_label("Bill", exact=True)).to_contain_text("Reference TB")
    expect(page.get_by_alt_text("Bank transfer code")).to_be_visible()
    page.get_by_role("button", name="Paid by bank transfer").click()
    page.get_by_role("button", name="Settle bill").click()
    expect(page.get_by_text("Bill settled. The table is marked for cleaning.")).to_be_visible()

    # End of day: table 3's bill was paid in cash, so 33.50 is expected in the drawer
    page.goto(f"{BASE}/?owner=1#day"); page.reload()
    expect(page.get_by_role("heading", name="End of day")).to_be_visible()
    page.get_by_label("Cash counted").fill("33.50")
    expect(page.get_by_text("The cash matches.")).to_be_visible()
    page.get_by_role("button", name="Close the day").click()
    expect(page.get_by_text("Day closed. Print the report to keep a copy.")).to_be_visible()
    expect(page.locator(".day-report tr", has_text="Difference")).to_contain_text("0.00")
    expect(page.get_by_text("Closed by Owner")).to_be_visible()
    # The tab bar sticks to the top of the window; scrolled down, it would sit mid-picture
    page.evaluate("window.scrollTo(0, 0)"); page.wait_for_timeout(300)
    page.screenshot(path=f"{OUT}/end-of-day.png", full_page=True)

    # Self-order kiosk: touch to start, eat here, a dish from the menu, pay at the counter, a number
    api(page, "PUT", "/addons/kiosk", {"on": True})
    ki = browser.new_context(viewport={"width": 1280, "height": 900}, has_touch=True)
    ki.add_init_script(f"localStorage.setItem('tableman_token', {token!r})")
    kiosk = ki.new_page(); watch(kiosk, "kiosk")
    kiosk.goto(f"{BASE}/?kiosk=1")
    kiosk.get_by_role("button", name=re.compile("Touch to order")).click()
    kiosk.get_by_role("button", name="Eat here").click()
    kiosk.get_by_role("button", name="Mains", exact=True).click()
    kiosk.get_by_role("button", name=re.compile("^Risotto")).click()
    expect(kiosk.get_by_role("dialog")).to_contain_text("Risotto")
    kiosk.get_by_role("button", name="More Risotto").click()
    kiosk.get_by_role("button", name=re.compile("^Add to order")).click()
    expect(kiosk.locator(".kiosk-cart")).to_contain_text("Risotto")
    kiosk.screenshot(path=f"{OUT}/kiosk-menu.png")
    kiosk.get_by_role("button", name=re.compile("^Pay ")).click()
    expect(kiosk.get_by_role("heading", name=re.compile("^How would you like to pay"))).to_be_visible()
    kiosk.get_by_role("button", name=re.compile("^Pay at the counter")).click()
    expect(kiosk.get_by_role("heading", name=re.compile(r"^Your number is \d+"))).to_be_visible()
    kiosk.screenshot(path=f"{OUT}/kiosk-number.png")
    kiosk.get_by_role("button", name="Done").click()
    expect(kiosk.get_by_role("button", name=re.compile("Touch to order"))).to_be_visible()
    number = next(o for o in api(page, "GET", "/orders") if o["source"] == "kiosk")
    assert number["status"] == "new" and number["daily_number"] and len(number["items"]) == 2, number
    # Self-checkout: a barcode typed as a scanner would, an unknown one, then pay at the counter
    api(page, "PUT", f"/menu/{dishes['Tomato soup']['id']}", {"name": "Tomato soup", "price": dishes["Tomato soup"]["price"],
                                                             "category": dishes["Tomato soup"]["category"], "barcode": "4006381333931"})
    kiosk.goto(f"{BASE}/?kiosk=scan")
    kiosk.get_by_role("button", name=re.compile("Touch to start")).click()
    expect(kiosk.get_by_role("heading", name="Scan your items")).to_be_visible()
    kiosk.get_by_label("Or type the barcode").fill("123")
    kiosk.get_by_label("Or type the barcode").press("Enter")
    expect(kiosk.locator(".checkout-message")).to_contain_text("We do not know the barcode 123")
    kiosk.get_by_label("Or type the barcode").fill("4006381333931")
    kiosk.get_by_label("Or type the barcode").press("Enter")
    expect(kiosk.locator(".kiosk-cart")).to_contain_text("Tomato soup")
    # Out of the field, as a scanner types wherever the screen is; a click could land on the field's label.
    kiosk.evaluate("document.activeElement.blur()")
    kiosk.keyboard.type("4006381333931", delay=10); kiosk.keyboard.press("Enter")  # a USB scanner types like a keyboard
    expect(kiosk.locator(".kiosk-lines .stepper strong")).to_have_text("2")
    kiosk.screenshot(path=f"{OUT}/self-checkout.png")
    kiosk.get_by_role("button", name=re.compile("^Pay ")).click()
    kiosk.get_by_role("button", name=re.compile("^Pay at the counter")).click()
    expect(kiosk.get_by_role("heading", name=re.compile(r"^Your number is \d+"))).to_be_visible()
    ki.close()
    api(page, "PUT", "/addons/kiosk", {"on": False})

    # Guest page designs: more dishes with descriptions and photos, then each layout on a phone
    descriptions = {"Tomato soup": "Slow-roasted tomatoes, basil and a swirl of cream.", "Risotto": "Carnaroli rice, wild mushrooms, parmesan and thyme.",
                    "Tiramisu": "Mascarpone, espresso-soaked sponge and cocoa."}
    for name, description in descriptions.items():
        item = dishes[name]
        api(page, "PUT", f"/menu/{item['id']}", {"name": name, "description": description, "price": item["price"], "category": item["category"], "allergens": item.get("allergens")})
    for name, category, price, description in [("Bruschetta", "Starters", 650, "Grilled sourdough, cherry tomatoes and garlic."),
                                                ("Lemon tart", "Desserts", 580, "Sharp lemon curd in a buttery crust."),
                                                ("Iced tea", "Drinks", 350, "Brewed in the house, with lemon and mint.")]:
        dishes[name] = api(page, "POST", "/menu", {"name": name, "price": price, "category": category, "description": description})
    pictures = {"Tomato soup": ((196, 162, 116), (196, 66, 38), [(246, 238, 220), (72, 128, 58)]),
                "Risotto": ((62, 92, 82), (236, 218, 168), [(92, 70, 48), (78, 136, 64), (250, 244, 226)]),
                "Tiramisu": ((148, 62, 56), (122, 82, 56), [(78, 50, 34), (236, 224, 202)]),
                "Bruschetta": ((226, 214, 192), (214, 160, 92), [(206, 48, 38), (62, 128, 58)]),
                "Lemon tart": ((88, 110, 150), (244, 212, 84), [(250, 250, 238), (230, 176, 60)]),
                "Iced tea": ((186, 212, 196), (186, 106, 48), [(250, 228, 120), (236, 248, 250)])}
    for seed, (name, (cloth, food, garnish)) in enumerate(pictures.items()):
        upload_photo(page, dishes[name]["id"], dish_png(cloth, food, garnish, seed))
    phone = browser.new_context(viewport={"width": 390, "height": 844}, is_mobile=True, has_touch=True, device_scale_factor=2)
    for layout, style, colour in [("menu", "bistro", "#594638"), ("gallery", "peach", "#a65838"), ("bold", "charcoal", "#2a2e33"), ("minimal", "sky", "#2f6496")]:
        api(page, "PUT", "/design", {"hero_style": style, "guest_layout": layout, "hero_color": colour,
                                     "hero_message": "Seasonal plates, made to share. Order from your table."})
        view = phone.new_page(); watch(view, f"guest-{layout}")
        view.goto(f"{BASE}/r/{slug}?table=4")
        expect(view.get_by_role("heading", name="Garden Table")).to_be_visible()
        view.wait_for_timeout(800)
        view.screenshot(path=f"{OUT}/guest-layout-{layout}.png")
        view.close()
    phone.close()
    page.goto(f"{BASE}/?owner=1#design"); page.reload()
    # The full lists of colours and page looks are under "More designs" (open when one is in use)
    more = page.locator("details.more-designs")
    if not more.evaluate("e => e.open"): more.locator("summary").click()
    page.locator(".preset-option", has_text="Large dish photos").click()
    page.locator(".preset-option", has_text="Dark blue and starry").click()
    page.evaluate("window.scrollTo(0, 0)"); page.wait_for_timeout(400)
    page.screenshot(path=f"{OUT}/design.png", full_page=True)
    # The brand kit: a starting point fills in the restaurant's own colour, which the guest page then uses
    page.get_by_role("button", name="Pizzeria", exact=True).click()
    page.get_by_role("button", name="Save brand kit", exact=True).click()
    expect(page.get_by_text("Brand kit saved")).to_be_visible()
    page.goto(f"{BASE}/r/{slug}")
    expect(page.locator(".guest.theme-custom")).to_be_visible()

    page.goto(f"{BASE}/"); page.wait_for_timeout(500); page.screenshot(path=f"{OUT}/landing.png")
    print("staff tabs:", [re.sub(r"\d+$", "", t).strip() for t in tabs])
    browser.close()

print("ERRORS:" if errors else "No browser errors.")
for e in errors: print(" ", e)
print("UI flow completed")
sys.exit(1 if errors else 0)
