//! The checkout screen: a touch screen at the counter where guests find their table or order,
//! review the bill, choose how to pay and get a receipt, like a supermarket's self-checkout.
//!
//! The methods offered depend on the restaurant's currency and on the accounts it connected
//! (payments.rs): a card reader, WeChat Pay or PayNow codes that the guest's app scans straight
//! from the screen, a code that opens a payment page on the guest's phone (Alipay, GrabPay,
//! iDEAL, TWINT, PayPal, UPI through Razorpay, Mercado Pago, Paystack and more), or cash that a
//! member of staff confirms, or a bank transfer code for the restaurant's own account (bankqr.rs)
//! that staff confirm the same way, with no provider fees. The payments
//! themselves are bill payments of terminals.rs. Receipts are printed through the browser or sent
//! to a network receipt printer, and every payment has a receipt page the guest can open by QR.
//!
//! A bill can be split: each guest pays an equal share of what is left, or the items they had.
//! A part payment's `split` says what it covers, and `orders.paid_part` keeps what each order has
//! received in parts until it is paid off.
//!
//! Receipts show the tax included in the prices and any tip, which is added to what the guest
//! pays but not to the bill.

use std::time::Duration;

use axum::{
    extract::{Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{TimeZone, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;

use crate::{
    auth::{AuthUser, Role},
    db::*,
    error::*,
    util::*,
    St,
};

/// How the guest pays with a method.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// On a card reader.
    Reader,
    /// The guest's app scans a code shown on the screen.
    Scan,
    /// The code opens a payment page on the guest's phone.
    Phone,
    /// At the counter; staff confirm it.
    Cash,
    /// A bank transfer code for the restaurant's own account; staff confirm the money arrived.
    Transfer,
}

impl Kind {
    fn id(self) -> &'static str {
        match self {
            Kind::Reader => "reader",
            Kind::Scan => "scan",
            Kind::Phone => "phone",
            Kind::Cash => "cash",
            Kind::Transfer => "transfer",
        }
    }
}

pub struct Method {
    /// "card", "cash", or "<provider>:<the provider's name for the method>".
    pub id: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    /// The currencies it takes; empty for all of TableMan's.
    pub currencies: &'static [&'static str],
    /// What the guest does, shown under the code.
    pub hint: &'static str,
}

const ALL: &[&str] = &[];
const PHONE: &str = "Scan this code with your phone's camera and pay on the page that opens.";

/// Every method the checkout screen knows, in the order shown. A method offered by two connected
/// providers (such as iDEAL through Stripe and Mollie) is shown once.
pub const METHODS: &[Method] = &[
    Method { id: "card", label: "Card", kind: Kind::Reader, currencies: ALL, hint: "Tap, insert or swipe your card, phone or watch on the card reader." },
    // Codes for the restaurant's own bank account: free of fees, confirmed by staff.
    Method { id: "bank:epc", label: "Bank transfer", kind: Kind::Transfer, currencies: &["EUR"], hint: "Scan this code in your banking app. The account, amount and reference are filled in." },
    Method { id: "bank:paynow", label: "PayNow", kind: Kind::Transfer, currencies: &["SGD"], hint: "Scan this code with PayLah!, your bank's app or any PayNow app." },
    Method { id: "bank:upi", label: "UPI", kind: Kind::Transfer, currencies: &["INR"], hint: "Scan this code with any UPI app: Google Pay, PhonePe, Paytm or your bank's app." },
    Method { id: "bank:pix", label: "Pix", kind: Kind::Transfer, currencies: &["BRL"], hint: "Scan this code with your bank's app to pay with Pix." },
    Method { id: "bank:promptpay", label: "PromptPay", kind: Kind::Transfer, currencies: &["THB"], hint: "Scan this code with your banking app to pay with PromptPay." },
    Method { id: "bank:swiss", label: "QR-bill", kind: Kind::Transfer, currencies: &["CHF"], hint: "Scan this code with your banking app. The account, amount and reference are filled in." },
    Method { id: "bank:duitnow", label: "DuitNow QR", kind: Kind::Transfer, currencies: &["MYR"], hint: "Scan this code with your banking app, Touch 'n Go or any DuitNow app." },
    Method { id: "bank:qris", label: "QRIS", kind: Kind::Transfer, currencies: &["IDR"], hint: "Scan this code with your banking app, GoPay, OVO, DANA or any QRIS app." },
    Method { id: "bank:vietqr", label: "VietQR", kind: Kind::Transfer, currencies: &["VND"], hint: "Scan this code with your banking app. The account, amount and reference are filled in." },
    Method { id: "stripe:wechat_pay", label: "WeChat Pay", kind: Kind::Scan, currencies: &["AUD", "CAD", "CHF", "CNY", "EUR", "GBP", "HKD", "SGD", "USD"], hint: "Open WeChat, tap + and Scan, and scan this code." },
    Method { id: "stripe:alipay", label: "Alipay", kind: Kind::Phone, currencies: &["AUD", "CAD", "CNY", "EUR", "GBP", "HKD", "SGD", "USD"], hint: "Scan this code with your phone's camera; the page that opens continues in Alipay." },
    Method { id: "stripe:paynow", label: "PayNow · PayLah!", kind: Kind::Scan, currencies: &["SGD"], hint: "Scan this code with PayLah!, your bank's app or any PayNow app." },
    Method { id: "stripe:grabpay", label: "GrabPay", kind: Kind::Phone, currencies: &["SGD"], hint: PHONE },
    Method { id: "stripe:ideal", label: "iDEAL", kind: Kind::Phone, currencies: &["EUR"], hint: PHONE },
    Method { id: "mollie:ideal", label: "iDEAL", kind: Kind::Phone, currencies: &["EUR"], hint: PHONE },
    Method { id: "stripe:bancontact", label: "Bancontact", kind: Kind::Phone, currencies: &["EUR"], hint: PHONE },
    Method { id: "mollie:bancontact", label: "Bancontact", kind: Kind::Phone, currencies: &["EUR"], hint: PHONE },
    Method { id: "stripe:eps", label: "EPS", kind: Kind::Phone, currencies: &["EUR"], hint: PHONE },
    Method { id: "stripe:twint", label: "TWINT", kind: Kind::Phone, currencies: &["CHF"], hint: PHONE },
    Method { id: "mollie:twint", label: "TWINT", kind: Kind::Phone, currencies: &["CHF"], hint: PHONE },
    Method { id: "stripe:klarna", label: "Klarna", kind: Kind::Phone, currencies: &["AUD", "CAD", "CHF", "EUR", "GBP", "USD"], hint: PHONE },
    Method { id: "razorpay:link", label: "UPI · cards · net banking", kind: Kind::Phone, currencies: &["INR"], hint: "Scan this code with your phone's camera and pay with UPI (Google Pay, PhonePe, Paytm), a card or net banking." },
    Method { id: "mercadopago:checkout", label: "Mercado Pago", kind: Kind::Phone, currencies: &["ARS", "BRL", "COP", "MXN", "PEN"], hint: "Scan this code with your phone's camera and pay with Mercado Pago, Pix, a card or another local method." },
    Method { id: "paystack:checkout", label: "Card, bank or mobile money", kind: Kind::Phone, currencies: &["GHS", "KES", "NGN", "ZAR"], hint: "Scan this code with your phone's camera and pay with a card, bank transfer, USSD or mobile money." },
    Method { id: "paypal:paypal", label: "PayPal", kind: Kind::Phone, currencies: &["AUD", "BRL", "CAD", "CHF", "EUR", "GBP", "HKD", "MXN", "SGD", "USD"], hint: PHONE },
    Method { id: "stripe:card", label: "Card on your phone", kind: Kind::Phone, currencies: ALL, hint: "Scan this code with your phone's camera and pay with a card, Apple Pay or Google Pay." },
    Method { id: "mollie:creditcard", label: "Card on your phone", kind: Kind::Phone, currencies: ALL, hint: "Scan this code with your phone's camera and pay with a card, Apple Pay or Google Pay." },
    Method { id: "cash", label: "Cash", kind: Kind::Cash, currencies: ALL, hint: "Please pay at the counter. A member of staff confirms it here." },
];

