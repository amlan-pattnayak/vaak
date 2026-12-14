use std::io::{self, BufRead, Write};

use anyhow::Result;
use vaak_bridge::handle_request;
use vaak_bridge_proto::{BridgeRequest, BridgeResponse};

fn main() -> Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());

    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let resp = match serde_json::from_str::<BridgeRequest>(trimmed) {
            Ok(req) => handle_request(req),
            Err(e) => BridgeResponse {
                id: 0,
                result: None,
                error: Some(format!("invalid request JSON: {e}")),
            },
        };

        serde_json::to_writer(&mut out, &resp)?;
        out.write_all(b"\n")?;
        out.flush()?;
    }

    Ok(())
}
