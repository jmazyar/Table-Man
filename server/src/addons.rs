//! Add-ons: the parts of TableMan a restaurant turns on when it needs them, during Quick start or
//! later under More → Add-ons. The core (tables, kitchen, orders, menu, team, reports, backups) is
//! always there. Turning an add-on off hides it in the dashboard and on the guest page, and the
//! server refuses its requests; its data is kept, so turning it on again brings everything back.
//!
//! Each add-on is one entry in `CATALOG`. Where its on/off state lives depends on its kind: a
//! column of `owners` (the switches TableMan had before add-ons), a row of `addons`, or, for a
//! payment service, whether its account is connected under Payments.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, put},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    auth::{AuthUser, Role},
    db::*,
    error::*,
    util::*,
    St,
};

/// Where an add-on's on/off state is kept.
#[derive(Clone, Copy)]
pub enum Kind {
    /// A column of `owners`.
    Column(&'static str),
    /// A row of `addons`; with no row, the default.
    Switch { default_on: bool },
    /// A payment service: on while its account is connected under Payments.
    Connected(&'static str),
    /// Another service (services.rs): on while connected with its keys on the add-on page.
    Service(&'static crate::services::Service),
}

pub struct Addon {
    pub id: &'static str,
    pub group: &'static str,
    pub name: &'static str,
    pub summary: &'static str,
    pub kind: Kind,
    /// Countries (ISO codes) where it can be used; empty: everywhere.
    pub countries: &'static [&'static str],
    /// Where in the dashboard it is set up, such as "#payments".
    pub setup: Option<&'static str>,
    /// Another add-on it needs, such as tips needing the checkout screen.
    pub needs: Option<&'static str>,
}

/// The groups of the add-on page, in order: id, title, description.
pub const GROUPS: &[(&str, &str, &str)] = &[
    ("guests", "For your guests", "What guests can do by themselves: from their phone at the table, at the door and at home, or at a kiosk in the restaurant."),
    ("paying", "Taking payment", "Cash and your own card terminal always work. These add a checkout screen and payment services; each service charges its own fees."),
    ("delivery_apps", "Delivery apps", "Orders from delivery apps go straight to the kitchen, marked as paid in the app; accepting, starting, finishing or cancelling one tells the app. The apps and the services between them charge their own fees and connect only after an agreement: each card says whom to ask."),
    ("couriers", "Couriers", "A courier for your own delivery orders, sent with one tap from the order. TableMan shows where the courier is and the service's tracking page; the service charges per delivery."),
    ("booking_sites", "Booking sites", "Bookings made on these sites come into the Bookings tab every two minutes, and cancelling one here cancels it there where the site allows it. Each site lets other software connect only after an agreement with it: each card says whom to ask."),
    ("extras", "More", "Being found online, and a menu in more languages."),
];

const EUROPE: &[&str] = &[
    "AT", "BE", "BG", "CH", "CY", "CZ", "DE", "DK", "EE", "ES", "FI", "FR", "GB", "GR", "HR", "HU", "IE", "IS", "IT", "LI", "LT", "LU", "LV",
    "MT", "NL", "NO", "PL", "PT", "RO", "SE", "SI", "SK",
];
const STRIPE: &[&str] = &[
    "AU", "AT", "BE", "BR", "BG", "CA", "HR", "CY", "CZ", "DK", "EE", "FI", "FR", "DE", "GI", "GR", "HK", "HU", "IE", "IT", "JP", "LV", "LI",
    "LT", "LU", "MY", "MT", "MX", "NL", "NZ", "NO", "PL", "PT", "RO", "SG", "SK", "SI", "ES", "SE", "CH", "TH", "AE", "GB", "US",
];
const SUMUP: &[&str] = &[
    "AT", "BE", "BG", "BR", "CH", "CL", "CO", "CY", "CZ", "DE", "DK", "EE", "ES", "FI", "FR", "GB", "GR", "HR", "HU", "IE", "IT", "LT", "LU",
    "LV", "MT", "NL", "NO", "PE", "PL", "PT", "RO", "SE", "SI", "SK", "US",
];

pub const CATALOG: &[Addon] = &[
    Addon {
        id: "ordering",
        group: "guests",
        name: "Ordering from guests' phones",
        summary: "Guests scan the QR code on their table, order, and ask for water, help or the bill. Orders go straight to the kitchen.",
        kind: Kind::Column("ordering_enabled"),
        countries: &[],
        setup: Some("#tables"),
        needs: None,
    },
    Addon {
        id: "bookings",
        group: "guests",
        name: "Online bookings",
        summary: "Guests book a table on your guest page and get a confirmation. Staff can always enter phone bookings.",
        kind: Kind::Column("reservations_enabled"),
        countries: &[],
        setup: Some("#settings"),
        needs: None,
    },
    Addon {
        id: "delivery",
        group: "guests",
        name: "Your own delivery",
        summary: "Guests order for delivery on your guest page, with their address and phone number. Your own staff deliver.",
        kind: Kind::Column("delivery_enabled"),
        countries: &[],
        setup: None,
        needs: None,
    },
    Addon {
        id: "waitlist",
        group: "guests",
        name: "Waitlist",
        summary: "When every table is taken, guests join the queue from a QR code at the door and see on their phone when their table is ready.",
        kind: Kind::Column("waitlist_enabled"),
        countries: &[],
        setup: Some("#waitlist"),
        needs: None,
    },
    Addon {
        id: "kiosk",
        group: "guests",
        name: "Self-order kiosk",
        summary: "A touch screen in the restaurant where guests order and pay by themselves and get a number, and a self-checkout where they scan the barcodes of products.",
        kind: Kind::Switch { default_on: false },
        countries: &[],
        setup: Some("#kiosk"),
        needs: None,
    },
    Addon {
        id: "checkout",
        group: "paying",
        name: "Checkout screen",
        summary: "A tablet at the counter or the table: guests see their bill, split it and pay by card, phone or bank code, and get a receipt.",
        kind: Kind::Switch { default_on: true },
        countries: &[],
        setup: Some("#checkout"),
        needs: None,
    },
    Addon {
        id: "tips",
        group: "paying",
        name: "Tips",
        summary: "Guests can add 5, 10 or 15 % on the checkout screen.",
        kind: Kind::Column("tips_enabled"),
        countries: &[],
        setup: None,
        needs: Some("checkout"),
    },
    Addon {
        id: "stripe",
        group: "paying",
        name: "Stripe",
        summary: "Online payment and card readers: cards, Apple Pay, Google Pay and local methods, with your own Stripe account.",
        kind: Kind::Connected("stripe"),
        countries: STRIPE,
        setup: Some("#payments"),
        needs: None,
    },
    Addon {
        id: "mollie",
        group: "paying",
        name: "Mollie",
        summary: "Online payment in Europe: cards, iDEAL, Bancontact, Klarna and more, with your own Mollie account.",
        kind: Kind::Connected("mollie"),
        countries: EUROPE,
        setup: Some("#payments"),
        needs: None,
    },
    Addon {
        id: "paypal",
        group: "paying",
        name: "PayPal",
        summary: "Online payment with PayPal accounts and cards, with your own PayPal business account.",
        kind: Kind::Connected("paypal"),
        countries: &[],
        setup: Some("#payments"),
        needs: None,
    },
    Addon {
        id: "razorpay",
        group: "paying",
        name: "Razorpay",
        summary: "Online payment in India: UPI (Google Pay, PhonePe, Paytm), cards, net banking and wallets.",
        kind: Kind::Connected("razorpay"),
        countries: &["IN"],
        setup: Some("#payments"),
        needs: None,
    },
    Addon {
        id: "mercadopago",
        group: "paying",
        name: "Mercado Pago",
        summary: "Online payment in Latin America: cards, Pix, Mercado Pago accounts and local methods.",
        kind: Kind::Connected("mercadopago"),
        countries: &["AR", "BR", "CL", "CO", "MX", "PE", "UY"],
        setup: Some("#payments"),
        needs: None,
    },
    Addon {
        id: "paystack",
        group: "paying",
        name: "Paystack",
        summary: "Online payment in Africa: cards, bank transfers, USSD and mobile money.",
        kind: Kind::Connected("paystack"),
        countries: &["NG", "GH", "ZA", "KE", "CI"],
        setup: Some("#payments"),
        needs: None,
    },
    Addon {
        id: "sumup",
        group: "paying",
        name: "SumUp card readers",
        summary: "SumUp's card readers take the payment the checkout screen or staff send them.",
        kind: Kind::Connected("sumup"),
        countries: SUMUP,
        setup: Some("#payments"),
        needs: None,
    },
    Addon {
        id: "mergeport",
        group: "delivery_apps",
        name: "Wolt, Uber Eats, Lieferando and more (Mergeport)",
        summary: "Orders from Wolt, Uber Eats, Lieferando and Just Eat, foodora, Deliveroo and other apps, through one Mergeport connection.",
        kind: Kind::Service(&crate::services::MERGEPORT),
        countries: &[
            "AT", "BE", "CH", "CZ", "DE", "DK", "EE", "ES", "FI", "FR", "GB", "HU", "IE", "IT", "LT", "LU", "LV", "NL", "NO", "PL", "PT", "SE", "SK",
        ],
        setup: None,
        needs: None,
    },
    Addon {
        id: "hubrise",
        group: "delivery_apps",
        name: "Uber Eats, Deliveroo, Just Eat, Glovo, Wolt and more (HubRise)",
        summary: "Orders from Uber Eats, Deliveroo, Just Eat and Lieferando, Glovo, Wolt and many ordering websites, through one HubRise connection.",
        kind: Kind::Service(&crate::services::HUBRISE),
        countries: &[
            "AE", "AL", "AM", "AR", "AT", "AU", "AZ", "BE", "BG", "CA", "CH", "CI", "CL", "CR", "CY", "CZ", "DE", "DK", "DO", "EC", "EE", "ES", "FI", "FR", "GB", "GE", "GR", "GT", "HR", "HU", "IE", "IL", "IS", "IT", "JP", "KE", "KG", "KW", "KZ", "LK", "LT", "LU", "LV", "MA", "MD", "ME", "MK", "MT", "MX", "NG", "NL", "NO", "NZ", "PA", "PL", "PT", "RO", "RS", "SE", "SI", "SK", "SV", "TN", "TR", "TW", "UA", "UG", "US", "ZA",
        ],
        setup: None,
        needs: None,
    },
    Addon {
        id: "ifood",
        group: "delivery_apps",
        name: "iFood",
        summary: "Orders from iFood, fetched every 30 seconds, which also keeps your store open on iFood.",
        kind: Kind::Service(&crate::services::IFOOD),
        countries: &["BR"],
        setup: None,
        needs: None,
    },
    Addon {
        id: "thefork",
        group: "booking_sites",
        name: "TheFork",
        summary: "Bookings from TheFork and TripAdvisor (formerly also Bookatable).",
        kind: Kind::Service(&crate::services::THEFORK),
        countries: &["AT", "AU", "BE", "CH", "DE", "DK", "ES", "FR", "GB", "IT", "LU", "MC", "NL", "PT", "SE"],
        setup: None,
        needs: None,
    },
    Addon {
        id: "opentable",
        group: "booking_sites",
        name: "OpenTable",
        summary: "Bookings from OpenTable.",
        kind: Kind::Service(&crate::services::OPENTABLE),
        countries: &["AE", "AU", "CA", "DE", "GB", "HK", "IE", "JP", "MX", "NL", "NZ", "SG", "US"],
        setup: None,
        needs: None,
    },
    Addon {
        id: "collins",
        group: "booking_sites",
        name: "Collins (DesignMyNight)",
        summary: "Bookings from Collins and DesignMyNight.",
        kind: Kind::Service(&crate::services::COLLINS),
        countries: &["GB", "IE"],
        setup: None,
        needs: None,
    },
    Addon {
        id: "doordash_drive",
        group: "couriers",
        name: "DoorDash Drive",
        summary: "A DoorDash courier for your own delivery orders.",
        kind: Kind::Service(&crate::couriers::DOORDASH_DRIVE),
        countries: &["US", "CA", "AU", "NZ"],
        setup: None,
        needs: Some("delivery"),
    },
    Addon {
        id: "stuart",
        group: "couriers",
        name: "Stuart",
        summary: "A Stuart courier for your own delivery orders.",
        kind: Kind::Service(&crate::couriers::STUART),
        countries: &["FR", "GB", "ES", "PL", "PT"],
        setup: None,
        needs: Some("delivery"),
    },
    Addon {
        id: "google",
        group: "extras",
        name: "Google",
        summary: "Your menu, bookings and ordering from Google Search and Maps, and a button asking guests for a review.",
        kind: Kind::Switch { default_on: true },
        countries: &[],
        setup: Some("#google"),
        needs: None,
    },
    Addon {
        id: "languages",
        group: "extras",
        name: "Menu in more languages",
        summary: "Guests choose their language on the guest page; you add the translations of your dishes.",
        kind: Kind::Switch { default_on: true },
        countries: &[],
        setup: Some("#menu"),
        needs: None,
    },
];

pub fn find(id: &str) -> Option<&'static Addon> {
    CATALOG.iter().find(|a| a.id == id)
}

/// The ids of the add-ons that are on for a restaurant.
pub async fn enabled(c: &mut Conn, owner: i64) -> Result<Vec<&'static str>, ApiError> {
    let columns: Vec<&str> = CATALOG.iter().filter_map(|a| if let Kind::Column(column) = a.kind { Some(column) } else { None }).collect();
    let row = sqlx::query(&format!("SELECT {} FROM owners WHERE id=$1", columns.join(","))).bind(owner).fetch_one(&mut *c).await?;
    // A service is on while it has its keys.
    let switches: Vec<(String, bool)> = sqlx::query("SELECT addon_id,enabled,CASE WHEN secret IS NULL THEN 0 ELSE 1 END AS keyed FROM addons WHERE owner_id=$1")
        .bind(owner)
        .fetch_all(&mut *c)
        .await?
        .iter()
        .map(|r| -> Result<(String, bool), ApiError> {
            let id = r.text("addon_id")?;
            let service = find(&id).is_some_and(|a| matches!(a.kind, Kind::Service(_)));
            Ok((id, r.flag("enabled")? && (!service || r.flag("keyed")?)))
        })
        .collect::<Result<_, ApiError>>()?;
    let connected: Vec<String> = sqlx::query_scalar("SELECT provider FROM payment_accounts WHERE owner_id=$1").bind(owner).fetch_all(&mut *c).await?;
    let mut on = Vec::new();
    for addon in CATALOG {
        let state = match addon.kind {
            Kind::Column(column) => row.flag(column)?,
            Kind::Switch { default_on } => switches.iter().find(|(id, _)| id == addon.id).map(|(_, v)| *v).unwrap_or(default_on),
            Kind::Connected(provider) => connected.iter().any(|p| p == provider),
            Kind::Service(_) => switches.iter().find(|(id, _)| id == addon.id).is_some_and(|(_, v)| *v),
        };
        if state {
            on.push(addon.id);
        }
    }
    Ok(on)
}

