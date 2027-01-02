//! Tiny helper demo for `RetryBackoff`.
//!
//! Run `cargo run --example retry -- --help` for usage.

use std::env;
use std::process::ExitCode;

use ai_wire::RetryBackoff;

fn usage() {
    println!("usage: cargo run --example retry -- [--help] [ATTEMPTS BASE_MS CAP_MS]");
    println!();
    println!("Prints the equal-jitter delay range for each retry of a");
    println!("RetryBackoff. Retries happen only for HTTP 429 and 5xx.");
    println!("Defaults: ATTEMPTS=4 BASE_MS=100 CAP_MS=1000.");
}

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let mut nums = Vec::new();
    for arg in args.by_ref() {
        if arg == "--help" || arg == "-h" {
            usage();
            return ExitCode::SUCCESS;
        }
        match arg.parse::<u64>() {
            Ok(n) => nums.push(n),
            Err(_) => {
                eprintln!("error: bad number: {arg}");
                usage();
                return ExitCode::from(2);
            }
        }
    }
    if !nums.is_empty() && nums.len() != 3 {
        eprintln!("error: give all three of ATTEMPTS BASE_MS CAP_MS");
        usage();
        return ExitCode::from(2);
    }
    let attempts = nums.first().copied().unwrap_or(4) as u32;
    let base = nums.get(1).copied().unwrap_or(100);
    let cap = nums.get(2).copied().unwrap_or(1000);
    let policy = RetryBackoff::new(attempts, base, cap);
    println!(
        "attempts={} base_ms={} cap_ms={}",
        policy.max_attempts, policy.base_delay_ms, policy.max_delay_ms
    );
    for retry in 0..policy.max_attempts.saturating_sub(1) {
        let low = policy.delay_ms(retry, 0);
        let high = policy.delay_ms(retry, 1000);
        println!("retry {retry}: delay {low}..={high} ms");
    }
    ExitCode::SUCCESS
}
