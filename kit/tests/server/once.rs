//! A server that answers a single time, whatever is asked.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::thread;

/// Gives this answer once.
pub fn give(answer: Vec<u8>) -> std::io::Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}", listener.local_addr()?);
    thread::spawn(move || -> std::io::Result<()> {
        let (mut stream, _) = listener.accept()?;
        BufReader::new(&stream).read_line(&mut String::new())?;
        stream.write_all(&answer)
    });
    Ok(address)
}
