use ts_bench::{BENCHES, run_named};

fn peak_rss_kb() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let kb = rest.split_whitespace().next().unwrap_or("0");
            return kb.parse().unwrap_or(0);
        }
    }
    0
}

fn main() {
    let mut args = std::env::args().skip(1);
    let cmd = args.next().unwrap_or_else(|| "list".to_string());
    match cmd.as_str() {
        "list" => {
            for name in BENCHES {
                println!("{name}");
            }
        }
        "measure" => {
            let name = args.next().expect("bench name");
            let _ = run_named(&name);
            let ns = run_named(&name);
            let rss = peak_rss_kb();
            println!("bench={name} ns={ns} rss_kb={rss}");
        }
        other => {
            eprintln!("usage: ts-bench list | measure <bench>");
            eprintln!("unknown command {other}");
            std::process::exit(2);
        }
    }
}
