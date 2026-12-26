//! Who is connected: a bound on the connections, all together, of one address before it has said
//! which board it is, and of one board.

use std::collections::BTreeSet;
use std::io;
use std::net::{IpAddr, Shutdown, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The connections at once.
const AT_MOST: usize = 16;
/// Those of one address that have not proved to be a paired board: strangers cannot take every
/// place.
const STRANGERS: usize = 4;
/// Those of one board: its opponent's engine, and its analysis's.
const OF_ONE_BOARD: usize = 2;

#[derive(Debug)]
struct Visitor {
    id: u64,
    address: IpAddr,
    /// The board, once admitted.
    board: Option<String>,
    stream: TcpStream,
}

impl Visitor {
    fn close(&self) {
        // One that fails is closed already.
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

#[derive(Debug, Default)]
struct Inside {
    /// The oldest first.
    visitors: Vec<Visitor>,
    next: u64,
}

#[derive(Debug, Default)]
pub(crate) struct Visitors(Mutex<Inside>);

/// A place taken by a connection, free again once dropped.
#[derive(Debug)]
pub(crate) struct Place {
    visitors: Arc<Visitors>,
    id: u64,
}

impl Visitors {
    fn inside(&self) -> MutexGuard<'_, Inside> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes a place for `stream`; `None` if there is none left for it.
    pub(crate) fn enter(self: &Arc<Self>, stream: &TcpStream) -> io::Result<Option<Place>> {
        let address = stream.peer_addr()?.ip();
        #[expect(clippy::disallowed_methods, reason = "runs on a computer only")]
        let stream = stream.try_clone()?;
        let mut inside = self.inside();
        let strangers = inside
            .visitors
            .iter()
            .filter(|v| v.address == address && v.board.is_none())
            .count();
        if inside.visitors.len() >= AT_MOST || strangers >= STRANGERS {
            return Ok(None);
        }
        let id = inside.next;
        inside.next += 1;
        inside.visitors.push(Visitor {
            id,
            address,
            board: None,
            stream,
        });
        drop(inside);
        Ok(Some(Place {
            visitors: self.clone(),
            id,
        }))
    }

    /// The boards connected now.
    pub(crate) fn boards(&self) -> BTreeSet<String> {
        let inside = self.inside();
        inside
            .visitors
            .iter()
            .filter_map(|v| v.board.clone())
            .collect()
    }

    /// Ends the connections of `board`.
    pub(crate) fn dismiss(&self, board: &str) {
        for visitor in &self.inside().visitors {
            if visitor.board.as_deref() == Some(board) {
                visitor.close();
            }
        }
    }
}

impl Place {
    /// The connection is `board`'s. Beyond its share its oldest one is closed: a board switched
    /// off leaves connections that nothing ends, and must be able to come back.
    pub(crate) fn admitted(&self, board: &str) {
        let mut inside = self.visitors.inside();
        if let Some(visitor) = inside.visitors.iter_mut().find(|v| v.id == self.id) {
            visitor.board = Some(board.to_string());
        }
        let own: Vec<&Visitor> = inside
            .visitors
            .iter()
            .filter(|v| v.board.as_deref() == Some(board))
            .collect();
        let extra = own.len().saturating_sub(OF_ONE_BOARD);
        for visitor in &own[..extra] {
            visitor.close();
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.visitors.inside().visitors.retain(|v| v.id != self.id);
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::net::TcpListener;

    use super::*;

    struct Door {
        listener: TcpListener,
        visitors: Arc<Visitors>,
    }

    impl Door {
        fn new() -> Door {
            Door {
                listener: TcpListener::bind("127.0.0.1:0").expect("a port"),
                visitors: Arc::default(),
            }
        }

        /// A connection's two ends, and its place.
        fn knock(&self) -> (TcpStream, TcpStream, Option<Place>) {
            let address = self.listener.local_addr().expect("an address");
            let theirs = TcpStream::connect(address).expect("connected");
            let (ours, _) = self.listener.accept().expect("accepted");
            let place = self.visitors.enter(&ours).expect("an address");
            (theirs, ours, place)
        }
    }

    #[test]
    fn an_address_has_few_places_until_it_proves_a_board() {
        let door = Door::new();
        let mut inside: Vec<_> = (0..STRANGERS).map(|_| door.knock()).collect();
        assert!(inside.iter().all(|(_, _, place)| place.is_some()));
        assert!(door.knock().2.is_none(), "one stranger too many");
        // One of them is a paired board: a place for another stranger.
        inside[0].2.as_ref().expect("a place").admitted("a1");
        assert!(door.knock().2.is_some());
        inside.pop();
        assert!(door.knock().2.is_some(), "a place left is free again");
    }

    #[test]
    fn the_connections_are_bounded() {
        let door = Door::new();
        let inside: Vec<_> = (0..AT_MOST)
            .map(|n| {
                let knock = door.knock();
                knock
                    .2
                    .as_ref()
                    .expect("a place")
                    .admitted(&format!("board{n}"));
                knock
            })
            .collect();
        assert!(door.knock().2.is_none());
        assert_eq!(door.visitors.boards().len(), AT_MOST);
        drop(inside);
        assert!(door.visitors.boards().is_empty());
        assert!(door.knock().2.is_some());
    }

    /// A board that comes back after a cut finds its place: its oldest connection ends.
    #[test]
    fn a_boards_oldest_connection_gives_way() {
        let door = Door::new();
        let mut own: Vec<_> = (0..=OF_ONE_BOARD)
            .map(|_| {
                let knock = door.knock();
                knock.2.as_ref().expect("a place").admitted("a1");
                knock
            })
            .collect();
        assert_eq!(own[0].0.read(&mut [0]).expect("closed"), 0);
        own[1].0.set_nonblocking(true).expect("set");
        assert!(own[1].0.read(&mut [0]).is_err(), "still open");
    }
}
