//! The page's own files, compressed when the crate is built. `build.rs` writes the table.

/// A file of the page.
#[derive(Debug)]
pub(crate) struct Asset {
    path: &'static str,
    mime: &'static str,
    /// Changes with the content. Quoted, as the header has it.
    etag: &'static str,
    /// Compressed with gzip.
    body: &'static [u8],
}

/// In the order of their paths.
static ASSETS: &[Asset] = &include!(concat!(env!("OUT_DIR"), "/assets.rs"));

pub(crate) fn find(path: &str) -> Option<&'static Asset> {
    ASSETS
        .binary_search_by_key(&path, |asset| asset.path)
        .ok()
        .and_then(|at| ASSETS.get(at))
}

impl Asset {
    /// The answer to a browser that already has the versions named by `If-None-Match`. It keeps
    /// the files, but asks each time whether they changed: an update of the firmware shows at once.
    pub(crate) fn answer(&self, known: &str) -> (Vec<u8>, &'static [u8]) {
        let unchanged = known
            .split(',')
            .any(|tag| tag.trim().trim_start_matches("W/") == self.etag);
        let (status, body) = if unchanged {
            ("304 Not Modified", &[][..])
        } else {
            ("200 OK", self.body)
        };
        let more = [
            ("Cache-Control", "no-cache"),
            ("ETag", self.etag),
            ("Content-Encoding", "gzip"),
        ];
        // The length is the whole file's in both answers (RFC 9110, 8.6).
        let head = crate::http::headers(
            status,
            self.mime,
            self.body.len() as u64,
            &more,
            Some(self.path),
        );
        (head, body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    #[test]
    fn a_browser_with_the_file_is_not_sent_it_again() {
        let page = find("/").expect("the page should be served");
        let (head, body) = page.answer("");
        let head = String::from_utf8(head).expect("a head should be text");
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        assert!(head.contains(&format!("ETag: {}\r\n", page.etag)));
        assert_eq!(body, page.body);
        for known in [
            page.etag.to_owned(),
            format!("W/{}", page.etag),
            format!("\"other\", {}", page.etag),
        ] {
            let (head, body) = page.answer(&known);
            assert!(head.starts_with(b"HTTP/1.1 304"), "{known}");
            assert!(body.is_empty());
        }
        assert_eq!(page.answer("\"other\"").1, page.body);
    }

    #[test]
    fn only_the_page_s_files_are_served() {
        for path in [
            "/chess.d.ts",
            "/index.html",
            "/views",
            "/views/",
            "/../build.rs",
            "/none.js",
            "/chess.d.ts",
            "",
        ] {
            assert!(find(path).is_none(), "{path}");
        }
        for path in [
            "/app.js",
            "/locale/en.js",
            "/roms.json",
            "/chess.LICENSE",
            "/pieces.svg",
        ] {
            assert!(find(path).is_some(), "{path}");
        }
    }

    /// Whatever a script imports, at once or later, is served under that name.
    #[test]
    fn every_import_is_served() {
        fn scripts(folder: &Path, found: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(folder).expect("the folder should be readable") {
                let path = entry.expect("the file should be readable").path();
                if path.is_dir() {
                    scripts(&path, found);
                } else if path.extension().is_some_and(|extension| extension == "js") {
                    found.push(path);
                }
            }
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut found = Vec::new();
        scripts(&root, &mut found);
        let mut imports = 0;
        for script in found {
            let text = std::fs::read_to_string(&script).expect("a script should be text");
            let folder = script.parent().expect("a script should be in a folder");
            let is_script = |path: &str| Path::new(path).extension().is_some_and(|e| e == "js");
            for literal in text.split('"').filter(|text| {
                (text.starts_with("./") || text.starts_with("../")) && is_script(text)
            }) {
                let mut path = folder
                    .strip_prefix(&root)
                    .expect("in the assets")
                    .to_path_buf();
                for part in literal.split('/') {
                    match part {
                        "." => {}
                        ".." => assert!(path.pop(), "{literal} leaves the assets"),
                        name => path.push(name),
                    }
                }
                let served = format!("/{}", path.display());
                assert!(
                    find(&served).is_some(),
                    "{} wants {served}",
                    script.display()
                );
                imports += 1;
            }
        }
        assert!(imports > 50, "{imports}");
    }
}