pub fn method(id: &str) -> Option<&'static Method> {
    METHODS.iter().find(|m| m.id == id)
}

/// The receipt's name for how a bill was paid.
pub fn method_label(id: Option<&str>) -> &'static str {
    id.and_then(method).map_or("Card", |m| m.label)
}

pub fn routes() -> Router<St> {
    Router::new()
        .route("/checkout", get(settings).put(save))
        .route("/checkout/bill", get(bill))
        .route("/checkout/bill/print", post(print_bill))
        .route("/checkout/unlock", post(unlock))
        .route("/terminal-payments/{id}/print", post(print))
        .route("/receipts/{token}", get(public_receipt))
}

/// The restaurant's checkout settings: currency, the methods it can offer (each with whether the
/// restaurant hides it), and its row for the other settings.
async fn offered(c: &mut Conn, owner: i64) -> Result<(String, Vec<(&'static Method, bool)>, sqlx::any::AnyRow), ApiError> {
    let restaurant = sqlx::query("SELECT currency,checkout_hidden,receipt_printer,kitchen_printer,bank_details,tips_enabled FROM owners WHERE id=$1")
        .bind(owner)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Not found"))?;
    let currency = restaurant.text("currency")?;
    let hidden: Vec<String> = serde_json::from_str(&restaurant.text_opt("checkout_hidden")?.unwrap_or_default()).unwrap_or_default();
    let accounts = sqlx::query("SELECT provider,online_enabled FROM payment_accounts WHERE owner_id=$1").bind(owner).fetch_all(&mut *c).await?;
    let mut connected = Vec::new();
    let mut preferred = None;
    for row in &accounts {
        let provider = row.text("provider")?;
        if row.flag("online_enabled")? {
            preferred = Some(provider.clone());
        }
        connected.push(provider);
    }
    let bank: Option<Value> = restaurant.text_opt("bank_details")?.and_then(|text| serde_json::from_str(&text).ok());
    let bank_scheme = bank.as_ref().and_then(|b| b["scheme"].as_str().map(crate::bankqr::method_id));
    let usable = |m: &Method| -> bool {
        let provider_ok = match m.kind {
            Kind::Cash => true,
            Kind::Transfer => bank_scheme.as_deref() == Some(m.id),
            Kind::Reader => connected.iter().any(|p| p == "stripe" || p == "sumup"),
            _ => m.id.split_once(':').is_some_and(|(p, _)| connected.iter().any(|c| c == p)),
        };
        let local = matches!(m.kind, Kind::Cash | Kind::Transfer) || !WHOLE_UNITS.contains(&currency.as_str());
        provider_ok && local && (m.currencies.is_empty() || m.currencies.contains(&currency.as_str()))
    };
    let mut list: Vec<(&'static Method, bool)> = Vec::new();
    for m in METHODS.iter().filter(|m| usable(m)) {
        if let Some(index) = list.iter().position(|(other, _)| other.label == m.label) {
            // Shown once: through the provider that takes online payments, if it offers it.
            let provider = m.id.split_once(':').map(|(p, _)| p);
            if provider.is_some() && provider == preferred.as_deref() {
                list[index] = (m, hidden.iter().any(|h| h == m.id));
            }
            continue;
        }
        list.push((m, hidden.iter().any(|h| h == m.id)));
    }
    Ok((currency, list, restaurant))
}

async fn settings(State(st): State<St>, user: AuthUser) -> ApiResult {
    let mut c = st.db.acquire().await?;
    let (currency, list, restaurant) = offered(&mut c, user.restaurant_id).await?;
    let methods: Vec<Value> = list
        .iter()
        .map(|(m, hidden)| json!({"id": m.id, "label": m.label, "kind": m.kind.id(), "hint": m.hint, "hidden": hidden}))
        .collect();
    let bank: Option<Value> = restaurant.text_opt("bank_details")?.and_then(|text| serde_json::from_str(&text).ok());
    Ok(Json(json!({
        "currency": currency, "methods": methods,
        "receipt_printer": restaurant.text_opt("receipt_printer")?, "kitchen_printer": restaurant.text_opt("kitchen_printer")?,
        "tips_enabled": restaurant.flag("tips_enabled")?,
        // Bank transfer codes: the scheme of the restaurant's currency, and the saved details.
        "bank_scheme": crate::bankqr::scheme(&currency), "bank": bank,
    })))
}

#[derive(Deserialize)]
struct Save {
    hidden: Option<Vec<String>>,
    receipt_printer: Option<String>,
    kitchen_printer: Option<String>,
    /// Bank details for transfer codes; an empty object removes them.
    bank: Option<Value>,
}

/// The receipt printer's address: a name or IP address, with an optional port (9100 if none).
fn printer_address(value: &str) -> Result<String, ApiError> {
    let ok = value.len() <= 100 && value.chars().all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c));
    if !ok {
        return Err(bad("Enter the printer's address, such as 192.168.1.50 or 192.168.1.50:9100."));
    }
    let has_port = match value.rsplit_once(':') {
        Some((host, port)) => (!host.contains(':') || host.ends_with(']')) && port.parse::<u16>().is_ok(),
        None => false,
    };
    Ok(if has_port { value.to_string() } else { format!("{value}:9100") })
}

/// The methods to leave off the screen, the printers and the bank details. Managers and owners.
async fn save(State(st): State<St>, user: AuthUser, Body(body): Body<Save>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let mut sql = Sql::new("UPDATE owners SET id=id");
    if let Some(bank) = &body.bank {
        let empty = bank.as_object().is_some_and(|o| o.is_empty()) || bank.is_null();
        let value = if empty {
            None
        } else {
            let currency: String = {
                let mut c = st.db.acquire().await?;
                sqlx::query_scalar("SELECT currency FROM owners WHERE id=$1").bind(owner).fetch_one(&mut *c).await?
            };
            Some(crate::bankqr::clean(&currency, bank)?.to_string())
        };
        sql.push(", bank_details=").arg(value);
    }
    if let Some(printer) = &body.kitchen_printer {
        let printer = printer.trim();
        let value = if printer.is_empty() { None } else { Some(printer_address(printer)?) };
        sql.push(", kitchen_printer=").arg(value);
    }
    if let Some(hidden) = &body.hidden {
        let known: Vec<&str> = hidden.iter().filter_map(|h| method(h).map(|m| m.id)).collect();
        sql.push(", checkout_hidden=").arg(json!(known).to_string());
    }
    if let Some(printer) = &body.receipt_printer {
        let printer = printer.trim();
        let value = if printer.is_empty() { None } else { Some(printer_address(printer)?) };
        sql.push(", receipt_printer=").arg(value);
    }
    sql.push(" WHERE id=").arg(owner);
    {
        let mut c = st.db.acquire().await?;
        sql.query().execute(&mut *c).await?;
    }
    settings(State(st), user).await
}

#[derive(Deserialize)]
struct Which {
    table: Option<String>,
    order: Option<String>,
}

