// Single-threaded closed-loop load generator for the checkout endpoint.
//
//   loadgen [--requests N] [--rounds N] [--warmup N] [--payloads N]
//           [--workers N] [--server-cpus LIST] [--seed N]
//
// Spawns the plain and the Sesame server as child processes, checks that they
// answer the same requests the same way, then sends each the same sequence of
// checkouts over one keep-alive connection, one request at a time. Rounds
// alternate between the servers, and which one goes first, so drift on the
// machine lands on both.
//
// Two measurements per server:
//   - latency: client-side, from writing the request to reading the last byte
//     of the response.
//   - server CPU per request: CPU time the server process spent during the
//     timed requests, summed over its threads from /proc/<pid>/task/*/schedstat
//     (nanosecond resolution), divided by the request count. This is the number
//     that decides where a server saturates under load.
//
// The client writes prebuilt request bytes and reads responses by
// Content-Length, so its own cost is small and the same for both servers.

use std::hint::black_box;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use checkout_endpoint::payload::{self, Checkout};
use checkout_endpoint::Variant;

const USAGE: &str = "usage: loadgen [--requests N] [--rounds N] [--warmup N] [--payloads N] \
                     [--workers N] [--server-cpus LIST] [--seed N]";

// Untimed requests on each fresh connection, before a round's timed ones.
const ROUND_WARMUP: usize = 200;
// Payloads whose responses are compared between the servers before timing.
const VALIDATE: usize = 100;

struct Args {
    requests: usize,
    rounds: usize,
    warmup: usize,
    payloads: usize,
    workers: usize,
    server_cpus: Option<String>,
    seed: u64,
}

impl Args {
    fn parse() -> Self {
        let mut a = Args {
            requests: 10_000,
            rounds: 10,
            warmup: 5_000,
            payloads: 1_000,
            workers: 1,
            server_cpus: None,
            seed: 0x5E5A_3E,
        };
        let mut it = std::env::args().skip(1);
        while let Some(flag) = it.next() {
            let value = it.next().unwrap_or_else(|| panic!("{flag} needs a value\n{USAGE}"));
            let num = || value.parse::<usize>().unwrap_or_else(|_| panic!("{flag} takes a number"));
            match flag.as_str() {
                "--requests" => a.requests = num(),
                "--rounds" => a.rounds = num(),
                "--warmup" => a.warmup = num(),
                "--payloads" => a.payloads = num(),
                "--workers" => a.workers = num(),
                "--seed" => a.seed = num() as u64,
                "--server-cpus" => a.server_cpus = Some(value),
                _ => panic!("unknown flag {flag}\n{USAGE}"),
            }
        }
        assert!(a.payloads > 0 && a.requests > 0 && a.rounds > 0, "counts must be positive");
        a
    }
}

// --- Servers. ---

const VARIANTS: [Variant; 2] = [Variant::Plain, Variant::Sesame];

fn port_of(variant: Variant) -> u16 {
    match variant {
        Variant::Plain => 18001,
        Variant::Sesame => 18002,
    }
}

/// A server child process, killed when dropped so a panic does not leave it
/// holding its port.
struct Server {
    variant: Variant,
    child: Child,
}

