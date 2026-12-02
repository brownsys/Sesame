// The SesameRocket checkout, copied from the HipsterShop Tahini frontend
// (`ads/src/frontend_tahini.rs`, `checkout`), with every policy replaced by
// `NoPolicy`.
//
// The RPCs are replaced as in `plain`: the order request is built and handed
// to `black_box` where `place_order` would send it, and the order, tracking id,
// recommendations and currencies come from `shop`. The tracking id and the
// recommendations stay PCons, as the RPCs return them, so the success path
// folds and renders them exactly as the Tahini handler does.

use std::hint::black_box;

use rocket::http::{ContentType, Cookie};
use rocket::Request;
use serde::Serialize;

use sesame::context::Context;
use sesame::pcon::PCon;
use sesame::policy::{AnyPolicy, AnyPolicyable, NoPolicy};
use sesame::verified::VerifiedRegion;
use sesame::SesameType;
use sesame_rocket::rocket::{
    post, routes, ContextResponse, FromPConForm, FromPConRequest, PConCookieJar, PConForm,
    PConRequest, PConRequestOutcome, SesameRocket,
};

use crate::shop::{self, CheckoutResult, ShopPage};
use crate::{COOKIE_CURRENCY, COOKIE_MAX_AGE_SECONDS, COOKIE_SESSION_ID, DEFAULT_CURRENCY};

// --- The context (`policies/src/context.rs`, `policies/src/frontend.rs`). ---

#[derive(SesameType, Clone, Debug)]
pub struct HipsterContext {
    /// The session. Empty means nobody, and matches no owner.
    pub user_id: PCon<String, NoPolicy>,
}

impl HipsterContext {
    pub fn session(&self) -> String {
        self.user_id.clone().discard_box()
    }
}

struct CachedSession(String);

/// The session this request belongs to, minted if it has none. Cached per
/// request so every policy built from the request agrees on one id.
pub fn session_id(request: &Request<'_>) -> String {
    request
        .local_cache(|| {
            if let Some(c) = request.cookies().get(COOKIE_SESSION_ID) {
                if !c.value().is_empty() {
                    return CachedSession(c.value().to_string());
                }
            }
            let minted = uuid::Uuid::new_v4().to_string();
            request.cookies().add(
                Cookie::build(COOKIE_SESSION_ID, minted.clone())
                    .path("/")
                    .max_age(time::Duration::seconds(COOKIE_MAX_AGE_SECONDS))
                    .finish(),
            );
            CachedSession(minted)
        })
        .0
        .clone()
}

/// The session, as a plain Rocket request guard, only ever taken wrapped as
/// `PCon<SessionId, NoPolicy>` through Sesame's generic guard.
pub struct SessionId(pub String);

#[rocket::async_trait]
impl<'r> rocket::request::FromRequest<'r> for SessionId {
    type Error = std::convert::Infallible;

    async fn from_request(request: &'r Request<'_>) -> rocket::request::Outcome<Self, Self::Error> {
        rocket::request::Outcome::Success(SessionId(session_id(request)))
    }
}

#[rocket::async_trait]
impl<'a, 'r> FromPConRequest<'a, 'r> for HipsterContext {
    type PConError = ();

    async fn from_pcon_request(
        request: PConRequest<'a, 'r>,
    ) -> PConRequestOutcome<Self, Self::PConError> {
        use rocket::outcome::Outcome::{Failure, Forward, Success};
        match request.guard::<PCon<SessionId, NoPolicy>>().await {
            Success(session) => Success(HipsterContext {
                user_id: session.into_verified(VerifiedRegion::new(|s: SessionId| s.0)),
            }),
            Failure((status, _)) => Failure((status, ())),
            Forward(f) => Forward(f),
        }
    }
}

// --- The form (`common/src/checkout_form.rs`). ---

#[derive(FromPConForm)]
pub struct CheckoutForm {
    pub email: PCon<String, NoPolicy>,
    pub street_address: PCon<String, NoPolicy>,
    pub city: PCon<String, NoPolicy>,
    pub state: PCon<String, NoPolicy>,
    pub country: PCon<String, NoPolicy>,
    pub zip_code: PCon<i32, NoPolicy>,
    pub credit_card_number: PCon<String, NoPolicy>,
    pub credit_card_cvv: PCon<i32, NoPolicy>,
    pub credit_card_expiration_month: PCon<i32, NoPolicy>,
    pub credit_card_expiration_year: PCon<i32, NoPolicy>,
}

pub struct Card {
    pub cc_number: PCon<String, NoPolicy>,
    pub cc_cvv: PCon<i32, NoPolicy>,
    pub cc_exp_month: PCon<i32, NoPolicy>,
    pub cc_exp_year: PCon<i32, NoPolicy>,
}

pub struct Checkout {
    pub email: PCon<String, NoPolicy>,
    pub address: TahiniAddress,
    pub card: Card,
}