/// Adds up item snapshots ({name, price, paid}) into lines with a count and how many of them are
/// already paid, keeping the first-seen order. For an open bill (`open`), a line also lists its
/// items that guests sharing them paid part of ("shared": {of, left, owed}), so the checkout screen
/// charges what is still owed on them.
fn lines<'a>(items: impl IntoIterator<Item = &'a Value>, open: bool) -> Vec<Value> {
    let mut groups: Vec<(String, i64, Option<i64>, Vec<&'a Value>)> = Vec::new();
    for item in items {
        let name = item["name"].as_str().unwrap_or("Item").to_string();
        let price = price(item);
        match groups.iter_mut().find(|(n, p, _, _)| *n == name && *p == price) {
            Some(group) => group.3.push(item),
            None => groups.push((name, price, item["net"].as_i64(), vec![item])),
        }
    }
    groups
        .into_iter()
        .map(|(name, price, net, items)| {
            let paid = items.iter().filter(|item| item["paid"] == true).count();
            // "net" is the menu price when tax is added on top; "price" includes the tax.
            let mut line = json!({"name": name, "price": price, "count": items.len(), "paid": paid});
            if let Some(net) = net {
                line["net"] = json!(net);
            }
            let started: Vec<Value> = items
                .iter()
                .filter(|item| item["paid"] != true && !item["shared"].is_null())
                .map(|item| {
                    let of = item["shared"]["of"].as_i64().unwrap_or(1);
                    json!({"of": of, "left": of - item["shared"]["count"].as_i64().unwrap_or(0), "owed": owed(item)})
                })
                .collect();
            if open && !started.is_empty() {
                line["shared"] = json!(started);
            }
            line
        })
        .collect()
}

fn price(item: &Value) -> i64 {
    item["price"].as_i64().unwrap_or(0)
}

/// An unpaid order of a bill, with what it has received in part payments.
pub(crate) struct OpenOrder {
    pub id: i64,
    pub total: i64,
    pub paid_part: i64,
    pub items: Vec<Value>,
}

impl OpenOrder {
    pub fn from_row(row: &sqlx::any::AnyRow) -> Result<Self, ApiError> {
        Ok(OpenOrder {
            id: row.int("id")?,
            total: row.int("total")?,
            paid_part: row.int("paid_part")?,
            items: serde_json::from_str(&row.text("items")?).unwrap_or_default(),
        })
    }
}

/// What a part payment covers: an equal share among this many guests, these items, given as
/// (order id, position in the order), or one guest's part of a bill split by who had what.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Split {
    People(i64),
    Items(Vec<(i64, usize)>),
    Shares(Vec<Share>),
}

/// One guest's part of an item: the whole item (`of` 1) or their part of an item `of` guests
/// shared, costing `amount`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Share {
    pub order: i64,
    pub index: usize,
    pub of: i64,
    pub amount: i64,
}

/// What a guest had, when the table says who had what: `count` of the bill's line with this name
/// and price, each shared by `of` guests (1: theirs alone).
#[derive(Deserialize)]
pub(crate) struct SharePick {
    name: Option<String>,
    #[serde(default, deserialize_with = "de::int")]
    price: Option<i64>,
    #[serde(default, deserialize_with = "de::int")]
    count: Option<i64>,
    #[serde(default, deserialize_with = "de::int")]
    of: Option<i64>,
}

/// What is still owed on an item: its price, less what guests sharing it already paid.
fn owed(item: &Value) -> i64 {
    price(item) - item["shared"]["paid"].as_i64().unwrap_or(0)
}

/// Items a guest pays for: `count` of the bill's line with this name and price.
#[derive(Deserialize)]
pub(crate) struct Pick {
    name: Option<String>,
    #[serde(default, deserialize_with = "de::int")]
    price: Option<i64>,
    #[serde(default, deserialize_with = "de::int")]
    count: Option<i64>,
}

/// What is left to pay on these orders.
pub(crate) fn remaining(orders: &[OpenOrder]) -> i64 {
    orders.iter().map(|o| o.total - o.paid_part).sum()
}

/// Whether the bill can still be split by item: every part paid so far paid for items, not for an
/// equal share, so the items not marked paid are exactly what is left.
pub(crate) fn by_item_possible(orders: &[OpenOrder]) -> bool {
    orders.iter().all(|o| o.paid_part == o.items.iter().map(|i| if i["paid"] == true { price(i) } else { price(i) - owed(i) }).sum::<i64>())
}

/// The amount to pay and what it covers, from what the guest chose: the whole bill (no split),
/// an equal share of what is left among `people`, or chosen items.
pub(crate) fn part(orders: &[OpenOrder], people: Option<i64>, picks: Option<&[Pick]>, shares: Option<&[SharePick]>) -> Result<(i64, Option<Split>), ApiError> {
    if let Some(shares) = shares {
        if people.is_some() || picks.is_some() {
            return Err(invalid());
        }
        return shares_part(orders, shares);
    }
    let left = remaining(orders);
    match (people, picks) {
        (None, None) | (Some(1), None) => Ok((left, None)),
        (Some(people), None) => {
            if !(2..=50).contains(&people) {
                return Err(bad("Split the bill among 2 to 50 people."));
            }
            // Rounded up, so the last guest never owes a cent more than the others.
            Ok(((left + people - 1) / people, Some(Split::People(people))))
        }
        (None, Some(picks)) => {
            if !by_item_possible(orders) {
                return Err(bad("This bill is being split equally, so it can no longer be split by item. Pay an equal share or the rest."));
            }
            let mut taken: Vec<(i64, usize)> = Vec::new();
            let mut amount = 0;
            for pick in picks {
                let name = pick.name.as_deref().unwrap_or("");
                let wanted = pick.price.unwrap_or(-1);
                let mut count = pick.count.unwrap_or(0);
                if !(0..=500).contains(&count) {
                    return Err(invalid());
                }
                // Whole items first, then ones others shared part of, as the bill lists them.
                for shared in [false, true] {
                    for order in orders {
                        for (index, item) in order.items.iter().enumerate() {
                            if count > 0
                                && item["paid"] != true
                                && item["shared"].is_null() != shared
                                && item["name"].as_str() == Some(name)
                                && price(item) == wanted
                                && !taken.contains(&(order.id, index))
                            {
                                taken.push((order.id, index));
                                // An item others shared: what they left of it.
                                amount += owed(item);
                                count -= 1;
                            }
                        }
                    }
                }
                if count > 0 {
                    return Err(bad("Some of these items are already paid. Please choose again."));
                }
            }
            if taken.is_empty() || amount <= 0 {
                return Err(bad("Choose what you are paying for."));
            }
            Ok((amount, Some(Split::Items(taken))))
        }
        _ => Err(invalid()),
    }
}

