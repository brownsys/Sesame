# checkout_endpoint micro-benchmark

Measures what SesameRocket costs per request compared with the plain Rocket
fork, on the HipsterShop's `POST /cart/checkout`, over real HTTP.

It was built to test a suspicion raised by the Tahini HipsterShop experiment
(`Tahini/experiments/hipster-shop`): the frontend is the bottleneck in every
configuration, and at 2000 req/s Tahini's frontend is 86% busy against the
baselines' 77–78%. Tahini saturates about 20% lower (about 4200–4350 req/s
against 5300–5400). Is SesameRocket's request handling a meaningful part of
that extra CPU?

```
cargo build -p checkout_endpoint --release
./target/release/loadgen                                   # 10 rounds x 10k requests per server
./target/release/loadgen --requests 50000                  # longer
taskset -c 8 ./target/release/loadgen --server-cpus 4      # client and servers on separate cores
```

`loadgen` spawns both servers (`target/release/server plain|sesame`) on ports
18001 and 18002, so build first rather than `cargo run`. Flags: `--requests`,
`--rounds`, `--warmup`, `--payloads`, `--workers` (Rocket workers, default 1),
`--server-cpus` (a `taskset` CPU list for the servers), and `--seed`.

## The two endpoints

Both are copied from the HipsterShop full-shop frontends,
`examples/hipster-shop/ads/src/frontend_baseline.rs` and `frontend_tahini.rs`:

|                 | plain (`src/plain.rs`)                                | sesame (`src/sesame.rs`)                                                     |
|-----------------|-------------------------------------------------------|------------------------------------------------------------------------------|
| form            | `Form<CheckoutForm>`, 10 fields: 6 `String`, 4 `i32`  | `PConForm<CheckoutForm>`, the same fields as `PCon<_, NoPolicy>`             |
| cookies         | `&CookieJar`: session, currency, personalize, save-card | `PConCookieJar`: currency through `currency_from_pcon`                    |
| context         | none                                                  | `Context<HipsterContext>`, from `PCon<SessionId, NoPolicy>` via `local_cache` |
| order request   | `ShopOrderRequest`, address cloned out of the form    | `TahiniShopOrderRequest`, fields moved through `into_checkout`               |
| success path    | `ShopPage<CheckoutResult>` through `serde_json::to_value` | `fold` of (tracking id, email, recommendations), verified region, `respond` |
| return type     | `RocketJson<serde_json::Value>`                       | `ContextResponse<(ContentType, String), AnyPolicy, HipsterContext>`          |

Every policy is `NoPolicy`, so policies cost as little as Sesame allows. The
RPCs are stubbed:

- The order request is built as before and passed to `black_box` where
  `place_order` would have sent it.
- The order id, tracking id, recommendations and currency list are constants
  (`src/shop.rs`). The Sesame handler keeps the tracking id and recommendations
  as PCons, as the RPCs return them.

Two differences are deliberate:

- **The email in the confirmation.** The plain handler includes the shopper's
  email, as the Tahini handler does but the baseline does not. This costs it
  one `String` clone, the same clone the Tahini handler makes of its email PCon.
- **The bytes of the response body.** Plain serializes through
  `serde_json::Value`, which orders keys alphabetically. Sesame serializes the
  struct directly, in field order. So the two bodies are equal as JSON and the
  same length, but not byte-identical. This is how the two Tahini frontends
  behave, so it is kept. It costs plain one extra serialization step.

## The load generator

`src/payload.rs` generates checkouts shaped like Google's locustfile `checkout`
task: a urlencoded form of the ten fields with Faker-like values, and the four
shop cookies. Values come from a fixed seed, and both servers get the same
sequence of requests. A form body is about 264 bytes and a whole request about
554.

`loadgen`:

1. Spawns both servers and refuses to start if a port is already taken.
2. Validates 100 payloads against both servers. Each must return 200, bodies of
   the same length, equal JSON, the request's email echoed back, and `ok: true`.
