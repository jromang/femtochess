//! One process per initialisation, as at boot.
use femtochess_i18n::{Arg, Language, install_sources};
use std::sync::Barrier;

#[test]
fn the_screen_and_browser_share_the_first_parse_and_english_fallback() {
    let files = Language::ALL.map(|language| {
        if language == Language::Fr {
            // Omit a message to exercise the English fallback even with complete translations.
            "games = { $count }".to_owned()
        } else {
            language.source().to_owned()
        }
    });
    let pointers = files.each_ref().map(|file| file.as_ptr());
    install_sources(files);
    assert!(Language::ALL.into_iter().all(|l| !l.parsed()));
    let start = Barrier::new(2);
    let first = |language: Language| {
        start.wait();
        language.format("games", &[("count", Arg::Count(2))])
    };
    std::thread::scope(|scope| {
        let browser =
            scope.spawn(|| first(Language::from_accept_language("fr-FR").expect("French")));
        let screen = first(Language::Fr);
        assert_eq!(screen, "2");
        assert_eq!(screen, browser.join().expect("the browser should finish"));
    });
    assert!(Language::Fr.parsed());
    assert!(!Language::En.parsed());
    let fallback = Language::Fr.text("new-game");
    assert!(Language::En.parsed());
    assert_eq!(fallback, Language::En.text("new-game"));
    for (language, pointer) in Language::ALL.into_iter().zip(pointers) {
        assert_eq!(language.source().as_ptr(), pointer);
    }
}