/// One guest's part of a bill split by who had what: their own items, and their part of items
/// they shared. Of an item shared by 3, each pays a third, rounded up, of what is still owed, so
/// the three parts add up to its price.
fn shares_part(orders: &[OpenOrder], picks: &[SharePick]) -> Result<(i64, Option<Split>), ApiError> {
    if !by_item_possible(orders) {
        return Err(bad("This bill is being split equally, so it can no longer be split by item. Pay an equal share or the rest."));
    }
    let mut taken: Vec<Share> = Vec::new();
    for pick in picks {
        let name = pick.name.as_deref().unwrap_or("");
        let wanted = pick.price.unwrap_or(-1);
        let of = pick.of.unwrap_or(1);
        let count = pick.count.unwrap_or(1);
        if !(1..=50).contains(&of) || !(1..=500).contains(&count) {
            return Err(invalid());
        }
        for _ in 0..count {
            let free = |order: &OpenOrder, index: usize, item: &Value| {
                item["paid"] != true && item["name"].as_str() == Some(name) && price(item) == wanted && !taken.iter().any(|s| s.order == order.id && s.index == index)
            };
            // An item already being shared by as many guests comes first, then a new one.
            let started = |item: &Value| item["shared"]["of"].as_i64() == Some(of) && item["shared"]["count"].as_i64().unwrap_or(0) < of;
            let fresh = |item: &Value| item["shared"].is_null();
            let found = orders
                .iter()
                .flat_map(|o| o.items.iter().enumerate().map(move |(i, item)| (o, i, item)))
                .filter(|&(o, i, item)| free(o, i, item))
                .find(|&(_, _, item)| of > 1 && started(item))
                .or_else(|| orders.iter().flat_map(|o| o.items.iter().enumerate().map(move |(i, item)| (o, i, item))).find(|&(o, i, item)| free(o, i, item) && fresh(item)));
            let Some((order, index, item)) = found else {
                return Err(bad("Some of these items are already paid. Please choose again."));
            };
            let guests_left = of - item["shared"]["count"].as_i64().unwrap_or(0);
            let amount = (owed(item) + guests_left - 1) / guests_left;
            taken.push(Share { order: order.id, index, of, amount });
        }
    }
    let amount: i64 = taken.iter().map(|s| s.amount).sum();
    if taken.is_empty() || amount <= 0 {
        return Err(bad("Choose what you are paying for."));
    }
    Ok((amount, Some(Split::Shares(taken))))
}

/// Records a paid part payment of `amount` on its orders: chosen items are marked paid, an equal
/// share is spread over the orders from the oldest. Returns what was paid beyond the bill (when
/// two guests paid for the same thing at once), which staff then refund.
pub(crate) fn apply(orders: &mut [OpenOrder], split: &Split, amount: i64) -> i64 {
    match split {
        Split::Items(chosen) => {
            let mut covered = 0;
            for (id, index) in chosen {
                let Some(order) = orders.iter_mut().find(|o| o.id == *id) else { continue };
                let Some(item) = order.items.get_mut(*index) else { continue };
                if item["paid"] != true {
                    let cost = owed(item);
                    item["paid"] = json!(true);
                    order.paid_part += cost;
                    covered += cost;
                }
            }
            (amount - covered).max(0)
        }
        Split::Shares(shares) => {
            let mut covered = 0;
            for share in shares {
                let Some(order) = orders.iter_mut().find(|o| o.id == share.order) else { continue };
                let Some(item) = order.items.get_mut(share.index) else { continue };
                if item["paid"] == true {
                    continue;
                }
                let cost = share.amount.min(owed(item));
                if share.of > 1 {
                    let count = item["shared"]["count"].as_i64().unwrap_or(0) + 1;
                    let paid = item["shared"]["paid"].as_i64().unwrap_or(0) + cost;
                    item["shared"] = json!({"of": share.of, "count": count, "paid": paid});
                    if count >= share.of || paid >= price(item) {
                        item["paid"] = json!(true);
                    }
                } else {
                    item["paid"] = json!(true);
                }
                order.paid_part += cost;
                covered += cost;
            }
            (amount - covered).max(0)
        }
        Split::People(_) => {
            let mut left = amount;
            for order in orders.iter_mut() {
                let share = left.min(order.total - order.paid_part).max(0);
                order.paid_part += share;
                left -= share;
            }
            left
        }
    }
}

/// What a table or one order owes now, item by item, for the guest to review.
async fn bill(State(st): State<St>, user: AuthUser, Query(which): Query<Which>) -> ApiResult {
    let mut c = st.db.acquire().await?;
    Ok(Json(open_bill(&mut c, user.restaurant_id, &which).await?))
}

/// What is left to pay at a table or for an order, with a bank transfer code for it when the
/// restaurant offers bank transfers.
async fn open_bill(c: &mut Conn, owner: i64, which: &Which) -> Result<Value, ApiError> {
    let mut sql = Sql::new("SELECT id,items,total,paid_part,currency,tax_rate FROM orders WHERE owner_id=");
    sql.arg(owner).push(" AND payment_status='unpaid' AND status NOT IN ('cancelled','awaiting_payment')");
    let number = |value: &Option<String>| value.as_deref().map(|v| v.trim().parse::<i64>().map_err(|_| invalid())).transpose();
    let (table, order) = (number(&which.table)?, number(&which.order)?);
    let title = match (table, order) {
        (Some(table), None) => {
            sql.push(" AND table_number=").arg(table);
            format!("Table {table}")
        }
        (None, Some(order)) => {
            sql.push(" AND id=").arg(order);
            format!("Order #{order}")
        }
        _ => return Err(invalid()),
    };
    sql.push(" ORDER BY id");
    let rows = sql.query().fetch_all(&mut *c).await?;
    let mut orders = Vec::new();
    let mut currencies: Vec<String> = Vec::new();
    let mut taxed = 0;
    for row in &rows {
        orders.push(OpenOrder::from_row(row)?);
        taxed += row.int("total")? * row.int("tax_rate")?;
        let currency = row.text("currency")?;
        if !currencies.contains(&currency) {
            currencies.push(currency);
        }
    }
    if currencies.len() > 1 {
        return Err(bad("This bill has orders in more than one currency. Please pay at the counter."));
    }
    // "total" is what is left to pay; "paid" what guests already paid of it in parts.
    let paid: i64 = orders.iter().map(|o| o.paid_part).sum();
    let bill_total: i64 = orders.iter().map(|o| o.total).sum();
    let total = remaining(&orders);
    let lines = lines(orders.iter().flat_map(|o| &o.items), true);
    let names = sqlx::query("SELECT name,tax_label FROM owners WHERE id=$1").bind(owner).fetch_one(&mut *c).await?;
    let rate = if bill_total > 0 { (taxed + bill_total / 2) / bill_total } else { 0 };
    let added = !lines.is_empty() && lines.iter().all(|line| line["net"].is_i64());
    let tax_amount = if added {
        lines.iter().map(|line| (price(line) - line["net"].as_i64().unwrap_or(0)) * line["count"].as_i64().unwrap_or(1)).sum()
    } else {
        included_tax(bill_total, rate)
    };
    let tax = (rate > 0).then(|| {
        json!({"label": names.text_opt("tax_label").ok().flatten().unwrap_or_else(|| "Tax".into()), "rate": rate, "amount": tax_amount, "added": added})
    });
    // The code for the guest's bank app: the amount left and a reference staff look for.
    let (currency, list, restaurant) = offered(c, owner).await?;
    let transfer = list.iter().any(|(m, hidden)| m.kind == Kind::Transfer && !hidden);
    let details: Option<Value> = restaurant.text_opt("bank_details")?.and_then(|text| serde_json::from_str(&text).ok());
    let reference = orders.first().map(|o| format!("TB{}", o.id)).unwrap_or_default();
    let bank_code = match details {
        Some(details) if transfer && total > 0 && currencies.first() == Some(&currency) => crate::bankqr::payload(&details, total, &reference, &title).ok(),
        _ => None,
    };
    Ok(json!({
        "title": title, "table_number": table, "order_id": order, "orders": rows.len(),
        "lines": lines, "total": total, "paid": paid,
        "bill_total": bill_total, "by_item": by_item_possible(&orders), "currency": currencies.first(),
        "tax": tax, "restaurant": names.text("name")?,
        "bank_code": bank_code, "bank_reference": bank_code.as_ref().map(|_| reference),
    }))
}