3. Warms each server up with 5000 requests.
4. Runs rounds that alternate between the servers and alternate which server
   goes first. Each round opens a fresh keep-alive connection, sends 200
   untimed requests, then the timed ones, one at a time.

The client is single threaded and closed loop. It writes prebuilt request bytes
to a `TcpStream` and reads each response by `Content-Length`, so its own cost is
small and the same for both servers.

It measures two things:

- **Latency**, from writing the request to reading the last byte of the
  response.
- **Server CPU per request.** This is the CPU time the server process used
  during the timed requests, summed over all its threads from
  `/proc/<pid>/task/*/schedstat` (nanosecond resolution), divided by the
  request count. This is the number that decides where a server saturates, so
  it is the one to compare with the Tahini results.

## Results

These were measured on 2026-12-02, on an AMD Ryzen 9 9900X (12 cores, 24
threads) with the `performance` governor, using 1 Rocket worker. In the tables,
± is the standard deviation of the per-round means.

**Unpinned, 10 rounds x 50,000 requests per server:**

| server | mean µs | p50 | p90 | p99 | p99.9 | req/s | server CPU µs/req |
|---|---:|---:|---:|---:|---:|---:|---:|
| plain  | 13.8 ± 0.1 | 13.2 | 14.7 | 20.6 | 32.8 | 72062 | 11.7 ± 0.1 |
| sesame | 14.3 ± 0.1 | 13.6 | 15.2 | 21.4 | 34.5 | 69875 | 12.2 ± 0.1 |

**Servers pinned to CPU 4 and client to CPU 8, 10 rounds x 50,000 requests:**

| server | mean µs | p50 | p90 | p99 | p99.9 | req/s | server CPU µs/req |
|---|---:|---:|---:|---:|---:|---:|---:|
| plain  | 20.6 ± 1.0 | 18.7 | 21.3 | 28.8 | 124.3 | 48382 | 14.6 ± 0.3 |
| sesame | 20.8 ± 1.2 | 18.8 | 21.2 | 29.1 | 137.5 | 47928 | 14.8 ± 0.3 |

The default run (10 rounds x 10,000 requests) agrees with the unpinned run:
+0.3 µs mean latency and +0.4 µs CPU per request.

Pinning makes both servers slower. Each server's threads share one core, and
the latency spread across rounds grows. The difference between the two servers
stays within the same range, though.

**SesameRocket adds about 0.2–0.5 µs of server CPU per request (1–4%) on this
endpoint.** That figure includes the boxed route future, the `Context` guard
(with its `route.uri.to_string()`), the `PCon` wrapping of every form field and
cookie, the `fold`, the two verified regions, and the response policy check.

### Against the Tahini numbers

This comparison is rough arithmetic, not a measurement. At 2000 req/s on the
frontend's 2 vCPUs:

- The baselines use about 0.775 × 2 s / 2000 ≈ 775 µs of CPU per request.
- Tahini uses about 0.86 × 2 s / 2000 ≈ 860 µs.

That is roughly 85 µs of extra CPU per request, averaged over the shop's mix of
endpoints. The SesameRocket handling measured here is about 0.4 µs of that,
under 1%.

What this benchmark leaves out, and so where the rest of the gap must be:

- **Real policies.** Each field's `FrontendPolicy::from_request` calls
  `ShopPolicies(request)` (`policies/src/frontend.rs`). Here every policy is
  `NoPolicy`, which costs nothing.
- **Policy checks on real policies**, at the response and anywhere else values
  are opened.
- **The Tahini RPC layer:** serializing PCons, and the other work Tahini does
  around each RPC that the frontend makes. Most pages make several.
- **TLS and attestation.** These are the same in both arms of the Tahini
  comparison, apart from the sidecar.

Concurrency could also matter, through contention or allocation behavior with
many connections. A locust run against these two servers, using the
HipsterShop locustfile's `checkout` task, would test whether the per-request
CPU difference measured here predicts their saturation points.