impl Server {
    fn spawn(variant: Variant, args: &Args) -> Server {
        let port = port_of(variant);
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            panic!("port {port} is already in use; is a server from an earlier run still up?");
        }
        // The server binary is built next to this one.
        let bin: PathBuf = std::env::current_exe()
            .expect("current exe")
            .with_file_name("server");
        let mut cmd = match &args.server_cpus {
            // taskset execs the server, so the child's pid is the server's.
            Some(cpus) => {
                let mut c = Command::new("taskset");
                c.arg("-c").arg(cpus).arg(&bin);
                c
            }
            None => Command::new(&bin),
        };
        cmd.arg(variant.to_string())
            .arg("--port")
            .arg(port.to_string())
            .arg("--workers")
            .arg(args.workers.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit());
        let child = cmd.spawn().unwrap_or_else(|e| panic!("spawning {}: {e}", bin.display()));
        let mut server = Server { variant, child };
        server.wait_ready();
        server
    }

    fn wait_ready(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(status) = self.child.try_wait().expect("try_wait") {
                panic!("{} server exited during startup: {status}", self.variant);
            }
            if TcpStream::connect(("127.0.0.1", port_of(self.variant))).is_ok() {
                return;
            }
            if Instant::now() > deadline {
                panic!("{} server did not start listening within 10s", self.variant);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// CPU time of every thread of the server, in nanoseconds.
    fn cpu_ns(&self) -> u64 {
        let tasks = format!("/proc/{}/task", self.child.id());
        std::fs::read_dir(&tasks)
            .unwrap_or_else(|e| panic!("reading {tasks}: {e}"))
            .filter_map(|t| std::fs::read_to_string(t.ok()?.path().join("schedstat")).ok())
            .map(|s| s.split_whitespace().next().unwrap_or("0").parse::<u64>().unwrap_or(0))
            .sum()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// --- The client. ---

/// One keep-alive HTTP/1.1 connection that sends a request and reads its
/// response, reusing one buffer.
struct Conn {
    stream: TcpStream,
    buf: Vec<u8>,
}

struct Reply {
    status: u16,
    body_start: usize,
}

impl Conn {
    fn open(port: u16) -> Conn {
        let stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        stream.set_nodelay(true).expect("nodelay");
        Conn { stream, buf: Vec::with_capacity(16 * 1024) }
    }

    fn roundtrip(&mut self, request: &[u8]) -> io::Result<Reply> {
        self.stream.write_all(request)?;
        self.buf.clear();
        let mut chunk = [0u8; 8192];
        // Read until the end of the headers.
        let header_end = loop {
            let n = self.stream.read(&mut chunk)?;
            if n == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "connection closed"));
            }
            let from = self.buf.len().saturating_sub(3);
            self.buf.extend_from_slice(&chunk[..n]);
            if let Some(i) = find(&self.buf[from..], b"\r\n\r\n") {
                break from + i + 4;
            }
        };
        let headers = &self.buf[..header_end];
        let status = parse_status(headers)?;
        let length = content_length(headers)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "no Content-Length"))?;
        // Read the rest of the body.
        while self.buf.len() < header_end + length {
            let n = self.stream.read(&mut chunk)?;
            if n == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "connection closed"));
            }
            self.buf.extend_from_slice(&chunk[..n]);
        }
        Ok(Reply { status, body_start: header_end })
    }

    fn body(&self, reply: &Reply) -> &[u8] {
        &self.buf[reply.body_start..]
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn parse_status(headers: &[u8]) -> io::Result<u16> {
    // "HTTP/1.1 200 OK"
    headers
        .get(9..12)
        .and_then(|s| std::str::from_utf8(s).ok())
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "bad status line"))
}

fn content_length(headers: &[u8]) -> Option<usize> {
    let text = std::str::from_utf8(headers).ok()?;
    text.split("\r\n").find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if name.eq_ignore_ascii_case("content-length") {
            value.trim().parse().ok()
        } else {
            None
        }
    })
}

// --- Validation. ---