/// Prints the open bill, with its bank transfer code, on the receipt printer.
async fn print_bill(State(st): State<St>, user: AuthUser, Query(which): Query<Which>) -> ApiResult {
    let (bill, printer) = {
        let mut c = st.db.acquire().await?;
        let printer = printer(&mut c, user.restaurant_id).await?;
        (open_bill(&mut c, user.restaurant_id, &which).await?, printer)
    };
    if bill["lines"].as_array().is_none_or(Vec::is_empty) {
        return Err(bad("There is nothing to pay."));
    }
    let heading = vec![format!("Bill - {}", bill["title"].as_str().unwrap_or(""))];
    let mut body = bill_text(&bill, RECEIPT_WIDTH);
    let code = bill["bank_code"].as_str();
    if code.is_some() {
        body.push(String::new());
        body.push(format!("{:^RECEIPT_WIDTH$}", "Pay with your bank app:"));
    }
    let data = escpos_document_with(bill["restaurant"].as_str().unwrap_or(""), &heading, &body, code);
    send_to_printer(&printer, &data).await?;
    ok()
}

/// An open bill as plain text lines `width` characters wide, for a receipt printer.
fn bill_text(bill: &Value, width: usize) -> Vec<String> {
    let money = |cents: i64| format!("{}.{:02}", cents / 100, (cents % 100).abs());
    let row = |left: &str, right: &str| {
        let space = width.saturating_sub(right.chars().count() + 1);
        let left: String = left.chars().take(space).collect();
        format!("{left:<space$} {right}")
    };
    let added = bill["tax"]["added"] == true;
    let tax = bill["tax"]["amount"].as_i64().unwrap_or(0);
    let tax_name = format!("{} {}", bill["tax"]["label"].as_str().unwrap_or("Tax"), percent(bill["tax"]["rate"].as_i64().unwrap_or(0)));
    let mut out = Vec::new();
    for line in bill["lines"].as_array().into_iter().flatten() {
        let count = line["count"].as_i64().unwrap_or(1);
        let price = if added { line["net"].as_i64() } else { None }.unwrap_or_else(|| price(line));
        out.push(row(&format!("{count} x {}", line["name"].as_str().unwrap_or("")), &money(count * price)));
    }
    out.push("-".repeat(width));
    let bill_total = bill["bill_total"].as_i64().unwrap_or(0);
    if added {
        out.push(row("Subtotal", &money(bill_total - tax)));
        out.push(row(&tax_name, &money(tax)));
    }
    let paid = bill["paid"].as_i64().unwrap_or(0);
    if paid > 0 {
        out.push(row("Bill total", &money(bill_total)));
        out.push(row("Already paid", &format!("-{}", money(paid))));
    }
    out.push(row(&format!("TO PAY {}", bill["currency"].as_str().unwrap_or("")), &money(bill["total"].as_i64().unwrap_or(0))));
    if !added && bill["tax"]["rate"].is_i64() {
        out.push(row(&format!("incl. {tax_name}"), &money(tax)));
    }
    if let Some(reference) = bill["bank_reference"].as_str() {
        out.push(row("Transfer reference", reference));
    }
    out
}

#[derive(Deserialize)]
struct Password {
    password: Option<String>,
}

/// Staff leave the checkout screen with their own password.
async fn unlock(State(st): State<St>, user: AuthUser, Body(body): Body<Password>) -> ApiResult {
    crate::auth::confirm_password(&st, user, &body.password).await?;
    ok()
}

/// A payment's receipt: the restaurant, what was paid for and how.
async fn receipt(c: &mut Conn, payment: &sqlx::any::AnyRow) -> Result<Value, ApiError> {
    let owner = payment.int("owner_id")?;
    let restaurant = sqlx::query("SELECT name,slug,address,phone,timezone,google_review_url,tax_label,tax_added,hero_style,brand_color,brand_mode,logo_hash FROM owners WHERE id=$1").bind(owner).fetch_one(&mut *c).await?;
    let ids: Vec<i64> = serde_json::from_str(&payment.text_opt("order_ids")?.unwrap_or_default()).unwrap_or_default();
    let split: Option<Split> = payment.text_opt("split")?.and_then(|text| serde_json::from_str(&text).ok());
    let mut items: Vec<Value> = Vec::new();
    let mut bill_total = 0;
    // The orders' tax rates, weighted by their totals.
    let mut taxed = 0;
    if !ids.is_empty() {
        let mut sql = Sql::new("SELECT id,items,total,tax_rate FROM orders WHERE owner_id=");
        sql.arg(owner).push(" AND id IN ");
        sql.ids(&ids).push(" ORDER BY id");
        for row in sql.query().fetch_all(&mut *c).await? {
            let id = row.int("id")?;
            bill_total += row.int("total")?;
            taxed += row.int("total")? * row.int("tax_rate")?;
            let list: Vec<Value> = serde_json::from_str(&row.text("items")?).unwrap_or_default();
            for (index, mut item) in list.into_iter().enumerate() {
                // A guest who paid for their items gets those items on the receipt.
                match &split {
                    Some(Split::Items(chosen)) if !chosen.contains(&(id, index)) => continue,
                    Some(Split::Shares(shares)) => match shares.iter().find(|s| s.order == id && s.index == index) {
                        None => continue,
                        // Their part of a shared item: "Pizza (1/3)" at what they paid for it.
                        Some(share) if share.of > 1 => {
                            let full = price(&item).max(1);
                            if let Some(net) = item["net"].as_i64() {
                                item["net"] = json!((net * share.amount + full / 2) / full);
                            }
                            item["name"] = json!(format!("{} (1/{})", item["name"].as_str().unwrap_or("Item"), share.of));
                            item["price"] = json!(share.amount);
                        }
                        Some(_) => {}
                    },
                    // Paying the rest: items other guests paid for are on their receipts.
                    None if item["paid"] == true => continue,
                    _ => {}
                }
                item["paid"] = json!(false);
                items.push(item);
            }
        }
    }
    let tip = payment.int("tip")?;
    let paid_for = payment.int("amount")? - tip;
    let rate = if bill_total > 0 { (taxed + bill_total / 2) / bill_total } else { 0 };
    // Tax added on top: the dishes carry their menu price ("net"), so the tax is known exactly,
    // except for an equal share, which carries its part of it.
    let added = !items.is_empty() && items.iter().all(|item| item["net"].is_i64());
    let equal = matches!(split, Some(Split::People(_))) || (split.is_none() && items.iter().map(price).sum::<i64>() != paid_for);
    let amount = if added && !equal { items.iter().map(|item| price(item) - item["net"].as_i64().unwrap_or(0)).sum() } else { included_tax(paid_for, rate) };
    let tax = (rate > 0).then(|| {
        json!({
            "label": restaurant.text_opt("tax_label").ok().flatten().unwrap_or_else(|| "Tax".into()),
            "rate": rate,
            "amount": amount,
            "added": added,
        })
    });
    let zone: Tz = restaurant.text("timezone")?.parse().unwrap_or(chrono_tz::UTC);
    let when = payment.int("updated_at")?;
    let local = Utc.timestamp_millis_opt(when).single().map(|t| t.with_timezone(&zone).format("%Y-%m-%d %H:%M").to_string());
    Ok(json!({
        "number": payment.int("id")?,
        "status": payment.text("status")?,
        "restaurant": {
            "name": restaurant.text("name")?, "address": restaurant.text_opt("address")?, "phone": restaurant.text_opt("phone")?,
            "review_url": restaurant.text_opt("google_review_url")?,
            // The brand kit, for the receipt page's colours and logo.
            "hero_style": restaurant.text("hero_style")?, "brand_color": restaurant.text_opt("brand_color")?, "brand_mode": restaurant.text_opt("brand_mode")?,
            "logo_url": restaurant.text_opt("logo_hash")?.map(|hash| format!("/api/public/{}/logo?v={hash}", restaurant.text("slug").unwrap_or_default())),
        },
        "table_number": payment.int_opt("table_number")?,
        "order_id": payment.int_opt("order_id")?,
        "lines": lines(&items, false),
        // An equal share: the receipt shows the whole bill and the guest's share of it.
        // Paying the rest of a bill others paid part of shows the same way.
        "split": match split {
            Some(Split::People(_)) => Some("equal"),
            Some(Split::Items(_) | Split::Shares(_)) => Some("items"),
            None if items.iter().map(price).sum::<i64>() != paid_for => Some("equal"),
            None => None,
        },
        "bill_total": bill_total,
        // What the guest paid, with the tip; the tax is the part of the rest that is tax.
        "amount": payment.int("amount")?,
        "tip": tip,
        "tax": tax,
        "currency": payment.text("currency")?,
        "method": method_label(payment.text_opt("method")?.as_deref()),
        "paid_at": iso(when),
        "local_time": local,
    }))
}

