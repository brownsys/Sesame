// The HipsterShop checkout endpoint, served by plain Rocket and by SesameRocket.
//
// Both versions are copied from the Tahini HipsterShop full-shop frontends
// (`examples/hipster-shop/ads/src/frontend_{baseline,tahini}.rs`): the same
// form, the same cookies, the same context, the same return types, and the
// same success path. What the real handlers get from RPCs -- an order, a
// tracking id, recommendations, the currency list -- is replaced by constants
// in `shop`, so the only work left is what each framework does around the
// handler. Every policy is `NoPolicy`, so policy construction and checks cost
// as little as Sesame allows.

pub mod payload;
pub mod plain;
pub mod sesame;
pub mod shop;

use std::fmt;
use std::str::FromStr;

// Cookie names and the default currency, from `hipster_shop_policies::session`.
pub const COOKIE_SESSION_ID: &str = "shop_session-id";
pub const COOKIE_CURRENCY: &str = "shop_currency";
pub const COOKIE_SAVE_CARD: &str = "shop_save_card";
pub const COOKIE_PERSONALIZE: &str = "shop_personalize";
pub const COOKIE_MAX_AGE_SECONDS: i64 = 60 * 60 * 48;
pub const DEFAULT_CURRENCY: &str = "USD";

pub const CHECKOUT_URI: &str = "/cart/checkout";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Plain,
    Sesame,
}

impl fmt::Display for Variant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Variant::Plain => "plain",
            Variant::Sesame => "sesame",
        })
    }
}

impl FromStr for Variant {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "plain" => Ok(Variant::Plain),
            "sesame" => Ok(Variant::Sesame),
            _ => Err(format!("unknown variant {s:?}, expected plain or sesame")),
        }
    }
}

// Configure Rocket through the environment before either server is built.
// `SesameRocket::build` wraps `rocket::build()` and takes no figment, so the
// environment is the one lever that reaches both servers identically.
//
// Logging is off because Rocket logs every request, which would cost more
// than some of what is being measured.
pub fn configure(port: u16, workers: usize) {
    std::env::set_var("ROCKET_ADDRESS", "127.0.0.1");
    std::env::set_var("ROCKET_PORT", port.to_string());
    std::env::set_var("ROCKET_WORKERS", workers.to_string());
    std::env::set_var("ROCKET_LOG_LEVEL", "off");
    std::env::set_var("ROCKET_CLI_COLORS", "false");
}
