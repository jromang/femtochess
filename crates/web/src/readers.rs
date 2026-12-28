//! Delegations expire with the server. They never inherit a browser route by default.

use std::{io, net::TcpStream};
use tungstenite::WebSocket;

use crate::{
    Job, Worker,
    api::{self, Access, Folder, Key, Page, Permission, ReaderChange, WebError},
    connection::Sending,
    http::{self, Content},
    key, library, routes, same,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Audience {
    Owner,
    Guest,
    Reader,
}

impl Audience {
    pub(super) fn snapshot(self) -> Job {
        match self {
            Self::Owner => Job::State { spectator: false },
            Self::Guest => Job::State { spectator: true },
            Self::Reader => Job::LocalState,
        }
    }
}

pub(super) struct Client {
    pub audience: Audience,
    pub socket: WebSocket<TcpStream>,
}

/// Personal grants retain the exact player revision that authorised the read.
enum Grant {
    Live,
    Library(String),
    Progress(String),
    Catalogue,
}

impl Grant {
    fn permission(&self) -> Permission {
        match self {
            Self::Live => Permission::Live,
            Self::Library(_) => Permission::Library,
            Self::Progress(_) => Permission::Progress,
            Self::Catalogue => Permission::Catalogue,
        }
    }

    fn access(&self) -> Access {
        Access {
            version: 1,
            permission: self.permission(),
            page_size: match self {
                Self::Library(_) => Some(library::PAGE),
                Self::Catalogue => Some(api::Answer::PROGRAMS),
                _ => None,
            },
        }
    }
}

struct Reader {
    token: String,
    grant: Grant,
}

#[derive(Default)]
pub(super) struct Readers {
    keys: Vec<Reader>,
    download: Option<Sending>,
}

type Response = Result<Content, WebError>;

impl Readers {
    pub(super) fn active(&self) -> Response {
        Content::json(
            &self
                .keys
                .iter()
                .map(|r| r.grant.permission())
                .collect::<Vec<_>>(),
        )
    }

    pub(super) fn permission(&self, token: &str) -> Option<Permission> {
        self.keys
            .iter()
            .find(|r| same(&r.token, token))
            .map(|r| r.grant.permission())
    }

    pub(super) fn sending(&self) -> bool {
        self.download.is_some()
    }

    pub(super) fn advance(&mut self) {
        if let Some(file) = &mut self.download
            && !file.pending()
        {
            self.download = None;
        }
    }
}

impl Worker {
    fn revoke(&mut self, permission: Permission) {
        self.readers
            .keys
            .retain(|r| r.grant.permission() != permission);
        match permission {
            Permission::Live => self.clients.retain(|c| c.audience != Audience::Reader),
            Permission::Library => self.readers.download = None,
            _ => {}
        }
    }

    pub(super) fn change_reader(
        &mut self,
        change: ReaderChange,
        current: Option<String>,
    ) -> Response {
        let permission = match change {
            ReaderChange::Grant(permission) => permission,
            ReaderChange::Revoke(permission) => {
                self.revoke(permission);
                return Content::json(&());
            }
        };
        let grant = match permission {
            Permission::Live => Grant::Live,
            Permission::Catalogue => Grant::Catalogue,
            Permission::Library | Permission::Progress => {
                let player = current.ok_or(WebError::StalePlayer)?;
                self.ask(Job::LocalFiles {
                    player: player.clone(),
                })?;
                if permission == Permission::Library {
                    Grant::Library(player)
                } else {
                    Grant::Progress(player)
                }
            }
        };
        let token = key().map_err(|error| {
            log::error!("web: reader key unavailable: {error}");
            WebError::NoAnswer
        })?;
        let answer = Content::json(&Key {
            token: token.clone(),
        })?;
        self.revoke(permission);
        self.readers.keys.push(Reader { token, grant });
        Ok(answer)
    }

    pub(super) fn read_only(
        &mut self,
        stream: TcpStream,
        permission: Permission,
        path: &str,
        query: &str,
    ) -> io::Result<()> {
        match self.read_for(permission, path, query) {
            Ok(Content::File(file, mime)) => {
                self.readers.download = Some(Sending::file(stream, file, mime)?);
                Ok(())
            }
            outcome => http::answer(&stream, outcome),
        }
    }

    fn read_for(&self, permission: Permission, path: &str, query: &str) -> Response {
        let reader = self
            .readers
            .keys
            .iter()
            .find(|r| r.grant.permission() == permission)
            .ok_or(WebError::AccessEnded)?;
        let name = path.strip_prefix("/api/v1/").ok_or(WebError::AccessEnded)?;
        match (&reader.grant, name) {
            (grant, "access") => Content::json(&grant.access()),
            (Grant::Live, "state") => self.tell(Job::LocalState),
            (Grant::Progress(player), "progress") => self.tell(Job::LocalProgress {
                player: player.clone(),
            }),
            (Grant::Catalogue, "programs") => {
                let Page { offset } = api::read_query(query)?;
                self.tell(Job::Ask(api::Question::Programs { offset }))
            }
            (Grant::Library(player), "games" | "file") => {
                let files = routes::directory(
                    self,
                    Job::LocalFiles {
                        player: player.clone(),
                    },
                )?;
                if name == "games" {
                    let Page { offset } = api::read_query(query)?;
                    return Content::json(&library::list(Some(&files), Folder::Games, offset)?);
                }
                let api::Read { folder, name } = api::read_query(query)?;
                if folder != Folder::Games {
                    return Err(WebError::AccessEnded);
                }
                if self.readers.sending() {
                    return Err(WebError::BoardBusy);
                }
                let file = library::open(Some(&files), folder, &name)?;
                if file.length() > library::MAX_FILE as u64 {
                    return Err(WebError::FileTooLarge);
                }
                Ok(Content::games(file))
            }
            _ => Err(WebError::AccessEnded),
        }
    }
}
