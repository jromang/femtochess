//! A legacy mDNS query gets unicast replies on an ephemeral port. This works even
//! when Windows' resolver and other desktop applications already own port 5353.

use std::collections::BTreeSet;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::time::{Duration, Instant};

use if_addrs::{IfAddr, Ifv4Addr};
use simple_dns::{
    CLASS, Name, Packet, PacketFlag, QCLASS, QTYPE, Question, RCODE, TYPE, rdata::RData,
};
use socket2::SockRef;

const MDNS: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(224, 0, 0, 251), 5353);
const MAX_DEVICES: usize = 8;
const MAX_REPLY: usize = 4096;
const RESPONSE_WINDOW: Duration = Duration::from_millis(650);

#[derive(Debug, thiserror::Error)]
pub(super) enum Error {
    #[error(transparent)]
    Network(#[from] io::Error),
    #[error(transparent)]
    Query(#[from] simple_dns::SimpleDnsError),
    #[error("no usable local network interface")]
    NoInterface,
}

fn query() -> Result<Vec<u8>, Error> {
    let mut packet = Packet::new_query(0);
    packet.questions.push(Question::new(
        Name::new(femtochess_web::LOCAL_NAME)?,
        QTYPE::TYPE(TYPE::A),
        QCLASS::CLASS(CLASS::IN),
        false,
    ));
    Ok(packet.build_bytes_vec()?)
}

fn local(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_link_local()
}

/// Never follow a record to an unrelated host. Each interface on the board
/// answers for itself. Its other address may be on standby.
fn candidate(bytes: &[u8], from: SocketAddr, networks: &[Ifv4Addr]) -> Option<Ipv4Addr> {
    let SocketAddr::V4(peer) = from else {
        return None;
    };
    let ip = *peer.ip();
    if bytes.len() > MAX_REPLY
        || peer.port() != MDNS.port()
        || !local(ip)
        || !networks.iter().any(|net| {
            net.ip != ip
                && net.broadcast != Some(ip)
                && !net.netmask.is_unspecified()
                && (net.ip & net.netmask) == (ip & net.netmask)
        })
    {
        return None;
    }
    let packet = match Packet::parse(bytes) {
        Ok(packet) => packet,
        Err(error) => {
            log::debug!("Ignoring malformed mDNS datagram: {error}");
            return None;
        }
    };
    (packet.has_flags(PacketFlag::RESPONSE)
        && !packet.has_flags(PacketFlag::TRUNCATION)
        && packet.id() == 0
        && packet.rcode() == RCODE::NoError
        && packet.answers.iter().any(|answer| {
            answer.ttl > 0
                && answer.class == CLASS::IN
                && matches!(&answer.rdata, RData::A(a) if a.address == u32::from(ip))
                && answer
                    .name
                    .to_string()
                    .eq_ignore_ascii_case(femtochess_web::LOCAL_NAME)
        }))
    .then_some(ip)
}

fn collect(
    socket: &UdpSocket,
    networks: &[Ifv4Addr],
    found: &mut BTreeSet<Ipv4Addr>,
) -> io::Result<()> {
    let deadline = Instant::now() + RESPONSE_WINDOW;
    let mut bytes = [0; MAX_REPLY + 1];
    while found.len() < MAX_DEVICES {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        socket.set_read_timeout(Some(left))?;
        match socket.recv_from(&mut bytes) {
            Ok((size, from)) => {
                if let Some(ip) = candidate(&bytes[..size], from, networks) {
                    found.insert(ip);
                }
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                break;
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

pub(super) fn find() -> Result<BTreeSet<Ipv4Addr>, Error> {
    let networks: Vec<_> = if_addrs::get_if_addrs()?
        .into_iter()
        .filter(|nic| nic.is_oper_up() && !nic.is_p2p())
        .filter_map(|nic| match nic.addr {
            IfAddr::V4(net) if local(net.ip) => Some(net),
            _ => None,
        })
        .collect();
    let bytes = query()?;
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.set_multicast_ttl_v4(255)?;
    let mut found = BTreeSet::new();
    for _ in 0..2 {
        let mut sent = false;
        for net in &networks {
            let result = SockRef::from(&socket)
                .set_multicast_if_v4(&net.ip)
                .and_then(|()| socket.send_to(&bytes, MDNS));
            match result {
                Ok(_) => sent = true,
                Err(error) => log::debug!("Skipping unavailable mDNS interface: {error}"),
            }
        }
        if !sent {
            return Err(Error::NoInterface);
        }
        collect(&socket, &networks, &mut found)?;
        if found.len() == MAX_DEVICES {
            break;
        }
    }
    Ok(found)
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Devices {
    Missing,
    Unreachable,
    One(Ipv4Addr),
    Several(Vec<Ipv4Addr>),
}

pub(super) fn url(ip: Ipv4Addr) -> String {
    format!("http://{ip}:{}/", femtochess_web::PORT)
}

fn serves_web(agent: &ureq::Agent, address: &str) -> Result<bool, ureq::Error> {
    let mut response = agent.get(address).call()?;
    if response.status() != 200 || response.body().mime_type() != Some("text/html") {
        return Ok(false);
    }
    let body = response
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_string()?;
    Ok(body.contains("<title>FemtoChess</title>") && body.contains("\"/api.js\""))
}

fn select(found: BTreeSet<Ipv4Addr>, active: impl Fn(&Ipv4Addr) -> bool) -> Devices {
    if found.is_empty() {
        return Devices::Missing;
    }
    let devices: Vec<_> = found.into_iter().filter(active).collect();
    match devices.as_slice() {
        [] => Devices::Unreachable,
        [ip] => Devices::One(*ip),
        _ => Devices::Several(devices),
    }
}

fn client() -> ureq::Agent {
    ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_millis(1800)))
            .build(),
    )
}

pub(super) fn verify(found: BTreeSet<Ipv4Addr>) -> Devices {
    let agent = client();
    select(found, |&ip| match serves_web(&agent, &url(ip)) {
        Ok(serves) => serves,
        Err(error) => {
            log::debug!("Skipping unresponsive Web endpoint: {error}");
            false
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::threads::StdThreads;
    use simple_dns::ResourceRecord;

    const LAN: Ifv4Addr = Ifv4Addr {
        ip: Ipv4Addr::new(192, 168, 1, 2),
        netmask: Ipv4Addr::new(255, 255, 255, 0),
        prefixlen: 24,
        broadcast: Some(Ipv4Addr::new(192, 168, 1, 255)),
    };
    const CABLE: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 3);
    const RADIO: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 4);

    fn answer(name: &str, ip: Ipv4Addr, ttl: u32) -> Vec<u8> {
        let query = query().expect("the board's name should be a valid DNS name");
        let mut reply = Packet::parse(&query)
            .expect("a serialised question should parse")
            .into_reply();
        reply.answers.push(ResourceRecord::new(
            Name::new(name).expect("the test name should be valid"),
            CLASS::IN,
            ttl,
            RData::A(ip.into()),
        ));
        reply
            .build_bytes_vec_compressed()
            .expect("the answer should fit a datagram")
    }

    #[test]
    fn only_a_current_local_answer_for_the_sender_is_a_candidate() {
        let source = SocketAddr::from((CABLE, MDNS.port()));
        let candidate_from = |bytes: &[u8]| candidate(bytes, source, &[LAN]);
        let valid = answer(femtochess_web::LOCAL_NAME, CABLE, 10);
        assert_eq!(candidate_from(&valid), Some(CABLE));
        for size in 0..valid.len() {
            assert_eq!(candidate_from(&valid[..size]), None);
        }
        assert_eq!(candidate_from(&answer("other.local", CABLE, 10)), None);
        assert_eq!(
            candidate_from(&answer(femtochess_web::LOCAL_NAME, RADIO, 10)),
            None
        );
        assert_eq!(
            candidate_from(&answer(femtochess_web::LOCAL_NAME, CABLE, 0)),
            None
        );
        assert_eq!(candidate(&valid, (CABLE, 1234).into(), &[LAN]), None);
        for ip in [
            Ipv4Addr::LOCALHOST,
            Ipv4Addr::new(10, 0, 0, 2),
            LAN.ip,
            Ipv4Addr::new(192, 168, 1, 255),
        ] {
            let bytes = answer(femtochess_web::LOCAL_NAME, ip, 10);
            assert_eq!(candidate(&bytes, (ip, MDNS.port()).into(), &[LAN]), None);
        }
    }

    #[test]
    fn open_only_a_single_live_board_and_offer_a_choice_for_several() {
        let both = || [RADIO, CABLE, RADIO].into();
        assert_eq!(select(BTreeSet::new(), |_| true), Devices::Missing);
        assert_eq!(select(both(), |_| false), Devices::Unreachable);
        for active in [CABLE, RADIO] {
            assert_eq!(select(both(), |ip| *ip == active), Devices::One(active));
        }
        assert_eq!(
            select(both(), |_| true),
            Devices::Several(vec![CABLE, RADIO])
        );
    }

    #[test]
    fn the_real_compressed_page_is_recognised_without_consuming_the_pin() {
        let server =
            femtochess_web::Server::start(&StdThreads, Ipv4Addr::LOCALHOST.into(), 0, None)
                .expect("the loopback server should start on an ephemeral port");
        let pin = server
            .pairing_code()
            .expect("the fresh server should have a PIN")
            .to_owned();
        let agent = client();
        assert!(serves_web(&agent, &server.address).expect("loopback should serve the Web page"));
        assert!(
            !serves_web(&agent, &format!("{}api.js", server.address))
                .expect("the script should load")
        );
        assert_eq!(server.pairing_code(), Some(pin.as_str()));
        assert!(!server.paired());
    }
}