/// Whether one add-on is on.
pub async fn is_on(c: &mut Conn, owner: i64, id: &str) -> Result<bool, ApiError> {
    Ok(enabled(c, owner).await?.contains(&id))
}

/// Refuses a request for an add-on that is off.
#[allow(dead_code)] // for the routes of the service add-ons
pub async fn require(c: &mut Conn, owner: i64, id: &str) -> Result<(), ApiError> {
    if is_on(c, owner, id).await? {
        return Ok(());
    }
    let name = find(id).map(|a| a.name).unwrap_or(id);
    Err(ApiError::new(StatusCode::FORBIDDEN, format!("{name} is turned off. A manager can turn it on under More → Add-ons.")))
}

pub fn routes() -> Router<St> {
    Router::new().route("/addons", get(list)).route("/addons/{id}", put(switch))
}

async fn list(State(st): State<St>, user: AuthUser) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    page(&st, owner).await
}

/// The add-on page's data: every add-on, whether it is on, and for services their fields and
/// how their last fetch went.
pub async fn page(st: &St, owner: i64) -> ApiResult {
    let mut c = st.db.acquire().await?;
    let country: Option<String> = sqlx::query_scalar("SELECT country_code FROM owners WHERE id=$1").bind(owner).fetch_one(&mut *c).await?;
    let on = enabled(&mut c, owner).await?;
    let mut services = std::collections::HashMap::new();
    for row in sqlx::query("SELECT addon_id,settings,CASE WHEN secret IS NULL THEN 0 ELSE 1 END AS keyed FROM addons WHERE owner_id=$1").bind(owner).fetch_all(&mut *c).await? {
        services.insert(row.text("addon_id")?, (row.text_opt("settings")?, row.flag("keyed")?));
    }
    let mut view = view(country.as_deref(), &on);
    for addon in view["addons"].as_array_mut().into_iter().flatten() {
        let id = addon["id"].as_str().unwrap_or_default().to_string();
        if let Some(Kind::Service(service)) = find(&id).map(|a| a.kind) {
            let (settings, keyed) = services.get(&id).cloned().unwrap_or((None, false));
            addon["service"] = crate::services::view(service, settings.as_deref(), keyed);
        }
    }
    Ok(Json(view))
}