const RECEIPT_COLUMNS: &str = "id,owner_id,order_ids,status,table_number,order_id,amount,tip,currency,method,split,updated_at";

/// The tax included in a price, for a rate in hundredths of a percent.
pub(crate) fn included_tax(amount: i64, rate: i64) -> i64 {
    if rate <= 0 {
        return 0;
    }
    (amount * rate * 2 + 10000 + rate) / (2 * (10000 + rate))
}

/// The tax added on top of a price, rounded to the cent.
pub(crate) fn added_tax(price: i64, rate: i64) -> i64 {
    if rate <= 0 {
        return 0;
    }
    (price * rate + 5000) / 10000
}

/// The tax in an order's total: exact when tax was added on top of its dishes.
pub(crate) fn order_tax(total: i64, items: &[Value], rate: i64) -> i64 {
    if !items.is_empty() && items.iter().all(|item| item["net"].is_i64()) {
        items.iter().map(|item| price(item) - item["net"].as_i64().unwrap_or(0)).sum()
    } else {
        included_tax(total, rate)
    }
}

/// A rate in hundredths of a percent as people write it: 19 %, 7.5 %.
pub(crate) fn percent(rate: i64) -> String {
    let text = format!("{}.{:02}", rate / 100, rate % 100);
    format!("{} %", text.trim_end_matches('0').trim_end_matches('.'))
}

async fn find_receipt(c: &mut Conn, token: &str) -> Result<sqlx::any::AnyRow, ApiError> {
    sqlx::query(&format!("SELECT {RECEIPT_COLUMNS} FROM payments WHERE receipt_token=$1 AND kind='terminal'"))
        .bind(token)
        .fetch_optional(&mut *c)
        .await?
        .ok_or_else(|| not_found("Receipt not found"))
}

/// The guest's own receipt page, opened from the code on the screen or after paying on the phone.
/// A payment still open is checked with the provider first.
async fn public_receipt(State(st): State<St>, P(token): P<String>) -> ApiResult {
    if token.len() < 16 || token.len() > 64 {
        return Err(not_found("Receipt not found"));
    }
    let (id, status) = {
        let mut c = st.db.acquire().await?;
        let row = find_receipt(&mut c, &token).await?;
        (row.int("id")?, row.text("status")?)
    };
    if status == "pending" {
        if let Err(error) = crate::terminals::refresh(&st, id).await {
            tracing::warn!("Could not check payment {id}: {}", error.detail);
        }
    }
    let mut c = st.db.acquire().await?;
    let row = find_receipt(&mut c, &token).await?;
    Ok(Json(receipt(&mut c, &row).await?))
}

/// The receipt as plain text lines `width` characters wide, for a receipt printer.
fn receipt_text(receipt: &Value, width: usize) -> Vec<String> {
    let money = |cents: i64| format!("{}.{:02}", cents / 100, (cents % 100).abs());
    let row = |left: &str, right: &str| {
        let space = width.saturating_sub(right.chars().count() + 1);
        let left: String = left.chars().take(space).collect();
        format!("{left:<space$} {right}")
    };
    let mut out = Vec::new();
    // With tax added on top, dishes show their menu prices and the tax comes below.
    let added = receipt["tax"]["added"] == true;
    let tax = receipt["tax"]["amount"].as_i64().unwrap_or(0);
    let tax_name = format!("{} {}", receipt["tax"]["label"].as_str().unwrap_or("Tax"), percent(receipt["tax"]["rate"].as_i64().unwrap_or(0)));
    for item in receipt["lines"].as_array().into_iter().flatten() {
        let count = item["count"].as_i64().unwrap_or(1);
        let price = if added { item["net"].as_i64() } else { None }.unwrap_or_else(|| item["price"].as_i64().unwrap_or(0));
        out.push(row(&format!("{count} x {}", item["name"].as_str().unwrap_or("")), &money(count * price)));
    }
    out.push("-".repeat(width));
    let currency = receipt["currency"].as_str().unwrap_or("");
    let tip = receipt["tip"].as_i64().unwrap_or(0);
    let amount = receipt["amount"].as_i64().unwrap_or(0);
    if receipt["split"] == "equal" {
        out.push(row("Bill total", &money(receipt["bill_total"].as_i64().unwrap_or(0))));
    }
    if added {
        out.push(row(if receipt["split"] == "equal" { "Your share before tax" } else { "Subtotal" }, &money(amount - tip - tax)));
        out.push(row(&tax_name, &money(tax)));
    } else if tip > 0 {
        out.push(row(if receipt["split"] == "equal" { "Your share" } else { "Subtotal" }, &money(amount - tip)));
    }
    if tip > 0 {
        out.push(row("Tip", &money(tip)));
    }
    let label = if receipt["split"] == "equal" && tip == 0 && !added { "YOUR SHARE" } else { "TOTAL" };
    out.push(row(&format!("{label} {currency}"), &money(amount)));
    out.push(row("Paid by", receipt["method"].as_str().unwrap_or("")));
    if !added && receipt["tax"]["rate"].is_i64() {
        out.push(row(&format!("incl. {tax_name}"), &money(tax)));
    }
    out
}

/// Receipt printers know few characters beyond ASCII: others are printed as '?'.
pub(crate) fn printable(text: &str) -> Vec<u8> {
    text.chars().map(|c| if c.is_ascii() && !c.is_ascii_control() { c as u8 } else { b'?' }).collect()
}

/// ESC/POS commands for a receipt, understood by most receipt printers.
fn escpos(receipt: &Value) -> Vec<u8> {
    let mut heading: Vec<String> = ["address", "phone"].iter().filter_map(|field| receipt["restaurant"][*field].as_str().map(str::to_string)).collect();
    let mut number = format!("Receipt {}", receipt["number"]);
    if let Some(table) = receipt["table_number"].as_i64() {
        number.push_str(&format!(" - Table {table}"));
    }
    heading.push(number);
    heading.extend(receipt["local_time"].as_str().map(str::to_string));
    let mut body = receipt_text(receipt, RECEIPT_WIDTH);
    body.push(String::new());
    body.push(format!("{:^RECEIPT_WIDTH$}", "Thank you!"));
    escpos_document(receipt["restaurant"]["name"].as_str().unwrap_or(""), &heading, &body)
}

/// Characters on a line of 80 mm receipt paper.
pub(crate) const RECEIPT_WIDTH: usize = 42;

/// The restaurant's network receipt printer.
pub(crate) async fn printer(c: &mut Conn, owner: i64) -> Result<String, ApiError> {
    let printer: Option<String> = sqlx::query_scalar("SELECT receipt_printer FROM owners WHERE id=$1").bind(owner).fetch_one(&mut *c).await?;
    printer.ok_or_else(|| bad("No receipt printer is set up. Add one under More → Checkout screen, or print through the browser."))
}

