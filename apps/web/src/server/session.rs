//! Anonymous visitors. There are no accounts: whoever holds the cookie owns the mixes.

use axum::{extract::Request, middleware::Next, response::Response};
use axum_extra::extract::{
    CookieJar,
    cookie::{Cookie, SameSite},
};
use uuid::Uuid;

const COOKIE: &str = "multiplay_visitor";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Visitor(String);

impl Visitor {
    pub fn new() -> Self {
        Self(Uuid::new_v4().to_string())
    }

    fn from_cookie(value: &str) -> Option<Self> {
        Uuid::try_parse(value).ok().map(|id| Self(id.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for Visitor {
    fn default() -> Self {
        Self::new()
    }
}

/// Makes a [`Visitor`] available to every request, and renews the cookie on
/// each one so it doesn't run out for people who keep coming back.
pub async fn identify(
    secure: bool,
    jar: CookieJar,
    mut request: Request,
    next: Next,
) -> (CookieJar, Response) {
    let visitor = jar.get(COOKIE).and_then(|cookie| Visitor::from_cookie(cookie.value())).unwrap_or_default();

    let cookie = Cookie::build((COOKIE, visitor.0.clone()))
        .path("/")
        .http_only(true)
        .secure(secure)
        .same_site(SameSite::Lax)
        .permanent();

    request.extensions_mut().insert(visitor);
    let response = next.run(request).await;
    (jar.add(cookie), response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_well_formed_cookies_are_accepted() {
        let visitor = Visitor::new();
        assert_eq!(Visitor::from_cookie(visitor.as_str()), Some(visitor));
        assert_eq!(Visitor::from_cookie("1"), None);
        assert_eq!(Visitor::from_cookie(""), None);
    }
}
