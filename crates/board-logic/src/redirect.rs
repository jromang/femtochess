//! Which redirects a board follows, one connection a hop: a GET's only, never from HTTPS down to
//! HTTP, [`MAX_REDIRECTS`] at most, and never with the request's credentials.

use femtochess_platform::{Method, REDIRECTS, redirect_target};
use thiserror::Error;

/// The redirects a GET follows (ureq on the PC: 10). Hugging Face's files take one.
pub const MAX_REDIRECTS: usize = 5;

/// A redirect that is not followed. Only the host it comes from is told: a URL may carry a
/// signature.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum RedirectError {
    #[error("{from}: more than {MAX_REDIRECTS} redirects")]
    TooMany { from: String },
    /// Nowhere, not HTTP(S), or from HTTPS down to HTTP ([`redirect_target`]).
    #[error("{from}: a redirect ({status}) not followed")]
    Refused { from: String, status: u16 },
}

/// The way of a request: where it is, how many redirects brought it there.
#[derive(Clone, Debug)]
pub struct Route {
    url: String,
    redirects: usize,
}

impl Route {
    pub fn new(url: &str) -> Route {
        Route {
            url: url.to_string(),
            redirects: 0,
        }
    }

    /// The URL to ask now.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Its host.
    pub fn host(&self) -> &str {
        host(&self.url)
    }

    /// Goes on to `location`, the redirect's header, from a response of `status`.
    pub fn follow(&mut self, status: u16, location: &str) -> Result<(), RedirectError> {
        let from = self.host().to_string();
        if self.redirects == MAX_REDIRECTS {
            return Err(RedirectError::TooMany { from });
        }
        self.redirects += 1;
        self.url =
            redirect_target(&self.url, location).ok_or(RedirectError::Refused { from, status })?;
        Ok(())
    }
}

/// Whether a response of `status` to `method` sends the request elsewhere. A POST's or a DELETE's
/// answer is its answer, whatever it is.
pub fn is_redirect(method: Method, status: u16) -> bool {
    method == Method::Get && REDIRECTS.contains(&status)
}

/// Whether the request's header `name` goes on with a redirect: not `Authorization`, which is for
/// the first host alone (as ureq's default on the PC).
pub fn follows_redirect(name: &str) -> bool {
    !name.eq_ignore_ascii_case("Authorization")
}

/// The host of `url`, for the log and the errors (never the path or the query).
pub fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', '?', '#']).next().unwrap_or(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_get_alone_is_redirected() {
        for status in [301, 302, 303, 307, 308] {
            assert!(is_redirect(Method::Get, status), "{status}");
            assert!(!is_redirect(Method::Post, status), "{status}");
            assert!(!is_redirect(Method::Delete, status), "{status}");
        }
        for status in [200, 206, 300, 304, 404, 500] {
            assert!(!is_redirect(Method::Get, status), "{status}");
        }
    }

    #[test]
    fn a_route_follows_a_path_then_another_host() {
        let mut route = Route::new("https://huggingface.co/a/resolve/main/x.json");
        assert_eq!(route.follow(307, "/api/resolve-cache/x.json"), Ok(()));
        assert_eq!(
            route.url(),
            "https://huggingface.co/api/resolve-cache/x.json"
        );
        assert_eq!(route.follow(302, "https://cdn.hf.co/x?Signature=s"), Ok(()));
        assert_eq!(route.url(), "https://cdn.hf.co/x?Signature=s");
        assert_eq!(route.host(), "cdn.hf.co");
    }

    #[test]
    fn a_loop_ends() {
        let mut route = Route::new("https://a.org/x");
        for _ in 0..MAX_REDIRECTS {
            assert_eq!(route.follow(302, "/x"), Ok(()));
        }
        let from = "a.org".to_string();
        assert_eq!(
            route.follow(302, "/x"),
            Err(RedirectError::TooMany { from })
        );
    }

    #[test]
    fn https_never_goes_down_to_http() {
        let mut route = Route::new("https://a.org/x?token=1");
        let refused = route.follow(302, "http://a.org/x");
        let refused = refused.expect_err("a downgrade");
        assert_eq!(refused.to_string(), "a.org: a redirect (302) not followed");
        assert!(route.follow(302, "").is_err(), "nowhere");
    }

    #[test]
    fn credentials_stay_with_the_first_host() {
        assert!(!follows_redirect("Authorization"));
        assert!(!follows_redirect("authorization"));
        assert!(follows_redirect("Accept"));
    }

    #[test]
    fn a_host_is_told_without_the_rest_of_its_url() {
        assert_eq!(host("https://a.org:8443/x?token=1"), "a.org:8443");
        assert_eq!(host("https://a.org?token=1"), "a.org");
        assert_eq!(host("https://a.org#x"), "a.org");
        assert_eq!(host("a.org/x"), "a.org");
    }
}