/// A plain document for the receipt printer: a large title, centred heading lines, then the
/// body lines (at most 42 characters wide), fed and cut.
pub(crate) fn escpos_document(title: &str, heading: &[String], body: &[String]) -> Vec<u8> {
    escpos_document_with(title, heading, body, None)
}

/// The same, with a QR code under the body.
fn escpos_document_with(title: &str, heading: &[String], body: &[String], code: Option<&str>) -> Vec<u8> {
    let mut out: Vec<u8> = vec![0x1b, b'@', 0x1b, b'a', 1, 0x1d, b'!', 0x11];
    out.extend(printable(title));
    out.extend([b'\n', 0x1d, b'!', 0]);
    for line in heading {
        out.extend(printable(line));
        out.push(b'\n');
    }
    out.extend([b'\n', 0x1b, b'a', 0]);
    for line in body {
        out.extend(printable(line));
        out.push(b'\n');
    }
    if let Some(code) = code {
        out.extend(escpos_qr(code));
    }
    out.extend([0x1b, b'd', 4, 0x1d, b'V', 66, 0]);
    out
}

/// ESC/POS commands that print a centred QR code (model 2, error correction M).
fn escpos_qr(data: &str) -> Vec<u8> {
    let stored = data.len() + 3;
    let mut out: Vec<u8> = vec![0x1b, b'a', 1];
    out.extend([0x1d, b'(', b'k', 4, 0, 49, 65, 50, 0]);
    out.extend([0x1d, b'(', b'k', 3, 0, 49, 67, 6]);
    out.extend([0x1d, b'(', b'k', 3, 0, 49, 69, 49]);
    out.extend([0x1d, b'(', b'k', (stored % 256) as u8, (stored / 256) as u8, 49, 80, 48]);
    out.extend(data.as_bytes());
    out.extend([0x1d, b'(', b'k', 3, 0, 49, 81, 48, b'\n', 0x1b, b'a', 0]);
    out
}

/// Sends ESC/POS data to a network receipt printer.
pub(crate) async fn send_to_printer(printer: &str, data: &[u8]) -> Result<(), ApiError> {
    let sent = tokio::time::timeout(Duration::from_secs(8), async {
        let mut stream = tokio::net::TcpStream::connect(printer).await?;
        stream.write_all(data).await?;
        stream.shutdown().await
    })
    .await;
    match sent {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => Err(bad(format!("The receipt printer at {printer} did not answer ({error}). Check that it is on and connected."))),
        Err(_) => Err(bad(format!("The receipt printer at {printer} did not answer. Check that it is on and connected."))),
    }
}