fn view(country: Option<&str>, on: &[&str]) -> Value {
    let addons: Vec<Value> = CATALOG
        .iter()
        .map(|a| {
            let here = a.countries.is_empty() || country.is_some_and(|c| a.countries.contains(&c));
            json!({
                "id": a.id,
                "group": a.group,
                "name": a.name,
                "summary": a.summary,
                "on": on.contains(&a.id),
                // Services are switched on by connecting them, under Payments or with their keys here.
                "switch": !matches!(a.kind, Kind::Connected(_) | Kind::Service(_)),
                "here": here,
                "setup": a.setup,
                "needs": a.needs,
            })
        })
        .collect();
    let groups: Vec<Value> = GROUPS.iter().map(|(id, title, about)| json!({"id": id, "title": title, "about": about})).collect();
    json!({"country": country, "groups": groups, "addons": addons})
}

#[derive(Deserialize)]
struct Switch {
    on: bool,
}

async fn switch(State(st): State<St>, user: AuthUser, Path(id): Path<String>, Body(body): Body<Switch>) -> ApiResult {
    let owner = user.require(Role::Manager)?;
    let addon = find(&id).ok_or_else(|| not_found("No such add-on"))?;
    let _guard = st.lock.lock().await;
    let mut c = st.db.acquire().await?;
    if body.on {
        if let Some(needed) = addon.needs {
            if !is_on(&mut c, owner, needed).await? {
                let name = find(needed).map(|a| a.name).unwrap_or(needed);
                return Err(bad(format!("Turn on {name} first.")));
            }
        }
    }
    match addon.kind {
        Kind::Column(column) => {
            sqlx::query(&format!("UPDATE owners SET {column}=$1 WHERE id=$2")).bind(i64::from(body.on)).bind(owner).execute(&mut *c).await?;
        }
        Kind::Switch { .. } => {
            let changed = sqlx::query("UPDATE addons SET enabled=$1,updated_at=$2 WHERE owner_id=$3 AND addon_id=$4")
                .bind(i64::from(body.on))
                .bind(now_ms())
                .bind(owner)
                .bind(addon.id)
                .execute(&mut *c)
                .await?
                .rows_affected();
            if changed == 0 {
                sqlx::query("INSERT INTO addons (owner_id,addon_id,enabled,updated_at) VALUES ($1,$2,$3,$4)")
                    .bind(owner)
                    .bind(addon.id)
                    .bind(i64::from(body.on))
                    .bind(now_ms())
                    .execute(&mut *c)
                    .await?;
            }
        }
        Kind::Connected(_) => return Err(bad("Connect or disconnect this service under More → Payments.")),
        Kind::Service(_) => return Err(bad("Connect this service with its keys, or disconnect it, on the add-on page.")),
    }
    // What depends on it goes off with it, such as tips with the checkout screen.
    if !body.on {
        for dependent in CATALOG.iter().filter(|a| a.needs == Some(addon.id)) {
            if let Kind::Column(column) = dependent.kind {
                sqlx::query(&format!("UPDATE owners SET {column}=$1 WHERE id=$2")).bind(0i64).bind(owner).execute(&mut *c).await?;
            }
        }
    }
    drop(c);
    page(&st, owner).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_add_on_has_a_known_group_and_unique_id() {
        for (i, addon) in CATALOG.iter().enumerate() {
            assert!(GROUPS.iter().any(|(g, _, _)| *g == addon.group), "{} has an unknown group", addon.id);
            assert!(CATALOG[i + 1..].iter().all(|other| other.id != addon.id), "{} is listed twice", addon.id);
            if let Some(needed) = addon.needs {
                assert!(find(needed).is_some(), "{} needs an unknown add-on", addon.id);
            }
        }
    }

    #[test]
    fn services_outside_their_countries_are_marked() {
        let view = view(Some("IN"), &["ordering"]);
        let addons = view["addons"].as_array().unwrap();
        let get = |id: &str| addons.iter().find(|a| a["id"] == id).unwrap();
        assert_eq!(get("razorpay")["here"], true);
        assert_eq!(get("mollie")["here"], false);
        assert_eq!(get("paypal")["here"], true);
        assert_eq!(get("ordering")["on"], true);
        assert_eq!(get("stripe")["switch"], false);
    }
}
