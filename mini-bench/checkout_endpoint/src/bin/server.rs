// Serve the checkout endpoint over HTTP on 127.0.0.1.
//
//   server <plain|sesame> [--port N] [--workers N]
//
// The load generator spawns one of these per variant, so each server runs in
// its own process and its CPU time can be read from /proc.

use checkout_endpoint::{configure, plain, sesame, Variant};

const USAGE: &str = "usage: server <plain|sesame> [--port N] [--workers N]";

fn main() {
    let mut args = std::env::args().skip(1);
    let variant: Variant = args
        .next()
        .unwrap_or_else(|| panic!("{USAGE}"))
        .parse()
        .unwrap_or_else(|e| panic!("{e}\n{USAGE}"));

    let mut port: u16 = 8000;
    let mut workers: usize = 1;
    while let Some(flag) = args.next() {
        let value = args.next().unwrap_or_else(|| panic!("{flag} needs a value\n{USAGE}"));
        match flag.as_str() {
            "--port" => port = value.parse().expect("--port takes a number"),
            "--workers" => workers = value.parse().expect("--workers takes a number"),
            _ => panic!("unknown flag {flag}\n{USAGE}"),
        }
    }

    // Must happen before either server is built.
    configure(port, workers);

    let runtime = rocket::tokio::runtime::Builder::new_multi_thread()
        .worker_threads(workers)
        .enable_all()
        .build()
        .expect("tokio runtime");
    let result = runtime.block_on(async {
        match variant {
            Variant::Plain => plain::server().launch().await,
            Variant::Sesame => sesame::server().launch().await,
        }
    });
    if let Err(e) = result {
        eprintln!("{variant} server failed: {e}");
        std::process::exit(1);
    }
}