/// Both servers must answer each payload with 200, the same body length, and
/// the same JSON, which echoes the payload's email. The bytes may differ:
/// plain serializes through `serde_json::Value`, which orders keys
/// alphabetically, and Sesame serializes the struct in field order, as the
/// HipsterShop frontends do.
fn validate(checkouts: &[Checkout], requests: &[Vec<Vec<u8>>; 2]) {
    let mut conns = VARIANTS.map(|v| Conn::open(port_of(v)));
    let n = VALIDATE.min(checkouts.len());
    for i in 0..n {
        let mut bodies = Vec::new();
        for (v, conn) in conns.iter_mut().enumerate() {
            let reply = conn.roundtrip(&requests[v][i]).expect("validation request");
            assert_eq!(reply.status, 200, "{} answered payload {i} with {}", VARIANTS[v], reply.status);
            bodies.push(conn.body(&reply).to_vec());
        }
        assert_eq!(bodies[0].len(), bodies[1].len(), "payload {i}: body lengths differ");
        let json: Vec<serde_json::Value> = bodies
            .iter()
            .map(|b| serde_json::from_slice(b).expect("response is JSON"))
            .collect();
        assert_eq!(json[0], json[1], "payload {i}: responses differ");
        assert_eq!(json[0]["email"], checkouts[i].email.as_str(), "payload {i}: email not echoed");
        assert_eq!(json[0]["ok"], true, "payload {i}: checkout not ok");
    }
    println!("Validated: both servers return 200 and equal JSON, echoing the email, for {n} payloads.\n");
}

// --- Measurement. ---

#[derive(Default)]
struct Samples {
    latencies_ns: Vec<u64>,
    wall_ns: u64,
    cpu_ns: u64,
    // Per round: (mean latency in µs, server CPU in µs per request).
    rounds: Vec<(f64, f64)>,
}

/// Send `count` requests starting at payload `start`, on a fresh connection,
/// recording latencies into `samples`.
fn round(server: &Server, requests: &[Vec<u8>], start: usize, count: usize, samples: &mut Samples) {
    let mut conn = Conn::open(port_of(server.variant));
    for i in 0..ROUND_WARMUP {
        black_box(conn.roundtrip(&requests[(start + i) % requests.len()]).expect("warmup request"));
    }
    let first = samples.latencies_ns.len();
    let cpu_before = server.cpu_ns();
    let round_start = Instant::now();
    for i in 0..count {
        let req = &requests[(start + i) % requests.len()];
        let t = Instant::now();
        let reply = conn.roundtrip(req).expect("request");
        let elapsed = t.elapsed().as_nanos() as u64;
        assert_eq!(reply.status, 200, "{} answered with {}", server.variant, reply.status);
        samples.latencies_ns.push(elapsed);
    }
    let wall = round_start.elapsed().as_nanos() as u64;
    let cpu = server.cpu_ns() - cpu_before;
    samples.wall_ns += wall;
    samples.cpu_ns += cpu;
    let mean_us = samples.latencies_ns[first..].iter().sum::<u64>() as f64 / count as f64 / 1e3;
    samples.rounds.push((mean_us, cpu as f64 / count as f64 / 1e3));
}

fn warmup(server: &Server, requests: &[Vec<u8>], count: usize) {
    let mut conn = Conn::open(port_of(server.variant));
    for i in 0..count {
        black_box(conn.roundtrip(&requests[i % requests.len()]).expect("warmup request"));
    }
}

// --- Reporting. ---

struct Summary {
    n: usize,
    mean: f64,
    p50: f64,
    p90: f64,
    p99: f64,
    p999: f64,
    max: f64,
    rps: f64,
    cpu: f64,
    round_mean_sd: f64,
    round_cpu_sd: f64,
}

fn summarize(s: &mut Samples) -> Summary {
    s.latencies_ns.sort_unstable();
    let n = s.latencies_ns.len();
    let us = |ns: u64| ns as f64 / 1e3;
    let pct = |p: f64| us(s.latencies_ns[((n as f64 * p) as usize).min(n - 1)]);
    let sd = |xs: Vec<f64>| {
        let m = xs.iter().sum::<f64>() / xs.len() as f64;
        (xs.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / xs.len() as f64).sqrt()
    };
    Summary {
        n,
        mean: us(s.latencies_ns.iter().sum::<u64>()) / n as f64,
        p50: pct(0.50),
        p90: pct(0.90),
        p99: pct(0.99),
        p999: pct(0.999),
        max: us(*s.latencies_ns.last().unwrap()),
        rps: n as f64 / (s.wall_ns as f64 / 1e9),
        cpu: s.cpu_ns as f64 / n as f64 / 1e3,
        round_mean_sd: sd(s.rounds.iter().map(|r| r.0).collect()),
        round_cpu_sd: sd(s.rounds.iter().map(|r| r.1).collect()),
    }
}

