"""Browser test for a running TableMan server, run by the Checks workflow on GitHub.

Usage: python docs/scripts/ui_test.py <base_url>     (screenshots go to $SCREENSHOTS)

Like the smoke test, it creates data, so do not point it at a restaurant in use.
"""
import os, re, sys, uuid
from playwright.sync_api import sync_playwright, expect

BASE = (sys.argv[1] if len(sys.argv) > 1 else "http://localhost:8080").rstrip("/")
OUT = os.environ.get("SCREENSHOTS", ".cache/ui-screenshots")
os.makedirs(OUT, exist_ok=True)
errors = []

def watch(page, label):
    page.on("pageerror", lambda e: errors.append(f"[{label}] pageerror: {e}"))
    page.on("console", lambda m: m.type == "error" and "fonts.g" not in m.text and errors.append(f"[{label}] console: {m.text}"))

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
    token = page.evaluate("localStorage.getItem('tablelane_token')")

    # Settings: tables and reservation hours
    page.goto(f"{BASE}/?owner=1#settings"); page.reload()
    page.get_by_label("Number of tables").fill("6")
    page.get_by_label("Join a waitlist").check()
    page.get_by_role("button", name="Save settings").click()
    expect(page.get_by_text("Settings saved.")).to_be_visible()
    page.get_by_role("button", name="+ Add hours").first.click()
    page.get_by_role("button", name="Copy Monday to every day").click()
    page.get_by_role("button", name="Use this device").click()
    page.get_by_role("button", name="Save reservation settings").click()
    expect(page.get_by_text("Reservation settings saved.")).to_be_visible()
    page.screenshot(path=f"{OUT}/settings.png", full_page=True)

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

    me = page.evaluate("fetch('/api/me',{headers:{Authorization:'Bearer '+localStorage.getItem('tablelane_token')}}).then(r=>r.json())")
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
    # "More": setup checklist and the management tiles
    page.goto(f"{BASE}/?owner=1#manage"); page.reload()
    expect(page.get_by_role("heading", name="Ready for service")).to_be_visible()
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
    page.goto(f"{BASE}/?owner=1#kitchen"); page.reload()
    expect(page.get_by_text("One risotto without cheese")).to_be_visible()
    expect(page.locator(".dashboard-nav .badge").first).to_be_visible()
    page.get_by_role("button", name="Accept").click(); page.wait_for_timeout(800)
    expect(page.get_by_role("button", name="Start preparing")).to_be_visible()

    page.goto(f"{BASE}/?owner=1#floor"); page.reload()
    page.get_by_role("button", name=re.compile("^Table 3,")).click()
    expect(page.get_by_role("heading", name="Open bill")).to_be_visible()
    expect(page.get_by_text("Status: occupied")).to_be_visible()
    page.screenshot(path=f"{OUT}/floor-panel.png", full_page=True)

    page.goto(f"{BASE}/?owner=1#reservations"); page.reload()
    page.get_by_role("button", name="Confirm").click(); page.wait_for_timeout(600)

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
    tabs = staff.locator(".dashboard-nav a").all_inner_texts()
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

    page.goto(f"{BASE}/"); page.wait_for_timeout(500); page.screenshot(path=f"{OUT}/landing.png")
    print("staff tabs:", [re.sub(r"\d+$", "", t).strip() for t in tabs])
    browser.close()

print("ERRORS:" if errors else "No browser errors.")
for e in errors: print(" ", e)
print("UI flow completed")
sys.exit(1 if errors else 0)
