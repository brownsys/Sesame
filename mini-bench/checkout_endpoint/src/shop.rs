// What both servers return, and the constants that stand in for RPC results.
//
// `ShopPage`, `CheckoutResult` and `Ad` are copied from the HipsterShop's
// `common/src/frontend_common.rs` and `common/src/ads_types.rs`.

use serde::Serialize;

// Stand-ins for what the checkout, shipping and currency services return.
pub const ORDER_ID: &str = "8c3c2a1e-5f0b-4b6e-9d7a-2f4c1e0b9a77";
pub const TRACKING_ID: &str = "XK-29384756-HS";
pub const CURRENCIES: [&str; 4] = ["EUR", "USD", "JPY", "CAD"];

pub fn currencies() -> Vec<String> {
    CURRENCIES.iter().map(|c| c.to_string()).collect()
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Ad {
    pub redirect_url: String,
    pub text: String,
}

/// The full shop's pages: a page, and what their templates put around every
/// one of them.
#[derive(Serialize)]
pub struct ShopPage<T> {
    #[serde(flatten)]
    pub page: T,
    pub currencies: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cart_size: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ad: Option<Ad>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recommendations: Option<Vec<String>>,
}

/// JSON body returned by both checkout endpoints.
#[derive(Serialize)]
pub struct CheckoutResult {
    pub ok: bool,
    pub transaction_id: Option<String>,
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracking_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
}

impl CheckoutResult {
    pub fn ok(transaction_id: String) -> Self {
        Self {
            ok: true,
            transaction_id: Some(transaction_id),
            reason: None,
            tracking_id: None,
            email: None,
        }
    }

    pub fn shipped(mut self, tracking_id: String) -> Self {
        if !tracking_id.is_empty() {
            self.tracking_id = Some(tracking_id);
        }
        self
    }

    pub fn confirmed_to(mut self, email: String) -> Self {
        self.email = Some(email);
        self
    }
}
