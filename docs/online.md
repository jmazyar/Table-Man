---
title: Guests outside the restaurant
description: Your options for letting guests order, book and pay, from the table or from home, starting with the free ones.
---

# Guests outside the restaurant

## In the restaurant: nothing to set up

While TableMan runs, everyone on your Wi-Fi can use it straight away:

- **Guests** scan the QR code on their table with the phone camera. They see the menu, order, call staff and, if you connected a payment account, pay online.
- **Staff** scan the code in the TableMan window once, sign in and add TableMan to the home screen. They take orders, see the kitchen board and settle bills.

Nothing goes over the internet for this, and service keeps going if the internet is down. Only paying online and card readers need the internet, because the payment goes through your payment provider. If guests use a separate guest Wi-Fi, check that it reaches the TableMan computer (see [Guest Wi-Fi](install.md#guest-wi-fi)).

## From anywhere: your options

Guests at home or on mobile data cannot reach the computer in your restaurant. To take their orders, bookings and payments, TableMan needs a **public address**: an `https://` link that works from anywhere. The options, free ones first:

| Option | Cost | What you do | Address |
| --- | --- | --- | --- |
| [Go online button](#go-online-button) (for trying out) | Free | Press one button | Random, new on every start, no guarantee |
| [Your own address](#your-own-address) | Free Cloudflare account, plus a domain at about €10 a year | 30 minutes, once | Fixed, such as `order.your-restaurant.com` |
| [An address you set up another way](#an-address-you-set-up-another-way) | Depends on the service | Varies | Fixed |
| [Rented server](#rented-server) | About €5 a month, plus a domain | An afternoon, with some technical help | Fixed |
| [Other services](#other-services) | Paid plans | Varies | Varies |

In every option your data stays where TableMan runs, and guests pay through your own payment account (see [Online payments](guide.md#online-payments)).

## Go online button

In the TableMan window, press **Go online** under **Guests outside the restaurant**. That is all: no account, no settings, nothing to install.

**This is a trial link.** It is the quickest way to try ordering from outside, but it changes on every start and Cloudflare gives no guarantee that it stays up, so the dashboard and the TableMan window call it a trial link. For the link you print, put on Google or run your restaurant on, use [your own address](#your-own-address).

The first time, TableMan downloads Cloudflare's tunnel program (about 40 MB) into its data folder and checks it against Cloudflare's published checksum. After a few seconds the window shows your online link, such as `https://calm-river-words.trycloudflare.com/r/your-restaurant`. **Copy link** copies it; the dashboard shows it too, under **More → Links & QR**.

How it works: [Cloudflare Tunnel](https://developers.cloudflare.com/tunnel/) connects the TableMan computer to Cloudflare, which forwards guests' visits to it. The computer makes the connection itself, so nothing changes in your router and nothing on your network is opened to the internet.

Good to know:

- **The link changes every time TableMan starts.** Share it for the day, for example in a social media post, but don't print it. Your table QR codes keep working on your Wi-Fi as before.
- It works while TableMan runs and the computer is awake. TableMan remembers that it was online and goes online again when it starts.
- Cloudflare offers these quick links free and without a guarantee that they stay up. For a lasting address, use your own (below).
- **Go offline** ends it at any time.

## Your own address

The same tunnel with a free Cloudflare account and your own domain name gives an address that never changes, so you can print it on menus and flyers and add it to your Google profile.

**What you need:** a domain name, such as `your-restaurant.com`. You can buy one from [Cloudflare Registrar](https://www.cloudflare.com/products/registrar/) at cost, usually about €10 a year, or use one you already have by moving its DNS to Cloudflare (Cloudflare's setup explains how).

1. Create a free account at [cloudflare.com](https://dash.cloudflare.com/sign-up) and add your domain.
2. In the Cloudflare dashboard, open **Zero Trust → Networks → Tunnels** and create a tunnel of type **Cloudflared**. Name it after your restaurant. (Cloudflare sometimes renames these menus; its [tunnel guide](https://developers.cloudflare.com/tunnel/setup/) has the current steps.)
3. Cloudflare shows install commands that contain a long **token**. Don't run them: TableMan runs the tunnel itself. Copy only the token, the long code after `--token`.
4. Add a **public hostname**, for example the subdomain `order` on `your-restaurant.com`, with service type **HTTP** and URL `127.0.0.1:8080` (or the port you set for TableMan).
5. In the TableMan window, click **Own address…**, choose **Cloudflare tunnel**, paste the token, then enter the address, such as `order.your-restaurant.com`.

TableMan goes online at your address, and emails link to it. To use it in printed table codes too, start TableMan with `PUBLIC_URL=https://order.your-restaurant.com` (see [Settings](install.md#settings)) and print the codes again.

Keep the token private: anyone who has it can connect a computer to your address. If it leaks, delete the tunnel in Cloudflare and create a new one. To go back to free quick links, click **Own address…**, choose **Cloudflare tunnel** and leave the token empty.

## An address you set up another way

Not using Cloudflare? If you already make this computer reachable another way, TableMan can use that address instead:

- **Another tunnel service,** such as [ngrok](https://ngrok.com/) or [Tailscale Funnel](https://tailscale.com/docs/features/tailscale-funnel) (see [Other services](#other-services) for their catches).
- **Your router and a free subdomain,** such as one from [DuckDNS](https://www.duckdns.org/) or [No-IP](https://www.noip.com/): the router forwards visits to this computer, and a proxy such as [Caddy](https://caddyserver.com/) adds https. This needs a router and an internet connection that allow it; see the notes on port forwarding under [Other services](#other-services).
- **Your own domain at another company,** with their tunnel or proxy pointing at this computer.

Point it at the address shown in the TableMan window under **Tablets and phones** (or at `http://127.0.0.1:8080` for a tunnel program on the same computer). Then click **Own address…**, choose **Something else** and enter the address, such as `https://myplace.duckdns.org`. It must start with `https://`: phones and payment services need a secure address.

TableMan runs nothing extra for this. Every few minutes it checks that the address reaches it and says so in the window. Some routers don't let a computer reach its own public address, so if the window says it could not, try the address on a phone using mobile data. To go back to free quick links, click **Own address…**, choose **Something else** and leave the address empty.

## Rented server

Instead of the restaurant computer, TableMan can run on a small rented server (a "VPS") from a hosting company, for about €5 a month. It is always on with a fixed address, even when the restaurant computer is off. Tablets then reach TableMan over the internet, so service needs a working internet connection.

Use the `tableman-linux-x64-server` download and put [Caddy](https://caddyserver.com/) in front of it for HTTPS. [Online access](install.md#online-access) in the install guide has the steps. Move your restaurant there with **More → Backup**.

Choose this if you are comfortable with a Linux server, or have someone who is.

## Other services

These also give a public address, but each has a catch for a restaurant:

- **[Tailscale Funnel](https://tailscale.com/docs/features/tailscale-funnel)** gives a fixed `….ts.net` address without buying a domain. It needs the Tailscale app installed, and Tailscale's free plan is for [non-commercial use](https://tailscale.com/pricing), so a restaurant needs a paid plan.
- **[ngrok](https://ngrok.com/)** works like the Go online button, but on the free plan every visitor first sees an [ngrok warning page](https://ngrok.com/docs/faq/browser-warning) before your menu. Only a paid plan is suitable for guests.
- **Opening a port on your router** ("port forwarding") is not recommended. Many internet connections don't allow it, the address changes, you need your own HTTPS certificate, and it exposes the computer directly to the internet.

## Before you go online

Going online makes the whole of TableMan reachable, including the staff sign-in:

- Use strong passwords for every team account, and remove accounts of people who have left (**More → Team**).
- Create your restaurant before going online. After that, nobody can create another restaurant through the online address: new ones come only from your own network (see `OPEN_REGISTRATION` under [Settings](install.md#settings)).
- Save a backup (**More → Backup**) and keep copies away from the computer.
- Keep the computer on during opening hours, with sleep turned off.
- Try the whole path once on your phone, on mobile data: open the menu, order, pay with a test payment (such as a Stripe test key and card) and see the order reach the kitchen.
