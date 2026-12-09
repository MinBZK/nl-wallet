use http_utils::urls::ALLOWED_HTTP_SCHEMES;
use nutype::nutype;
use url::Url;

use crate::credential_offer::OPENID4VCI_CREDENTIAL_OFFER_URL_SCHEME;
use crate::server_state::SessionToken;

const SESSION_TOKEN_PLACEHOLDER: &str = "{session_token}";

/// A URL that may contain one or more `{session_token}` placeholders. Any other text is passed through unchanged.
#[nutype(
    derive(Debug, Clone, FromStr, Serialize, Deserialize),
    validate(predicate = ReturnUrlTemplate::is_valid_return_url_template),
)]
pub struct ReturnUrlTemplate(String);

impl ReturnUrlTemplate {
    /// # Errors
    ///
    /// Returns an error if the token makes the URL invalid, e.g. a placeholder in the host and a token with characters
    /// not allowed there.
    pub fn into_url(self, session_token: &SessionToken) -> Result<Url, url::ParseError> {
        Self::format(&self.into_inner(), session_token.as_ref()).parse()
    }

    fn format(template: &str, session_token: &str) -> String {
        template.replace(SESSION_TOKEN_PLACEHOLDER, session_token)
    }

    /// Checks that the template, filled in with a sample token, is a URL with an allowed scheme, so that
    /// [`Self::into_url`] can never produce a different scheme.
    ///
    /// Note: this does not guarantee that [`Self::into_url`] succeeds for every token.
    fn is_valid_return_url_template(s: &str) -> bool {
        Self::format(s, "SessionToken").parse::<Url>().is_ok_and(|url| {
            url.scheme() == OPENID4VCI_CREDENTIAL_OFFER_URL_SCHEME || ALLOWED_HTTP_SCHEMES.contains(&url.scheme())
        })
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case("https://example.com/{session_token}", true)]
    #[case("https://example.com/return/{session_token}", true)]
    #[case("https://example.com/return/{session_token}/url", true)]
    #[case("https://example.com/{session_token}/", true)]
    #[case("https://example.com/return/{session_token}/", true)]
    #[case("https://example.com/return/{session_token}/url/", true)]
    #[case("https://example.com/return/{session_token}?hello=world&bye=mars#hashtag", true)]
    #[case("https://example.com/{session_token}/{session_token}", true)]
    #[case("https://example.com/", true)]
    #[case("https://example.com/return", true)]
    #[case("https://example.com/return/url", true)]
    #[case("https://example.com/return/", true)]
    #[case("https://example.com/return/url/", true)]
    #[case("https://example.com/return/?hello=world&bye=mars#hashtag", true)]
    #[case("https://example.com/{not_session_token}", true)]
    #[case("https://example.com/{session_token}/{not_session_token}", true)]
    #[case("https://example.com/{", true)]
    #[case("https://example.com/}", true)]
    #[case("https://example.com/{}", true)]
    #[case("https://example.com/{{session_token}}", true)]
    #[case("https://example.com/{session_{session_token}token}", true)]
    #[case("https://example.com/?token={session_token:>40}", true)]
    #[case("https://example.com:{session_token}/", false)]
    #[case("https://example{session_token}.com/", true)]
    #[case("https://{session_token}@example.com/", true)]
    #[case("https://user:{session_token}@example.com/", true)]
    #[case("https:{session_token}", true)]
    #[case("https://example.com/return#{session_token}", true)]
    #[case("file://etc/passwd", false)]
    #[case("file://etc/{session_token}", false)]
    #[case("https://{session_token}", true)]
    #[cfg_attr(feature = "allow_insecure_url", case("http://example.com/{session_token}", true))]
    #[cfg_attr(
        not(feature = "allow_insecure_url"),
        case("http://example.com/{session_token}", false)
    )]
    fn test_return_url_template(#[case] return_url_string: String, #[case] should_parse: bool) {
        assert_eq!(return_url_string.parse::<ReturnUrlTemplate>().is_ok(), should_parse);
        assert_eq!(
            ReturnUrlTemplate::is_valid_return_url_template(&return_url_string),
            should_parse
        );
    }

    #[test]
    fn test_return_url_template_into_url() {
        let template: ReturnUrlTemplate = "https://example.com/return/{session_token}?token={session_token}"
            .parse()
            .unwrap();

        let url = template.into_url(&SessionToken::from("abc123")).unwrap();

        assert_eq!(url.as_str(), "https://example.com/return/abc123?token=abc123");
    }

    #[test]
    fn test_return_url_template_into_url_keeps_other_braces() {
        let template: ReturnUrlTemplate = "https://example.com/{other}/{session_token}?a={b}#{c}".parse().unwrap();

        let url = template.into_url(&SessionToken::from("abc123")).unwrap();

        assert_eq!(url.as_str(), "https://example.com/%7Bother%7D/abc123?a={b}#{c}");
    }

    #[test]
    fn test_return_url_template_into_url_invalid_session_token() {
        let template: ReturnUrlTemplate = "https://example{session_token}.com/".parse().unwrap();

        let _ = template
            .into_url(&SessionToken::from("%"))
            .expect_err("session token should result in an invalid URL");
    }
}
