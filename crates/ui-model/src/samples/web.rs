use super::{Command, HostEvent, Language, Table, at};
use crate::{WebAccess, WebNews};

fn opened(language: Language, access: WebAccess) -> Table {
    let mut table = at(language, [Command::OpenSettings, Command::OpenWeb]);
    table.tell(HostEvent::Web(WebNews::Access(access)));
    table.tell(HostEvent::Web(WebNews::Open {
        url: "http://192.168.1.20:8647/".into(),
        code: (access == WebAccess::Pin).then(|| "4f1c22ab90".into()),
    }));
    table
}

pub(super) fn protected(language: Language) -> Table {
    opened(language, WebAccess::Pin)
}

pub(super) fn warning(language: Language) -> Table {
    let mut table = protected(language);
    table.run(Command::AskDirectAccess);
    table
}

pub(super) fn direct(language: Language) -> Table {
    opened(language, WebAccess::Direct)
}
