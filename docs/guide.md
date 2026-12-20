---
title: Using TableMan
description: Set up your restaurant in TableMan and run service from the dashboard.
---

# Using TableMan

This guide follows a restaurant from setup to the end of an evening. You can try every step in the [online demo](demo/) first. If TableMan is not installed yet, start with [Install TableMan](install.md).

## Set up your restaurant

Sign in and open the dashboard. The four buttons along the top (**Tables**, **Kitchen**, **Orders**, **Bookings**) are for service. Everything else is under **More**, together with a **Ready for service** checklist that ticks itself off as you go. Do these once, in order:

1. **More → Settings → Restaurant.** Your restaurant's name, number of tables, country, currency and how guests pay (cash, card in person). Under **What guests can do on your guest page**, choose whether guests may order from their phone, book a table online and ask for delivery. Turn off what you don't offer; guests then just see your menu, or no booking form. Add your Google review link if you want guests to see a "Review us on Google" button.
2. **More → Settings → Opening hours and reservations.** Your time zone (click **Use this device**), how long a table is kept per booking (for example 90 minutes), and how many seats you give to reservations. Add opening hours for each day, or use **Copy Monday to every day**. Tick automatic confirmation if bookings that fit should be confirmed without you checking them.
3. **Menu.** Add your dishes with a category (such as Starters, Mains, Drinks), price, description, allergens and an optional photo. Use the arrows to set the order guests see.
4. **Guest page.** Choose a colour style, a welcome message and an optional title photo. Click **View guest page** to see it as guests will.
5. **More → Links & QR.** Print the table QR codes and put one on each table. Share the restaurant link on your website or social media for takeaway orders and bookings.
6. **More → Team.** Add an account for each person, so everyone signs in with their own email and password. To get TableMan onto their phone or tablet, they scan the QR code at the top of **Links & QR**, sign in, and add it to the home screen.

### Who can do what

| | Staff | Manager | Owner |
| --- | :---: | :---: | :---: |
| Tables, kitchen, requests, orders, payments and reservations | ✓ | ✓ | ✓ |
| Mark dishes sold out | ✓ | ✓ | ✓ |
| Edit the menu, guest page and settings | | ✓ | ✓ |
| Reports, links and QR codes | | ✓ | ✓ |
| Team accounts, delete the restaurant | | | ✓ |

## During service

![The Tables screen](screenshots/tables.png)

### Tables

The **Tables** screen shows every table and its status: available, occupied, reserved or cleaning. A table shows how many orders are open, how much is unpaid and whether a guest is waiting for something. A confirmed booking in the next three hours appears on its table.

Tap a table to:

- **Change its status**, for example to cleaning after guests leave, then back to available.
- **Take an order:** tap dishes to add them, add a kitchen note, and send it to the kitchen.
- **See the open bill** and **settle it** in cash, by card or another way. Settling marks every open order as paid, finishes orders that were served, closes the table's requests and marks the table for cleaning.

### Kitchen

![The kitchen board](screenshots/kitchen.png)

The **Kitchen** board lists tickets by stage. Tap the button on a ticket to move it on: **Accept**, **Start preparing**, **Mark ready**, **Mark served**. Tickets older than 20 minutes are highlighted. New orders can be rejected while they are still new.

For a screen in the kitchen, open the address with `/?kitchen=1` on the end, for example `http://192.168.1.20:8080/?kitchen=1`, or click **Kitchen screen** in the dashboard.

Click **Turn on sound alerts** at the top of the dashboard to hear a chime for each new order or guest request. The tab title also counts what is waiting.

### Service requests

Guests at a table can ask for **assistance**, **water** or **the bill** from their phone. Requests appear at the top of the **Tables** screen and as a dot on the table. The full list is under **More → Table requests**. Mark them done when handled.

### Orders

**Orders** lists recent orders with their items, type (table, eat in, takeaway or delivery), status and payment. Delivery orders show the guest's name, phone and address. You can mark single orders paid or unpaid here, for example for takeaway orders paid at the counter.

### Sold out

When a dish runs out, open **Menu** and click **Mark sold out**. Guests can no longer order it until you mark it available again.

## How guests order

![A guest ordering on their phone](screenshots/guest-order.png)

1. The guest scans the QR code on their table with the phone camera. The menu opens with their table number already set.
2. They add dishes, write a note for the kitchen if they like, choose how they will pay and send the order.
3. The order appears on the kitchen board straight away. The guest's phone shows its progress: received, accepted, being prepared, ready.
4. They can call for water, assistance or the bill from the same page.

