// Checkout requests shaped like the HipsterShop load generator's.
//
// Google's locustfile (`third_party/microservices-demo/src/loadgenerator/
// locustfile.py`, `checkout`) posts a urlencoded form of ten fields filled by
// Faker, with the shop's cookies attached. This module produces the same shape
// from a fixed seed, so every run, and both servers within a run, receive the
// same sequence of requests. Values are drawn from small pools rather than
// Faker, which is all the servers can tell apart: they parse every field the
// same way whatever it says.

use crate::{CHECKOUT_URI, COOKIE_CURRENCY, COOKIE_PERSONALIZE, COOKIE_SAVE_CARD, COOKIE_SESSION_ID};

/// One checkout: the form body, the Cookie header value, and the email the
/// confirmation should echo back.
pub struct Checkout {
    pub body: String,
    pub cookie: String,
    pub email: String,
}

impl Checkout {
    /// The full HTTP/1.1 request, ready to write to a keep-alive connection.
    pub fn request_bytes(&self, port: u16) -> Vec<u8> {
        format!(
            "POST {CHECKOUT_URI} HTTP/1.1\r\n\
             Host: 127.0.0.1:{port}\r\n\
             User-Agent: checkout-loadgen\r\n\
             Accept: */*\r\n\
             Content-Type: application/x-www-form-urlencoded\r\n\
             Cookie: {}\r\n\
             Content-Length: {}\r\n\
             \r\n\
             {}",
            self.cookie,
            self.body.len(),
            self.body
        )
        .into_bytes()
    }
}

/// `n` checkouts from `seed`.
pub fn generate(n: usize, seed: u64) -> Vec<Checkout> {
    let mut rng = Rng(seed);
    (0..n).map(|_| checkout(&mut rng)).collect()
}

fn checkout(rng: &mut Rng) -> Checkout {
    let first = rng.pick(FIRST_NAMES);
    let last = rng.pick(LAST_NAMES);
    let email = format!(
        "{}.{}{}@{}",
        first.to_lowercase(),
        last.to_lowercase(),
        rng.range(1, 99),
        rng.pick(DOMAINS)
    );
    let street = format!(
        "{} {} {} Apt. {}",
        rng.range(100, 99999),
        rng.pick(LAST_NAMES),
        rng.pick(STREET_SUFFIXES),
        rng.range(1, 999)
    );
    let zip = format!("{:05}", rng.range(501, 99950));
    let city = format!("{} {}", rng.pick(CITY_PREFIXES), rng.pick(LAST_NAMES));
    let state = rng.pick(STATES);
    let country = rng.pick(COUNTRIES);
    // A 16-digit Visa number.
    let card = format!("4{:015}", rng.next() % 1_000_000_000_000_000);
    let month = rng.range(1, 12);
    // Theirs: next year through seventy years on.
    let year = rng.range(2027, 2097);
    let cvv = rng.range(100, 999);

    let fields: [(&str, String); 10] = [
        ("email", email.clone()),
        ("street_address", street),
        ("zip_code", zip),
        ("city", city),
        ("state", state.to_string()),
        ("country", country.to_string()),
        ("credit_card_number", card),
        ("credit_card_expiration_month", month.to_string()),
        ("credit_card_expiration_year", year.to_string()),
        ("credit_card_cvv", cvv.to_string()),
    ];
    let body = fields
        .iter()
        .map(|(k, v)| format!("{k}={}", urlencode(v)))
        .collect::<Vec<_>>()
        .join("&");

    let session = format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        rng.next() as u32,
        rng.next() as u16,
        rng.next() % 0x1000,
        0x8000 | (rng.next() % 0x4000),
        rng.next() % 0x1_0000_0000_0000
    );
    let on_off = |rng: &mut Rng| if rng.next() % 2 == 0 { "on" } else { "off" };
    let cookie = format!(
        "{COOKIE_SESSION_ID}={session}; {COOKIE_CURRENCY}={}; {COOKIE_SAVE_CARD}={}; {COOKIE_PERSONALIZE}={}",
        rng.pick(CURRENCIES),
        on_off(rng),
        on_off(rng)
    );

    Checkout { body, cookie, email }
}

/// application/x-www-form-urlencoded, as a browser or requests would send it.
fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'*' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// SplitMix64: deterministic, dependency-free, good enough to vary payloads.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `lo..=hi`.
    fn range(&mut self, lo: u64, hi: u64) -> u64 {
        lo + self.next() % (hi - lo + 1)
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[(self.next() % items.len() as u64) as usize]
    }
}

const FIRST_NAMES: &[&str] = &[
    "James", "Mary", "Robert", "Patricia", "John", "Jennifer", "Michael", "Linda", "David",
    "Elizabeth", "William", "Barbara", "Richard", "Susan", "Joseph", "Jessica",
];
const LAST_NAMES: &[&str] = &[
    "Smith", "Johnson", "Williams", "Brown", "Jones", "Garcia", "Miller", "Davis", "Rodriguez",
    "Martinez", "Hernandez", "Lopez", "Gonzalez", "Wilson", "Anderson", "Thomas",
];
const DOMAINS: &[&str] = &["example.com", "example.org", "example.net"];
const STREET_SUFFIXES: &[&str] = &["Street", "Avenue", "Crossing", "Lane", "Road", "Parkway"];
const CITY_PREFIXES: &[&str] = &["North", "South", "East", "West", "Port", "Lake", "New"];
const STATES: &[&str] = &["CA", "MA", "NY", "TX", "WA", "IL", "FL", "OR", "CO", "GA"];
const COUNTRIES: &[&str] = &[
    "United States of America", "Canada", "Saint Vincent and the Grenadines", "Japan",
    "Germany", "Brazil", "South Africa", "New Zealand", "Bosnia and Herzegovina", "Peru",
];
const CURRENCIES: &[&str] = &["USD", "EUR", "JPY", "CAD", "GBP", "TRY"];