/// Prints a paid bill's receipt on the restaurant's network receipt printer.
async fn print(State(st): State<St>, user: AuthUser, P(id): P<i64>) -> ApiResult {
    let (receipt, printer) = {
        let mut c = st.db.acquire().await?;
        let printer = printer(&mut c, user.restaurant_id).await?;
        let row = sqlx::query(&format!("SELECT {RECEIPT_COLUMNS} FROM payments WHERE id=$1 AND owner_id=$2 AND kind='terminal'"))
            .bind(id)
            .bind(user.restaurant_id)
            .fetch_optional(&mut *c)
            .await?
            .ok_or_else(|| not_found("Payment not found"))?;
        (receipt(&mut c, &row).await?, printer)
    };
    if receipt["status"] != "paid" {
        return Err(bad("This bill is not paid yet."));
    }
    send_to_printer(&printer, &escpos(&receipt)).await?;
    ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printed_bills_show_what_is_left_and_the_transfer_reference() {
        let bill = json!({
            "lines": [{"name": "Burger", "price": 1089, "net": 1000, "count": 2, "paid": 0}],
            "bill_total": 2178, "paid": 500, "total": 1678, "currency": "EUR",
            "tax": {"label": "Sales tax", "rate": 888, "amount": 178, "added": true},
            "bank_reference": "TB7",
        });
        let text = bill_text(&bill, 32);
        assert_eq!(text[0], format!("{:<26} 20.00", "2 x Burger"));
        assert!(text.contains(&format!("{:<26} 20.00", "Subtotal")));
        assert!(text.contains(&format!("{:<27} 1.78", "Sales tax 8.88 %")));
        assert!(text.contains(&format!("{:<26} -5.00", "Already paid")));
        assert!(text.contains(&format!("{:<26} 16.78", "TO PAY EUR")));
        assert_eq!(text.last().unwrap(), &format!("{:<28} TB7", "Transfer reference"));
        assert!(text.iter().all(|line| line.chars().count() == 32));
    }

    #[test]
    fn qr_codes_carry_their_length() {
        let data = "x".repeat(300);
        let out = escpos_qr(&data);
        let store = out.windows(3).position(|w| w == [49, 80, 48]).unwrap();
        assert_eq!((out[store - 2], out[store - 1]), (47, 1));
        assert_eq!(&out[store + 3..store + 303], data.as_bytes());
    }

    #[test]
    fn printer_addresses_get_the_usual_port() {
        assert_eq!(printer_address("192.168.1.50").unwrap(), "192.168.1.50:9100");
        assert_eq!(printer_address("192.168.1.50:9101").unwrap(), "192.168.1.50:9101");
        assert_eq!(printer_address("printer.local").unwrap(), "printer.local:9100");
        assert_eq!(printer_address("[fe80::1]:9100").unwrap(), "[fe80::1]:9100");
        assert!(printer_address("192.168.1.50/x").is_err());
    }

    #[test]
    fn every_method_is_known_once() {
        for m in METHODS {
            assert_eq!(METHODS.iter().filter(|o| o.id == m.id).count(), 1, "{}", m.id);
            assert!(m.currencies.iter().all(|c| CURRENCIES.contains(c)), "{}", m.id);
        }
    }

    #[test]
    fn receipts_fit_the_paper() {
        let receipt = json!({
            "lines": [{"name": "A very long dish name that does not fit on one receipt line", "price": 1250, "count": 2}],
            "amount": 2500, "currency": "SGD", "method": "PayNow · PayLah!",
        });
        let lines = receipt_text(&receipt, 42);
        assert!(lines.iter().all(|l| l.chars().count() <= 42));
        assert!(lines[0].ends_with("25.00"));
        assert_eq!(printable("Café 面"), b"Caf? ?".to_vec());
    }

    #[test]
    fn receipts_show_tips_and_included_tax() {
        let receipt = json!({
            "lines": [{"name": "Risotto", "price": 1400, "count": 2}], "amount": 3080, "tip": 280, "currency": "EUR",
            "method": "Cash", "tax": {"label": "VAT", "rate": 1900, "amount": 447},
        });
        let lines = receipt_text(&receipt, 42);
        assert!(lines.iter().any(|l| l.starts_with("Subtotal") && l.ends_with("28.00")), "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("Tip") && l.ends_with("2.80")), "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("TOTAL EUR") && l.ends_with("30.80")), "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("incl. VAT 19 %") && l.ends_with("4.47")), "{lines:?}");
    }

    #[test]
    fn receipts_with_tax_added_on_top_show_menu_prices_then_the_tax() {
        let receipt = json!({
            "lines": [{"name": "Burger", "price": 1089, "net": 1000, "count": 2}], "amount": 2178, "tip": 0, "currency": "USD",
            "method": "Card", "tax": {"label": "Sales tax", "rate": 888, "amount": 178, "added": true},
        });
        let lines = receipt_text(&receipt, 42);
        assert!(lines.iter().any(|l| l.starts_with("2 x Burger") && l.ends_with("20.00")), "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("Subtotal") && l.ends_with("20.00")), "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("Sales tax 8.88 %") && l.ends_with("1.78")), "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("TOTAL USD") && l.ends_with("21.78")), "{lines:?}");
        assert!(!lines.iter().any(|l| l.starts_with("incl.")), "{lines:?}");
        assert_eq!(added_tax(1000, 888), 89);
        assert_eq!(added_tax(999, 0), 0);
        assert_eq!(order_tax(2178, &[json!({"price": 1089, "net": 1000}), json!({"price": 1089, "net": 1000})], 888), 178);
    }

    #[test]
    fn included_tax_is_rounded_to_the_cent() {
        assert_eq!(included_tax(2800, 1900), 447);
        assert_eq!(included_tax(1190, 1900), 190);
        assert_eq!(included_tax(1000, 0), 0);
        assert_eq!(included_tax(107, 700), 7);
        assert_eq!(percent(1900), "19 %");
        assert_eq!(percent(750), "7.5 %");
        assert_eq!(percent(1025), "10.25 %");
    }

    fn bill() -> Vec<OpenOrder> {
        let item = |name: &str, price: i64| json!({"id": 1, "name": name, "price": price});
        vec![
            OpenOrder { id: 1, total: 2500, paid_part: 0, items: vec![item("Soup", 500), item("Steak", 2000)] },
            OpenOrder { id: 2, total: 1000, paid_part: 0, items: vec![item("Soup", 500), item("Soup", 500)] },
        ]
    }

    fn pick(name: &str, price: i64, count: i64) -> Pick {
        Pick { name: Some(name.into()), price: Some(price), count: Some(count) }
    }

    #[test]
    fn equal_shares_add_up_to_the_bill() {
        let mut orders = bill();
        // 3500 among 3: 1167, then 2333 among 2: 1167, then the last pays 1166.
        let mut paid = Vec::new();
        for people in [3, 2, 1] {
            let (amount, split) = part(&orders, Some(people), None, None).unwrap();
            paid.push(amount);
            match split {
                Some(split) => assert_eq!(apply(&mut orders, &split, amount), 0),
                None => orders.iter_mut().for_each(|o| o.paid_part = o.total),
            }
        }
        assert_eq!(paid, vec![1167, 1167, 1166]);
        assert_eq!(remaining(&orders), 0);
        assert!(!by_item_possible(&bill().into_iter().map(|mut o| { o.paid_part = 100; o }).collect::<Vec<_>>()));
    }

    #[test]
    fn guests_pay_for_their_own_items() {
        let mut orders = bill();
        let (amount, split) = part(&orders, None, Some(&[pick("Soup", 500, 2)]), None).unwrap();
        assert_eq!(amount, 1000);
        assert_eq!(split, Some(Split::Items(vec![(1, 0), (2, 0)])));
        assert_eq!(apply(&mut orders, &split.unwrap(), amount), 0);
        assert_eq!((orders[0].paid_part, orders[1].paid_part), (500, 500));
        assert!(by_item_possible(&orders));
        // One soup is left: two more cannot be paid.
        assert!(part(&orders, None, Some(&[pick("Soup", 500, 2)]), None).is_err());
        let (amount, split) = part(&orders, None, Some(&[pick("Soup", 500, 1), pick("Steak", 2000, 1)]), None).unwrap();
        assert_eq!(amount, 2500);
        apply(&mut orders, &split.unwrap(), amount);
        assert_eq!(remaining(&orders), 0);
        assert!(part(&bill(), None, Some(&[]), None).is_err());
        assert!(part(&bill(), Some(51), None, None).is_err());
    }

    fn share(name: &str, price: i64, count: i64, of: i64) -> SharePick {
        SharePick { name: Some(name.into()), price: Some(price), count: Some(count), of: Some(of) }
    }

    #[test]
    fn guests_pay_for_who_had_what_with_shared_items() {
        // A pizza of 1000 shared by three: 334, then 333 and 333, which add up to its price.
        let mut orders = vec![OpenOrder { id: 1, total: 1500, paid_part: 0, items: vec![json!({"name": "Pizza", "price": 1000}), json!({"name": "Soup", "price": 500})] }];
        let (amount, split) = part(&orders, None, None, Some(&[share("Pizza", 1000, 1, 3), share("Soup", 500, 1, 1)])).unwrap();
        assert_eq!(amount, 834);
        assert_eq!(apply(&mut orders, &split.unwrap(), amount), 0);
        assert!(by_item_possible(&orders));
        assert_eq!(orders[0].items[0]["shared"], json!({"of": 3, "count": 1, "paid": 334}));
        assert!(part(&orders, None, None, Some(&[share("Soup", 500, 1, 1)])).is_err(), "the soup is paid");
        for expected in [333, 333] {
            let (amount, split) = part(&orders, None, None, Some(&[share("Pizza", 1000, 1, 3)])).unwrap();
            assert_eq!(amount, expected);
            apply(&mut orders, &split.unwrap(), amount);
        }
        assert_eq!(orders[0].items[0]["paid"], true);
        assert_eq!(remaining(&orders), 0);
        assert!(part(&orders, None, None, Some(&[share("Pizza", 1000, 1, 3)])).is_err(), "nothing is left of the pizza");
    }

    #[test]
    fn the_rest_of_a_shared_item_can_be_paid_as_an_item() {
        let mut orders = vec![OpenOrder { id: 1, total: 1000, paid_part: 0, items: vec![json!({"name": "Pizza", "price": 1000})] }];
        let (amount, split) = part(&orders, None, None, Some(&[share("Pizza", 1000, 1, 2)])).unwrap();
        apply(&mut orders, &split.unwrap(), amount);
        let (amount, split) = part(&orders, None, Some(&[pick("Pizza", 1000, 1)]), None).unwrap();
        assert_eq!(amount, 500);
        apply(&mut orders, &split.unwrap(), amount);
        assert_eq!(remaining(&orders), 0);
        assert!(part(&orders, Some(2), None, Some(&[])).is_err());
    }

    #[test]
    fn the_bill_shows_what_is_left_of_shared_items() {
        let mut orders = vec![OpenOrder { id: 1, total: 2000, paid_part: 0, items: vec![json!({"name": "Pizza", "price": 1000}), json!({"name": "Pizza", "price": 1000})] }];
        let (amount, split) = part(&orders, None, None, Some(&[share("Pizza", 1000, 1, 3)])).unwrap();
        apply(&mut orders, &split.unwrap(), amount);
        let open = lines(orders.iter().flat_map(|o| &o.items), true);
        assert_eq!(open[0]["count"], 2);
        assert_eq!(open[0]["paid"], 0);
        assert_eq!(open[0]["shared"], json!([{"of": 3, "left": 2, "owed": 666}]));
        assert!(lines(orders.iter().flat_map(|o| &o.items), false)[0]["shared"].is_null());
        // Paying one pizza as an item takes the whole one, so the shared one keeps its guests.
        let (amount, _) = part(&orders, None, Some(&[pick("Pizza", 1000, 1)]), None).unwrap();
        assert_eq!(amount, 1000);
        let (amount, _) = part(&orders, None, Some(&[pick("Pizza", 1000, 2)]), None).unwrap();
        assert_eq!(amount, 1666);
        // The guests left on the shared pizza pay their parts of what is owed.
        let (amount, _) = part(&orders, None, None, Some(&[share("Pizza", 1000, 1, 3)])).unwrap();
        assert_eq!(amount, 333);
    }

    #[test]
    fn paying_the_same_items_twice_is_reported() {
        let mut orders = bill();
        let split = Split::Items(vec![(2, 1)]);
        assert_eq!(apply(&mut orders, &split, 500), 0);
        assert_eq!(apply(&mut orders, &split, 500), 500);
    }
}
