//! A paired browser may only download the selected voice and complete, verified sets.
use super::{
    code, http,
    invitation::{body, serve},
};
use crate::{Job, api::Reply, library, personal};
use femtochess_storage::{FolderFiles, Storage as _};
use serde_json::json;

fn downloads(address: &str, owner: &str) {
    let get = |path: &str| {
        http(
            address,
            &format!("GET /api/v1/{path} HTTP/1.1\r\nAuthorization: Bearer {owner}"),
            "",
        )
    };
    let mut names: Vec<String> =
        serde_json::from_value(body(&get("personal?kind=roms"))).expect("a list of ROM names");
    names.sort();
    assert_eq!(names, ["mm4.rom", "rebel5.rom"]);
    assert_eq!(code(&get("rom?set=rebel5")), "invalidRom");
    assert_eq!(code(&get("rom?set=mm4")), "fileTooLarge");
    assert_eq!(code(&get("rom?set=unknown")), "fileNotFound");
    assert_eq!(code(&get("voice?pack=old&part=index")), "notOffered");
    assert_eq!(body(&get("voice?pack=selected&part=index")), json!([1, 2]));
    assert_eq!(code(&get("voice?pack=selected&part=sound")), "fileTooLarge");
}

#[test]
fn the_download_endpoints_check_size_and_selection_again_on_each_read() {
    let temp = tempfile::tempdir().expect("a temporary card");
    let mut card = FolderFiles::new(temp.path().into());
    for name in ["rebel5", "unknown"] {
        card.write_atomic(&format!("{}/{name}.zip", library::ROMS), b"bad")
            .expect("damaged archive");
    }
    card.write_atomic(
        &format!("{}/mm4.zip", library::ROMS),
        &vec![0; personal::MAX_ROM + 1],
    )
    .expect("oversized archive");
    card.write_atomic("voices/selected.json", b"[1,2]")
        .expect("a voice index");
    card.write_atomic("voices/selected.ogg", &vec![0; 2 * 1024 * 1024 + 1])
        .expect("oversized sound file");
    serve(Some(card), downloads, |job| match job {
        Job::Voice => Ok(Reply::Voice {
            pack: "selected".into(),
            sound: "voices/selected.ogg".into(),
            index: "voices/selected.json".into(),
        }),
        Job::MayMoveRoms => Ok(Reply::Done),
        _ => panic!("only voice selection and ROM access should reach the device"),
    });
}
