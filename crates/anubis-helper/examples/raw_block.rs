//! Raw access through the helper, with the system prompt.
//!
//! ```text
//! cargo run -p anubis-helper --example raw_block -- probe <disk>
//! cargo run -p anubis-helper --example raw_block -- read <disk> [offset]
//! cargo run -p anubis-helper --example raw_block -- rewrite <disk> [offset]
//! ```
//!
//! `<disk>` is a path from `cargo run -p anubis-disk --example list_disks`.
//! `rewrite` reads a 4 KiB block and writes the same bytes back: it proves
//! write access without changing the disk. The disk's volumes are unmounted
//! for the write and mounted back at the end.
use anubis_helper::protocol::{BLOCK, Request, Response};
use anubis_helper::{Helper, LaunchError};

fn main() {
    // Helper mode first: the example starts itself again with administrator rights.
    if let Some(code) = anubis_helper::serve_from_args() {
        std::process::exit(code);
    }

    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(op), Some(path)) = (args.first(), args.get(1)) else {
        eprintln!("usage: raw_block probe|read|rewrite <disk> [offset]");
        std::process::exit(2);
    };
    let offset: u64 = args.get(2).and_then(|o| o.parse().ok()).unwrap_or(0);

    let mut helper =
        match Helper::start("raw_block needs administrator rights to test raw disk access.") {
            Ok(h) => h,
            Err(LaunchError::Denied) => {
                eprintln!("administrator rights refused");
                std::process::exit(1);
            }
            Err(LaunchError::Failed(e)) => {
                eprintln!("helper failed to start: {e}");
                std::process::exit(1);
            }
        };
    println!("helper connected");

    let mut ask = |request: Request| {
        let response = helper.request(&request).expect("helper gone");
        println!("{request:?}\n  -> {}", summary(&response));
        response
    };

    let read = || Request::Read {
        path: path.clone(),
        offset,
        len: BLOCK,
    };
    match op.as_str() {
        "probe" => {
            ask(Request::Probe { path: path.clone() });
        }
        "read" => {
            ask(read());
        }
        "rewrite" => {
            if let Response::Data { data } = ask(read()) {
                let written = ask(Request::Write {
                    path: path.clone(),
                    offset,
                    data: data.clone(),
                });
                if written != Response::Written {
                    println!("write refused: nothing was written");
                    return;
                }
                if let Response::Data { data: again } = ask(read()) {
                    println!("unchanged after rewrite: {}", again == data);
                }
                // Closes the disk and mounts its volumes back.
                ask(Request::Release { path: path.clone() });
            }
        }
        other => eprintln!("unknown operation {other}"),
    }
}

fn summary(response: &Response) -> String {
    match response {
        Response::Data { data } => format!(
            "{} bytes, starting {}",
            data.len() / 2,
            &data[..data.len().min(64)]
        ),
        other => format!("{other:?}"),
    }
}
