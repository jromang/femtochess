//! The connections of a server that one thread runs, between other things.

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

/// How long a browser may keep the server waiting, each time it reads or writes.
const PATIENCE: Duration = Duration::from_secs(2);
/// Between two looks for a connection.
const PAUSE: Duration = Duration::from_millis(20);

/// Listens at `port` (0: any free port) of every interface, for browsers that reach the device at
/// `ip`.
pub fn listen(ip: IpAddr, port: u16) -> io::Result<TcpListener> {
    let any: IpAddr = match ip {
        IpAddr::V4(_) => Ipv4Addr::UNSPECIFIED.into(),
        IpAddr::V6(_) => Ipv6Addr::UNSPECIFIED.into(),
    };
    let listener = TcpListener::bind((any, port))?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

/// The next browser that comes before `deadline`: its reads and writes block, but not for long.
pub fn accept(listener: &TcpListener, deadline: Instant) -> Option<TcpStream> {
    loop {
        match listener.accept() {
            // A connection that is lost already concerns its browser alone.
            Ok((stream, _)) => {
                if patient(&stream).is_ok() {
                    return Some(stream);
                }
            }
            // Nobody, or a connection that failed before it was accepted.
            Err(_) if Instant::now() >= deadline => return None,
            Err(_) => std::thread::sleep(PAUSE),
        }
    }
}

fn patient(stream: &TcpStream) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))
}
