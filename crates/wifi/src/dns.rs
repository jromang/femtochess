//! The captive DNS: on the board's own network, every name is the board. A phone that joins it
//! checks for the Internet (`connectivitycheck.gstatic.com`, `captive.apple.com`…), reaches the
//! board instead, and opens the board's page by itself.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};

/// How long phones keep the answer, in seconds: short, since the board's network lasts minutes.
const TTL: u32 = 60;
const TYPE_A: u16 = 1;
const CLASS_IN: u16 = 1;

/// The answer to a DNS query: the board's address `ip` for an address (A) question, no answer
/// for other questions (IPv6, mail…). `None` for what is not a standard query.
pub fn answer(query: &[u8], ip: Ipv4Addr) -> Option<Vec<u8>> {
    let header = query.get(..12)?;
    let is_response = header[2] & 0x80 != 0;
    let opcode = (header[2] >> 3) & 0x0f;
    let questions = u16::from_be_bytes([header[4], header[5]]);
    if is_response || opcode != 0 || questions == 0 {
        return None;
    }
    // The first question: its name's labels (no compression in a query), type and class.
    let mut at = 12;
    loop {
        let len = *query.get(at)? as usize;
        if len == 0 {
            at += 1;
            break;
        }
        if len & 0xc0 != 0 {
            return None;
        }
        at += 1 + len;
    }
    let question = query.get(12..at + 4)?;
    let kind = u16::from_be_bytes([query[at], query[at + 1]]);
    let class = u16::from_be_bytes([query[at + 2], query[at + 3]]) & 0x7fff;
    let address = kind == TYPE_A && class == CLASS_IN;

    let mut out = Vec::with_capacity(question.len() + 28);
    out.extend_from_slice(&header[..2]); // the query's id
    out.push(0x84 | (header[2] & 0x01)); // a response, authoritative, recursion as asked
    out.push(0x80); // recursion available, no error
    out.extend_from_slice(&[0, 1, 0, u8::from(address), 0, 0, 0, 0]);
    out.extend_from_slice(question);
    if address {
        out.extend_from_slice(&[0xc0, 12]); // the question's name
        out.extend_from_slice(&TYPE_A.to_be_bytes());
        out.extend_from_slice(&CLASS_IN.to_be_bytes());
        out.extend_from_slice(&TTL.to_be_bytes());
        out.extend_from_slice(&4u16.to_be_bytes());
        out.extend_from_slice(&ip.octets());
    }
    Some(out)
}

/// The DNS server of the board's network.
#[derive(Debug)]
pub struct Dns {
    socket: UdpSocket,
    ip: Ipv4Addr,
}

impl Dns {
    /// Listens on port 53 of every interface; the board is `ip`.
    pub fn start(ip: Ipv4Addr) -> io::Result<Dns> {
        let socket = UdpSocket::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, 53)))?;
        socket.set_nonblocking(true)?;
        Ok(Dns { socket, ip })
    }

    /// Answers the queries waiting; never blocks.
    pub fn serve(&self) {
        let mut buf = [0u8; 512];
        while let Ok((len, from)) = self.socket.recv_from(&mut buf) {
            if let Some(reply) = answer(&buf[..len], self.ip) {
                // A phone that has no answer asks again.
                let _ = self.socket.send_to(&reply, from);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A query for `name`, of type `kind`, with recursion desired.
    fn query(name: &str, kind: u16) -> Vec<u8> {
        let mut q = vec![0xab, 0xcd, 0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0];
        for label in name.split('.') {
            q.push(label.len() as u8);
            q.extend_from_slice(label.as_bytes());
        }
        q.push(0);
        q.extend_from_slice(&kind.to_be_bytes());
        q.extend_from_slice(&CLASS_IN.to_be_bytes());
        q
    }

    #[test]
    fn every_name_is_the_board() {
        let ip = Ipv4Addr::new(192, 168, 4, 1);
        let q = query("connectivitycheck.gstatic.com", TYPE_A);
        let a = answer(&q, ip).expect("an answer");
        assert_eq!(&a[..2], &[0xab, 0xcd], "same id");
        assert_eq!(a[2] & 0x80, 0x80, "a response");
        assert_eq!(a[2] & 0x01, 0x01, "recursion desired, copied");
        assert_eq!(&a[4..8], &[0, 1, 0, 1], "one question, one answer");
        assert_eq!(&a[12..q.len()], &q[12..], "the question, repeated");
        let record = &a[q.len()..];
        assert_eq!(&record[..2], &[0xc0, 12]);
        assert_eq!(&record[record.len() - 4..], &[192, 168, 4, 1]);
        assert_eq!(a.len(), q.len() + 16);
    }

    #[test]
    fn other_questions_get_no_address_and_responses_no_answer() {
        let ip = Ipv4Addr::new(192, 168, 4, 1);
        let aaaa = answer(&query("captive.apple.com", 28), ip).expect("an answer");
        assert_eq!(&aaaa[6..8], &[0, 0], "no IPv6 address");
        let mut response = query("example.com", TYPE_A);
        response[2] |= 0x80;
        assert_eq!(answer(&response, ip), None);
        assert_eq!(answer(&[0; 5], ip), None);
        let mut truncated = query("example.com", TYPE_A);
        truncated.truncate(20);
        assert_eq!(answer(&truncated, ip), None);
    }
}
