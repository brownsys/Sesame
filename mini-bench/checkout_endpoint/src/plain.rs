// The plain Rocket checkout, copied from the HipsterShop baseline frontend
// (`ads/src/frontend_baseline.rs`, `checkout`).
//
// The RPCs are replaced: the order request is built as before and handed to
// `black_box` where `place_order` would send it, and the order, tracking id,
// recommendations and currencies come from `shop`.
//
// One deliberate difference from the baseline: the confirmation carries the
// shopper's email, as the Tahini handler's does, so both servers return the
// same bytes. That costs this handler one `String` clone, the same clone the
// Tahini handler makes of its email PCon.

use std::hint::black_box;

use rocket::form::Form;
use rocket::http::{Cookie, CookieJar};
use rocket::serde::json::Json as RocketJson;

use crate::shop::{self, CheckoutResult, ShopPage};
use crate::{
    COOKIE_CURRENCY, COOKIE_MAX_AGE_SECONDS, COOKIE_PERSONALIZE, COOKIE_SAVE_CARD,
    COOKIE_SESSION_ID, DEFAULT_CURRENCY,
};

// --- The form and the order request (`common/src/frontend_common.rs`,
// `baseline_types.rs`, `order_types.rs`). ---

#[derive(rocket::form::FromForm)]
pub struct CheckoutForm {
    pub email: String,
    pub street_address: String,
    pub city: String,
    pub state: String,
    pub country: String,
    pub zip_code: i32,
    pub credit_card_number: String,
    pub credit_card_cvv: i32,
    pub credit_card_expiration_month: i32,
    pub credit_card_expiration_year: i32,
}

impl CheckoutForm {
    pub fn address(&self) -> Address {
        Address {
            street_address: self.street_address.clone(),
            city: self.city.clone(),
            state: self.state.clone(),
            country: self.country.clone(),
            zip_code: self.zip_code,
        }
    }
}

pub struct Address {
    pub street_address: String,
    pub city: String,
    pub state: String,
    pub country: String,
    pub zip_code: i32,
}

pub struct CreditCardInfo {
    pub credit_card_number: String,
    pub credit_card_cvv: i32,
    pub credit_card_expiration_year: i32,
    pub credit_card_expiration_month: i32,
}

pub struct ShopOrderRequest {
    pub user_id: String,
    pub user_currency: String,
    pub address: Address,
    pub email: String,
    pub credit_card: CreditCardInfo,
    pub save_payment_info: bool,
}

// --- Cookies (`common/src/session.rs`, `common/src/frontend_common.rs`). ---

fn session_id_or_new(jar: &CookieJar<'_>) -> String {
    let existing = session_id_from(jar);
    if !existing.is_empty() {
        return existing;
    }
    let minted = uuid::Uuid::new_v4().to_string();
    jar.add(
        Cookie::build(COOKIE_SESSION_ID, minted.clone())
            .path("/")
            .max_age(time::Duration::seconds(COOKIE_MAX_AGE_SECONDS))
            .finish(),
    );
    minted
}

fn session_id_from(jar: &CookieJar<'_>) -> String {
    jar.get(COOKIE_SESSION_ID)
        .map(|c| c.value().to_string())
        .unwrap_or_default()
}

fn currency_from(jar: &CookieJar<'_>) -> String {
    jar.get(COOKIE_CURRENCY)
        .map(|c| c.value().to_string())
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| DEFAULT_CURRENCY.to_string())
}

fn personalize_from(jar: &CookieJar<'_>) -> bool {
    jar.get(COOKIE_PERSONALIZE)
        .map(|c| c.value() == "on")
        .unwrap_or(false)
}

fn save_card_consent(jar: &CookieJar<'_>) -> bool {
    jar.get(COOKIE_SAVE_CARD)
        .map(|c| c.value() == "on")
        .unwrap_or(false)
}

// --- The endpoint. ---

type Page = RocketJson<serde_json::Value>;

fn page<T: serde::Serialize>(body: T) -> Page {
    RocketJson(serde_json::to_value(body).unwrap())
}

#[rocket::post("/cart/checkout", data = "<form>")]
async fn checkout(cookies: &CookieJar<'_>, form: Form<CheckoutForm>) -> Page {
    let form = form.into_inner();
    let session = session_id_or_new(cookies);
    let consent = personalize_from(cookies);
    let req = ShopOrderRequest {
        user_id: session.clone(),
        user_currency: currency_from(cookies),
        address: form.address(),
        email: form.email.clone(),
        credit_card: CreditCardInfo {
            credit_card_number: form.credit_card_number,
            credit_card_cvv: form.credit_card_cvv,
            credit_card_expiration_month: form.credit_card_expiration_month,
            credit_card_expiration_year: form.credit_card_expiration_year,
        },
        save_payment_info: save_card_consent(cookies),
    };
    // Where `place_order` would send the request.
    black_box(req);
    // Where `recommended(&session, Vec::new(), consent)` would be called.
    black_box((&session, consent));
    let recommendations: Vec<String> = Vec::new();
    let currencies = shop::currencies();
    let result = CheckoutResult::ok(shop::ORDER_ID.to_string())
        .shipped(shop::TRACKING_ID.to_string())
        .confirmed_to(form.email);
    page(ShopPage {
        page: result,
        currencies,
        cart_size: None,
        ad: None,
        recommendations: Some(recommendations),
    })
}

pub fn server() -> rocket::Rocket<rocket::Build> {
    rocket::build().mount("/", rocket::routes![checkout])
}