impl CheckoutForm {
    pub fn into_checkout(self) -> Checkout {
        Checkout {
            email: self.email,
            address: TahiniAddress {
                street_address: self.street_address,
                city: self.city,
                state: self.state,
                country: self.country,
                zip_code: self.zip_code,
            },
            card: Card {
                cc_number: self.credit_card_number,
                cc_cvv: self.credit_card_cvv,
                cc_exp_month: self.credit_card_expiration_month,
                cc_exp_year: self.credit_card_expiration_year,
            },
        }
    }
}

// --- The order request (`common/src/tahini_types.rs`, `order_types.rs`). ---

pub struct TahiniAddress {
    pub street_address: PCon<String, NoPolicy>,
    pub city: PCon<String, NoPolicy>,
    pub state: PCon<String, NoPolicy>,
    pub country: PCon<String, NoPolicy>,
    pub zip_code: PCon<i32, NoPolicy>,
}

pub struct TahiniShopOrderRequest {
    pub user_id: String,
    pub user_currency: String,
    pub address: TahiniAddress,
    pub email: PCon<String, NoPolicy>,
    pub cc_number: PCon<String, NoPolicy>,
    pub cc_cvv: PCon<i32, NoPolicy>,
    pub cc_exp_month: PCon<i32, NoPolicy>,
    pub cc_exp_year: PCon<i32, NoPolicy>,
}

// --- Cookies and responses (`common/src/session.rs`,
// `common/src/tahini_response.rs`). ---

pub fn currency_from_pcon(jar: &PConCookieJar<'_, '_>) -> String {
    match jar.get::<NoPolicy>(COOKIE_CURRENCY) {
        Some(cookie) => {
            let wrapped: PCon<String, NoPolicy> = cookie.into();
            let code = wrapped.discard_box();
            if code.is_empty() {
                DEFAULT_CURRENCY.to_string()
            } else {
                code
            }
        }
        None => DEFAULT_CURRENCY.to_string(),
    }
}

pub type Response = ContextResponse<(ContentType, String), AnyPolicy, HipsterContext>;

/// A labelled value as a JSON response, checked as it is written.
pub fn respond<T: Serialize + 'static, P: AnyPolicyable>(
    value: PCon<T, P>,
    ctx: Context<HipsterContext>,
) -> Response {
    let body = value.into_verified(VerifiedRegion::new(|v: T| {
        (ContentType::JSON, serde_json::to_string(&v).expect("serializes"))
    }));
    ContextResponse(body.into_any_policy_no_clone(), ctx)
}

/// This request's session, for addressing an RPC.
pub fn session(ctx: &Context<HipsterContext>) -> String {
    ctx.data().map(HipsterContext::session).unwrap_or_default()
}

// --- The endpoint. ---

#[post("/cart/checkout", data = "<form>")]
async fn checkout(
    cookies: PConCookieJar<'_, '_>,
    form: PConForm<CheckoutForm>,
    ctx: Context<HipsterContext>,
) -> Response {
    let sid = session(&ctx);
    let Checkout { email, address, card } = form.into_inner().into_checkout();
    let req = TahiniShopOrderRequest {
        user_id: sid.clone(),
        user_currency: currency_from_pcon(&cookies),
        address,
        email: email.clone(),
        cc_number: card.cc_number,
        cc_cvv: card.cc_cvv,
        cc_exp_month: card.cc_exp_month,
        cc_exp_year: card.cc_exp_year,
    };
    // Where `place_order` would send the request; it returns the order id
    // and a labelled tracking id.
    black_box(req);
    let order_id = shop::ORDER_ID.to_string();
    let shipping_tracking_id = PCon::new(shop::TRACKING_ID.to_string(), NoPolicy {});
    // Where `recommended_for_viewing(&sid, nothing)` would be called.
    let nothing: PCon<Vec<String>, NoPolicy> = PCon::new(Vec::new(), NoPolicy {});
    black_box((&sid, nothing));
    let recommendations: PCon<Vec<String>, NoPolicy> = PCon::new(Vec::new(), NoPolicy {});
    let currencies = shop::currencies();
    let all: PCon<(String, String, Vec<String>), AnyPolicy> =
        sesame::fold::fold((shipping_tracking_id, email, recommendations))
            .expect("a tuple of PCons folds");
    respond(
        all.into_verified(VerifiedRegion::new(
            move |(tracking, email, recs): (String, String, Vec<String>)| ShopPage {
                page: CheckoutResult::ok(order_id).shipped(tracking).confirmed_to(email),
                currencies,
                cart_size: None,
                ad: None,
                recommendations: Some(recs),
            },
        )),
        ctx,
    )
}

pub fn server() -> SesameRocket<rocket::Build> {
    SesameRocket::build().mount("/", routes![checkout])
}