From your restaurant link (without a table), guests choose **eat in**, **takeaway** or, if enabled, **delivery** with their contact details.

Guests normally pay at the table or counter, and staff record the payment. If the owner has connected Stripe, Mollie or PayPal (below), guests can also choose **Pay online now**. At the counter, guests can also pay by themselves on the [checkout screen](#checkout-screen).

## Online payments

Under **More → Payments**, the owner connects the restaurant's own payment account, so guests can pay when they order. The money goes straight to that account; TableMan never sees card details. Guests pay online with one account at a time; turning one on turns the others off.

| Account | Good for | What you enter |
|---|---|---|
| [Stripe](https://stripe.com) | Most countries: cards, Apple Pay, Google Pay, WeChat Pay, Alipay, PayNow, iDEAL, Klarna and more | The secret key (`sk_…`) |
| [Mollie](https://www.mollie.com) | Europe: cards, iDEAL, Bancontact, TWINT, Klarna, EPS, PayPal | The API key (`live_…` or `test_…`) |
| [PayPal](https://developer.paypal.com) | PayPal accounts, and cards on PayPal's page | The client ID and secret of an app under **Apps & Credentials**; sandbox apps are recognised as test mode |
| [Razorpay](https://razorpay.com) | India: UPI (Google Pay, PhonePe, Paytm), cards, net banking, wallets | The key ID (`rzp_…`) and key secret, under **Account & Settings → API Keys** |
| [Mercado Pago](https://www.mercadopago.com/developers) | Latin America: cards, Pix, Mercado Pago accounts and local methods | The access token of a Checkout Pro application (`APP_USR-…`, or `TEST-…` to test) |
| [Paystack](https://paystack.com) | Nigeria, Ghana, South Africa, Kenya: cards, bank transfer, USSD, mobile money | The secret key (`sk_live_…` or `sk_test_…`); Paystack emails its receipts for these payments to the restaurant's email address |

For Stripe:

1. Create a Stripe account, or sign in.
2. In Stripe's **Payment methods** settings, turn on what your guests use: cards, Apple Pay and Google Pay, and local methods such as WeChat Pay, Alipay, iDEAL, Bancontact, BLIK or Klarna. Guests see the ones that fit their country and currency.
3. Copy the secret key from **Developers → API keys** and paste it into **Connect Stripe**. Try it first with a test key (`sk_test_…`) and the test card 4242 4242 4242 4242, then connect your live key.

A guest who chooses **Pay online now** goes to the provider's payment page and then back to your guest page. The kitchen gets the order once it is paid, marked **Paid · online**. Until then it is shown as **Waiting for online payment** under **Orders**, and the guest can press **Pay now** to try again. Orders not paid within 35 minutes are cancelled. Refunds are made in the provider's dashboard.

Keys stay on the TableMan computer and are not part of backup files, so connect the account again after restoring on a new computer. The guest's phone must reach TableMan, on your Wi-Fi or through a public address (see [Guests outside the restaurant](online.md)).

## Card readers

Staff can charge a bill on a card reader from TableMan, so nobody types the amount on the reader. TableMan works with the restaurant's own readers from **Stripe** (Stripe Reader S700, BBPOS WisePOS E) and **SumUp** (SumUp Solo).

**Set up once (owner), under More → Payments:**

1. Connect the account the reader belongs to. Stripe uses the same secret key as online payments. For SumUp, create an API key at [me.sumup.com](https://me.sumup.com) under **Settings → For developers → API keys**, and copy your merchant code from your SumUp profile.
2. Under **Card readers → Pair a reader**, choose the account and enter the code the reader shows. On a SumUp Solo, open **Connections → API → Connect** to see it; the code works for five minutes. A Stripe reader needs a location in your Stripe dashboard (**Terminal → Locations**) first. Give each reader a name, such as "Counter".

**During service:** open a table and, under its open bill, press **Charge on Counter** (or choose another reader). The amount appears on the reader, and the guest taps, inserts or swipes the card. When the payment goes through, TableMan marks the orders paid by card and, once the whole bill is paid, marks the table for cleaning, as **Paid by card** does. Orders added while the guest pays stay on the bill. A declined card is shown on the screen; charge again or settle another way. **Cancel** stops the payment on the reader. Single orders, such as takeaways, have a **Card reader** button under **Orders**.

TableMan asks Stripe or SumUp for the result every few seconds, and keeps checking in the background if the screen is closed, so the reader and TableMan only need the internet, no other setup.

**Trying it without a reader:** with a Stripe test key (`sk_test_…`), pair the code `simulated-wpe` to add a simulated reader. Charging it shows **Simulate card tap**. For SumUp, the [Virtual Solo](https://virtual-solo.sumup.com) gives a code to pair and takes the payment in your browser.

## Checkout screen

A touch screen at the counter where guests pay by themselves, like a supermarket self-checkout. Set it up under **More → Checkout screen**, then tap **Open the checkout screen** on a tablet facing the guests, and **Full screen**.

1. The guest taps their table, or types their order number.
2. They check the items and the total, and tap **Pay**, or **Split the bill** (see below).
3. They choose a way to pay, and pay:
   - **Card**: the amount goes to the card reader (see [Card readers](#card-readers)); they tap, insert or swipe the card, phone or watch.
   - **WeChat Pay**, **PayNow · PayLah!**: a code on the screen, which they scan with WeChat, PayLah! or their bank's app.
   - **Alipay**, **GrabPay**, **iDEAL**, **Bancontact**, **TWINT**, **Klarna**, **PayPal**, **UPI** (Razorpay), **Mercado Pago**, **card, bank or mobile money** (Paystack), **Card on your phone**: a code that opens the payment page on their phone. After paying, the phone shows their receipt.
   - **Cash**: they pay at the counter, and a member of staff taps **Staff: cash received** and enters their password. Settling the table on another tablet works too.
4. The screen shows **Paid. Thank you!** with the receipt: **Print receipt**, or scan the code for the receipt on the phone.

**Splitting the bill:** after **Split the bill**, guests choose:

![Splitting the bill at the checkout screen](screenshots/checkout-split.png)

- **Equal shares**: set the number of people; the first guest pays one share. The rest of the bill stays open.
- **Pay for your items**: each guest picks their own dishes and pays for those.

After each payment the screen shows what is still to pay; the next guest taps **Next guest** and pays the rest, another share or their own items. Mixing works too: two guests pay for their dishes, then the rest is shared. Only one split payment for a bill can be open at a time. On the Tables screen the bill shows what is already paid.

The ways to pay depend on the restaurant's currency and the accounts connected under **Payments**; for example PayNow and GrabPay need Singapore dollars and a Singapore Stripe account, TWINT Swiss francs, iDEAL and Bancontact euros, Razorpay rupees, Mercado Pago Latin American currencies, Paystack naira, cedis, rand or shillings. Methods from Stripe must also be turned on in the Stripe dashboard (**Settings → Payment methods**). Untick the ones you do not want on the screen.

**Receipts:** **Print receipt** uses the tablet's print dialog, with a layout for narrow receipt paper. A network receipt printer (most thermal printers with a network port, ESC/POS) can print straight from TableMan: enter its address, such as `192.168.1.50`, under **Receipt printer**. Such printers print letters A–Z best; use the print dialog for names in other scripts.

The screen goes back to the start after two minutes without a touch. To leave it, tap **Staff** and enter your password.

## Waitlist

For walk-ins when every table is taken. Under **More → Settings**, tick **Join a waitlist when all tables are taken**, then print the **Waitlist code for the door** from **More → Links & QR** and put it by the door.

1. Guests scan the code, enter their name and party size, and optionally a phone number or email address.
2. Their phone shows how many parties are ahead of them. Staff see the list under **Waitlist** (next to Bookings), and can add guests who did not scan the code.
3. When a table is free, choose it and tap **Table ready**. The guest's page says **Your table is ready!** and the phone vibrates; with an email address and email set up, they also get an email. **Tell again** repeats the call.
4. Tap **Seated** when they sit down, or **Remove** if they leave. Guests can also leave the list from their phone.

The list starts fresh each day: parties waiting for more than 12 hours are dropped.

## Bookings

![A guest booking a table](screenshots/guest-booking.png)

Guests open the **Reservations** part of your guest page, choose the party size and date, and see the free times. A time is offered only when the whole booking fits within opening hours and enough seats are free.

New requests appear under **Bookings** in the dashboard as **pending**, unless automatic confirmation is on. Click **Confirm** or **Decline** on a pending request. The status list on each booking also marks it **seated** when the guests arrive, **no-show** if they don't come, or **cancelled**. Assign a table to a booking so it shows on the Tables screen. Bookings for the same table that overlap are marked, because the seat count alone does not stop two parties getting one table.

Use **Add a booking** for bookings taken by phone or in person. These are saved as confirmed.

If the guest gave an email address and email is set up, they receive an email when they book and when you confirm, decline or cancel. Each email has a private link where they can see the booking and cancel it. You receive an email for each new request and each cancellation.

## After service: reports

**Reports** shows any date range, the last 30 days by default:

- Revenue from completed orders, how much was recorded as paid, and the average order.
- Revenue for each day, the ten best-selling dishes, and orders by type and status.
- Reservations, guests and no-shows, and how many table requests there were.

Click **Export orders (CSV)** to download every order in the range as a spreadsheet for your accountant.

### End of day

**More → End of day** (managers and owners) shows one day's takings:

- Sales by way of payment: cash, card, online and app payments, other, and paid orders without a recorded method. Split bills count each share under its own method.
- Bills still open, and the best-selling dishes of the day.
- **Expected cash**: the cash taken that day.

Count the cash in the drawer (minus the float you started with), enter it under **Cash counted** with a note if needed, and tap **Close the day**. The report shows the difference, and who closed the day. **Save the new count** replaces it. **Print or save as PDF** prints the day report through the tablet's print dialog; **Print on the receipt printer** appears when one is set under **Checkout screen**.

## Menu in other languages

Under **Menu → Menu in other languages**, choose the language your menu is written in and up to eight more. Then each dish in the menu editor has a section per language for its name, description and allergens, and the language table gives each category a name. Dishes still to translate are marked in the menu list.

Guests see a language switch at the top of the menu, and get their phone's language first when the menu has it. Anything not yet translated shows in your own language. Arabic, Hebrew, Persian and Urdu menus read from right to left.

## Google

Guests often find a restaurant on Google Search and Maps first. With a free [Google Business Profile](https://www.google.com/business/), the **Menu**, **Reserve a table** and **Order online** buttons there can open your TableMan pages: no commission, and the orders and bookings arrive in TableMan. **More → Google** walks through it and ticks off what is done:

1. **A public address.** Google needs a link that works from anywhere and doesn't change: your own domain through the TableMan window (see [Guests outside the restaurant](online.md#your-own-address)). The free quick link changes on every start, so it isn't suitable for Google.
2. **Your details.** Under **Settings → Details for Google**, enter your address, phone and kind of food. TableMan puts them, with your menu, prices and opening hours, into your guest page in the format Google reads ([schema.org](https://schema.org/Restaurant)). Shared links in messaging apps then also show your restaurant's name, welcome message and title photo.
3. **Your links in Google.** In your Business Profile, choose **Edit profile**, then **Add link** for the menu, bookings and food ordering, and paste the links from **More → Google**. ([Google's help](https://support.google.com/business/answer/6218037); the names vary a little by country.)
4. **Your menu on Google.** Google can also show dishes and prices in the profile's **Menu** tab. Enter them in Google's menu editor; **Copy menu as text** gives you the current menu to work from.
5. **Reviews.** In your Business Profile, choose **Ask for reviews**, copy the link and paste it as the **Google review link** in Settings. Guests then see **Review us on Google** on your guest page, are asked for a review once they have paid, and get a review code on their receipt and on the checkout screen. **Print a review card** prints the code for tables or the counter.
6. **Google Search Console** (free). Add your guest page as a **URL prefix** property at [search.google.com/search-console](https://search.google.com/search-console), choose the **HTML tag** check and paste the tag under **Settings → Details for Google**, then press **Verify**. Under **Sitemaps**, submit `sitemap.xml` at your public address. Search Console then shows how guests find you and lets you ask Google to read the page again after a change.

With an address filled in, the guest page also has a **Directions** link that opens Google Maps.

All of this is free and needs no approval. Booking and ordering *inside* Google, without leaving Google, and changing the profile from TableMan, need approval from Google as a partner; TableMan does not use them.

## Your account

Under **More → Account**, change your password. Changing it signs you out on every other device. The owner can also delete the restaurant and all its data there (**Delete account**). This cannot be undone, so save a backup first (**More → Backup**).

## Backup

Under **More → Backup**, the owner saves the whole restaurant to one file: settings, guest page, menu and photos, team, orders, bookings and opening hours. Do it every week and keep the file away from the TableMan computer. **Restore a backup** on the same page replaces everything in the restaurant with a saved file, for example on a new computer. Team members then sign in again; your own sign-in stays as it is.

## Tips for tablets

- Add TableMan to the tablet's home screen so it opens full screen.
- Give each staff member their own account. Signing out on a shared tablet takes one tap.
- Keep the tablet charging at the counter, and set its screen to stay on longer during service.