fn report(args: &Args, summaries: &[Summary; 2]) {
    println!(
        "{} rounds x {} requests per server, 1 connection, closed loop, {} Rocket worker(s){}.",
        args.rounds,
        args.requests,
        args.workers,
        match &args.server_cpus {
            Some(c) => format!(", servers pinned to CPUs {c}"),
            None => String::new(),
        }
    );
    println!("Latencies in µs; ± is the standard deviation of the per-round means.\n");
    println!(
        "| server | requests | mean | p50 | p90 | p99 | p99.9 | max | req/s | server CPU µs/req |"
    );
    println!("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|");
    for (v, s) in VARIANTS.iter().zip(summaries) {
        println!(
            "| {v} | {} | {:.1} ± {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.0} | {:.0} | {:.1} ± {:.1} |",
            s.n, s.mean, s.round_mean_sd, s.p50, s.p90, s.p99, s.p999, s.max, s.rps, s.cpu,
            s.round_cpu_sd
        );
    }
    let [p, s] = summaries;
    let pct = |a: f64, b: f64| (b - a) / a * 100.0;
    println!();
    println!("sesame - plain:");
    println!("  mean latency   {:+.1} µs ({:+.1}%)", s.mean - p.mean, pct(p.mean, s.mean));
    println!("  p50 latency    {:+.1} µs ({:+.1}%)", s.p50 - p.p50, pct(p.p50, s.p50));
    println!("  p99 latency    {:+.1} µs ({:+.1}%)", s.p99 - p.p99, pct(p.p99, s.p99));
    println!("  throughput     {:+.0} req/s ({:+.1}%)", s.rps - p.rps, pct(p.rps, s.rps));
    println!("  server CPU     {:+.1} µs/req ({:+.1}%)", s.cpu - p.cpu, pct(p.cpu, s.cpu));
}

fn main() {
    let args = Args::parse();

    let checkouts = payload::generate(args.payloads, args.seed);
    // Identical requests for both servers except for the Host header's port.
    let requests: [Vec<Vec<u8>>; 2] =
        VARIANTS.map(|v| checkouts.iter().map(|c| c.request_bytes(port_of(v))).collect());

    println!("Checkout endpoint: plain Rocket vs SesameRocket over HTTP");
    println!("=========================================================\n");
    let mean_body = checkouts.iter().map(|c| c.body.len()).sum::<usize>() / checkouts.len();
    let mean_req = requests[0].iter().map(|r| r.len()).sum::<usize>() / requests[0].len();
    println!(
        "{} distinct checkouts (seed {:#x}): form body ~{} bytes, request ~{} bytes.\n",
        checkouts.len(),
        args.seed,
        mean_body,
        mean_req
    );

    let servers = VARIANTS.map(|v| Server::spawn(v, &args));

    validate(&checkouts, &requests);

    for (v, server) in servers.iter().enumerate() {
        warmup(server, &requests[v], args.warmup);
    }

    let mut samples: [Samples; 2] = Default::default();
    for r in 0..args.rounds {
        // Alternate which server goes first.
        let order = if r % 2 == 0 { [0, 1] } else { [1, 0] };
        let start = r * args.requests;
        for v in order {
            round(&servers[v], &requests[v], start, args.requests, &mut samples[v]);
        }
        eprint!("\rround {}/{}", r + 1, args.rounds);
    }
    eprintln!("\n");

    let [mut p, mut s] = samples;
    report(&args, &[summarize(&mut p), summarize(&mut s)]);
}
