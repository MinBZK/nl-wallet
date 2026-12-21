use std::collections::HashMap;

use derive_more::Debug;
use language_tags::LanguageTag;
use serde::Deserialize;
use serde::Serialize;
use serde_with::MapPreventDuplicates;
use serde_with::serde_as;

use self::string::Description;
use self::string::NumericCode;
use self::string::TextCode;
use crate::credential_offer::PreAuthTransactionCode;
use crate::credential_offer::PreAuthTransactionCodeInputMode;

pub mod string {
    use std::num::NonZeroU8;
    use std::str::FromStr;

    use derive_more::AsRef;
    use derive_more::Display;
    use derive_more::Into;
    use serde_with::DeserializeFromStr;
    use serde_with::SerializeDisplay;

    /// The maximum character length of the `description` field in the `tx_code` section of a Credential Offer, as
    /// defined by OpenID4VCI. Note that the specification is ambiguous on whether this length is in bytes, Unicode
    /// scalar values or Unicode grapheme clusters. In order to err on the conservative side, the code below measures
    /// the length in bytes, as encoded in UTF-8.
    ///
    /// See: <https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#section-4.1.1-5.2.2.2.2.3>
    const MAX_DESCRIPTION_LENGTH: usize = 300;

    #[derive(Debug, thiserror::Error)]
    #[error("description is longer than {MAX_DESCRIPTION_LENGTH} bytes: {0}")]
    pub struct DescriptionLengthError(pub String);

    /// Wraps a string that is guaranteed to be at most 300 bytes long, which is to be used in the `description` field
    /// of the `tx_code` within a Credential Offer.
    #[derive(Debug, Clone, PartialEq, Eq, AsRef, Display, Into, SerializeDisplay, DeserializeFromStr)]
    pub struct Description(String);

    impl Description {
        pub fn try_new(description: String) -> Result<Self, DescriptionLengthError> {
            if description.len() > MAX_DESCRIPTION_LENGTH {
                return Err(DescriptionLengthError(description));
            }

            Ok(Self(description))
        }
    }

    impl FromStr for Description {
        type Err = DescriptionLengthError;

        fn from_str(s: &str) -> Result<Self, Self::Err> {
            Self::try_new(s.to_string())
        }
    }

    #[derive(Debug, thiserror::Error)]
    pub enum TextCodeError {
        #[error("textual transaction code should be between 1 and 255 bytes in length, received: {0}")]
        Length(usize),

        #[error("textual transaction code contains at least one character that is not displayable ASCII")]
        NonAsciiOrNotDisplayable,
    }

    /// Wraps a string that is guaranteed to be composed of 1 to 255 displayable ASCII characters, which is to be used
    /// as a textual Transaction Code. As a convenience, it also includes the character length, which is evaluated
    /// during construction.
    #[derive(Clone, AsRef, Display, SerializeDisplay, DeserializeFromStr)]
    #[display("{code}")]
    pub struct TextCode {
        #[as_ref(str)]
        code: String,

        length: NonZeroU8,
    }

    impl TextCode {
        pub fn try_new(code: String) -> Result<Self, TextCodeError> {
            if code.chars().any(|char| !char.is_ascii_graphic()) {
                return Err(TextCodeError::NonAsciiOrNotDisplayable);
            }

            let length = u8::try_from(code.len())
                .and_then(NonZeroU8::try_from)
                .map_err(|_| TextCodeError::Length(code.len()))?;

            Ok(Self { code, length })
        }

        pub fn length(&self) -> NonZeroU8 {
            self.length
        }
    }

    impl FromStr for TextCode {
        type Err = TextCodeError;

        fn from_str(s: &str) -> Result<Self, Self::Err> {
            Self::try_new(s.to_string())
        }
    }

    #[derive(Debug, thiserror::Error)]
    pub enum NumericCodeError {
        #[error("numeric transaction code should be between 1 and 255 bytes in length, received: {0}")]
        Length(usize),

        #[error("numeric transaction code contains at least one non-numeric character")]
        NotNumeric,
    }

    /// Wraps a string that is guaranteed to be composed of 1 to 255 numerical ASCII characters, which is to be used as
    /// a numeric Transaction Code. As a convenience, it also includes the character length, which is evaluated during
    /// construction.
    #[derive(Clone, AsRef, Display, SerializeDisplay, DeserializeFromStr)]
    #[display("{code}")]
    pub struct NumericCode {
        #[as_ref(str)]
        code: String,

        length: NonZeroU8,
    }

    impl NumericCode {
        pub fn try_new(code: String) -> Result<Self, NumericCodeError> {
            if code.chars().any(|char| !char.is_ascii_digit()) {
                return Err(NumericCodeError::NotNumeric);
            }

            let length = u8::try_from(code.len())
                .and_then(NonZeroU8::try_from)
                .map_err(|_| NumericCodeError::Length(code.len()))?;

            Ok(Self { code, length })
        }

        pub fn length(&self) -> NonZeroU8 {
            self.length
        }
    }

    impl FromStr for NumericCode {
        type Err = NumericCodeError;

        fn from_str(s: &str) -> Result<Self, Self::Err> {
            Self::try_new(s.to_string())
        }
    }
}

/// The contents of a Transaction code, which can be either numeric or textual.
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "code_type", rename_all = "snake_case")]
pub enum TransactionCode {
    Numeric { code: NumericCode },
    Text { code: TextCode },
}

impl AsRef<str> for TransactionCode {
    fn as_ref(&self) -> &str {
        match &self {
            TransactionCode::Numeric { code: transaction_code } => transaction_code.as_ref(),
            TransactionCode::Text { code: transaction_code } => transaction_code.as_ref(),
        }
    }
}

/// This informs the `PreAuthorizingIssuer` if a provided transaction code should be presumed to be part of a type of
/// transaction code that always has the same length. This information is then encoded in the Credential Offer in order
/// to aid the Wallet's UI.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransactionCodeLength {
    #[default]
    Variable,
    Static,
}

/// An issuer of credentials provides this to the `PreAuthorizingIssuer` when creating a new Pre-Authorized session that
/// includes a Transaction Code. It includes:
///
/// - The Transaction Code, which is either numeric or textual.
/// - Whether this transaction code is of constant length.
/// - Textual descriptions of the Transaction Code that are to be shown to the Wallet's user, one per language code.
#[serde_as]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransactionCodeParameters {
    #[debug(skip)]
    #[serde(flatten)]
    pub code: TransactionCode,

    #[serde(default)]
    pub length_type: TransactionCodeLength,

    #[serde(default)]
    #[serde_as(as = "MapPreventDuplicates<_, _>")]
    pub descriptions: HashMap<LanguageTag, Description>,

    pub fallback_description: Description,
}

impl TransactionCodeParameters {
    /// Convert the Transaction Code parameters to [`PreAuthTransactionCode`], which is then included in the Credential
    /// Offer. The supplied [`LanguageTag`] can be taken from the `Accept-Language` header of the HTTP request that
    /// fetches the Credential Offer, if the initial offer is by reference. If the initial offer is by value, if the
    /// header is absent or if the requested language is not present, the `fallback_description` will be used instead.
    ///
    /// Note that this matching is extremely naive, as it will only do exactly matching on the provided [`LanguageTag`].
    /// That means that, for example, if a user requests `nl` and the issuer has a description with `nl-NL` configured,
    /// this description will not be returned. This is an intentional limitation, as the Issuer is currently not
    /// production-grade and fully spec-compliant matching of available language and a `Accept-Language` header requires
    /// a lot of added complexity.
    pub fn to_pre_auth_transaction_code(&self, language: Option<&LanguageTag>) -> PreAuthTransactionCode {
        let (input_mode, code_length) = match &self.code {
            TransactionCode::Numeric { code: transaction_code } => {
                (PreAuthTransactionCodeInputMode::Numeric, transaction_code.length())
            }
            TransactionCode::Text { code: transaction_code } => {
                (PreAuthTransactionCodeInputMode::Text, transaction_code.length())
            }
        };

        let length = match self.length_type {
            TransactionCodeLength::Variable => None,
            TransactionCodeLength::Static => Some(code_length),
        };

        let description = language
            .and_then(|language| self.descriptions.get(language))
            .unwrap_or(&self.fallback_description);

        PreAuthTransactionCode {
            input_mode: Some(input_mode),
            length,
            description: Some(description.clone().into()),
        }
    }
}

#[cfg(any(test, feature = "test"))]
pub mod mock {
    use serde_json::json;

    use super::TransactionCodeParameters;

    impl TransactionCodeParameters {
        pub fn example_json() -> serde_json::Value {
            json!({
                "code": "12345",
                "code_type": "numeric",
                "length_type": "static",
                "descriptions": {
                    "en": "The same code you use on your luggage.",
                    "ja": "スーツケースのコードと同じです。",
                },
                "fallback_description": "🧳"
            })
        }

        pub fn new_mock() -> Self {
            serde_json::from_value(Self::example_json()).unwrap()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use language_tags::LanguageTag;
    use rstest::rstest;

    use super::TransactionCode;
    use super::TransactionCodeLength;
    use super::TransactionCodeParameters;
    use super::string::Description;
    use super::string::DescriptionLengthError;
    use super::string::NumericCode;
    use super::string::NumericCodeError;
    use super::string::TextCode;
    use super::string::TextCodeError;
    use crate::credential_offer::PreAuthTransactionCodeInputMode;

    #[rstest]
    #[case::empty(String::new())]
    #[case::ascii_at_limit("x".repeat(300))]
    #[case::multi_byte_at_limit("迷惑".repeat(50))]
    #[case::emoji_at_limit("🐈".repeat(75))]
    fn test_description_ok(#[case] input: String) {
        let constructor_description = Description::try_new(input.clone()).expect("description should be valid");
        let parse_description = input.parse::<Description>().expect("description should be valid");

        assert_eq!(constructor_description.as_ref(), &input);
        assert_eq!(parse_description.as_ref(), &input);
    }

    #[rstest]
    #[case::ascii_over_limit("x".repeat(301))]
    #[case::multi_byte_over_limit("迷惑".repeat(51))]
    #[case::emoji_over_limit("🐈".repeat(76))]
    fn test_description_length_error(#[case] input: String) {
        let constructor_error = Description::try_new(input.clone()).expect_err("description should not be valid");
        let parse_error = input
            .parse::<Description>()
            .expect_err("description should not be valid");

        assert_matches!(constructor_error, DescriptionLengthError(description) if description == input);
        assert_matches!(parse_error, DescriptionLengthError(description) if description == input);
    }

    #[rstest]
    #[case::single("x", 1)]
    #[case::all_x_at_limit("x".repeat(255), 255)]
    #[case::long_text("thequickbrownfoxjumpsoverthelazydog", 35)]
    fn test_text_code_ok(#[case] input: String, #[case] expected_length: u8) {
        let expected_length = expected_length.try_into().unwrap();

        let constructor_text_code = TextCode::try_new(input.clone()).expect("text code should be valid");
        let parse_text_code = input.parse::<TextCode>().expect("text code should be valid");

        assert_eq!(constructor_text_code.as_ref(), &input);
        assert_eq!(constructor_text_code.length(), expected_length);

        assert_eq!(parse_text_code.as_ref(), &input);
        assert_eq!(parse_text_code.length(), expected_length);
    }

    #[rstest]
    #[case::space(" ")]
    #[case::lf("\n")]
    #[case::escape("\x1b")]
    #[case::e_accent("é")]
    #[case::multi_byte("迷惑")]
    #[case::cat("🐈")]
    #[case::herd_of_cats("🐈🐈‍⬛🐈🐈‍⬛🐈")]
    fn test_text_code_non_ascii_or_not_displayable_error(#[case] input: String) {
        let constructor_error = TextCode::try_new(input.clone())
            .err()
            .expect("text code should not be valid");
        let parse_error = input.parse::<TextCode>().err().expect("text code should not be valid");

        assert_matches!(constructor_error, TextCodeError::NonAsciiOrNotDisplayable);
        assert_matches!(parse_error, TextCodeError::NonAsciiOrNotDisplayable);
    }

    #[rstest]
    #[case::empty("", 0)]
    #[case::over_limit("x".repeat(256), 256)]
    fn test_text_code_length_error(#[case] input: String, #[case] expected_size: usize) {
        let constructor_error = TextCode::try_new(input.clone())
            .err()
            .expect("text code should not be valid");
        let parse_error = input.parse::<TextCode>().err().expect("text code should not be valid");

        assert_matches!(constructor_error, TextCodeError::Length(size) if size == expected_size);
        assert_matches!(parse_error, TextCodeError::Length(size) if size == expected_size);
    }

    #[rstest]
    #[case::single("1", 1)]
    #[case::all_ones_at_limit("1".repeat(255), 255)]
    #[case::all_digits("1234567890", 10)]
    fn test_numeric_code_ok(#[case] input: String, #[case] expected_length: u8) {
        let expected_length = expected_length.try_into().unwrap();

        let constructor_numeric_code = NumericCode::try_new(input.clone()).expect("numeric code should be valid");
        let parse_numeric_code = input.parse::<NumericCode>().expect("numeric code should be valid");

        assert_eq!(constructor_numeric_code.as_ref(), &input);
        assert_eq!(constructor_numeric_code.length(), expected_length);

        assert_eq!(parse_numeric_code.as_ref(), &input);
        assert_eq!(parse_numeric_code.length(), expected_length);
    }

    #[rstest]
    #[case::ascii_letter("x")]
    #[case::ascii_digit_letter_mix("123l123")]
    #[case::multi_byte("迷惑")]
    #[case::emoji("🐈")]
    #[case::circled_digits("①②③")]
    #[case::vulgar_fractions("¼½¾")]
    #[case::cjk("一二三")]
    #[case::fullwidth_digits("１２３")]
    fn test_numeric_code_not_numeric_error(#[case] input: String) {
        let constructor_error = NumericCode::try_new(input.clone())
            .err()
            .expect("numeric code should not be valid");
        let parse_error = input
            .parse::<NumericCode>()
            .err()
            .expect("numeric code should not be valid");

        assert_matches!(constructor_error, NumericCodeError::NotNumeric);
        assert_matches!(parse_error, NumericCodeError::NotNumeric);
    }

    #[rstest]
    #[case::empty("", 0)]
    #[case::over_limit("1".repeat(256), 256)]
    fn test_numeric_code_length_error(#[case] input: String, #[case] expected_size: usize) {
        let constructor_error = NumericCode::try_new(input.clone())
            .err()
            .expect("numeric code should not be valid");
        let parse_error = input
            .parse::<NumericCode>()
            .err()
            .expect("numeric code should not be valid");

        assert_matches!(constructor_error, NumericCodeError::Length(size) if size == expected_size);
        assert_matches!(parse_error, NumericCodeError::Length(size) if size == expected_size);
    }

    #[test]
    fn test_transaction_code_parameters_serialization() {
        // Deserializing the example JSON should result in a valid `TransactionCodeParameters`.
        let parameters = serde_json::from_value::<TransactionCodeParameters>(TransactionCodeParameters::example_json())
            .expect("transaction code parameters should deserialize successfully");

        let TransactionCode::Numeric { code } = &parameters.code else {
            panic!("transaction code should be numeric");
        };
        assert_eq!(code.as_ref(), "12345");
        assert_matches!(parameters.length_type, TransactionCodeLength::Static);

        assert_eq!(parameters.descriptions.len(), 2);
        assert_eq!(
            parameters.descriptions.get(&LanguageTag::parse("en").unwrap()),
            Some(&"The same code you use on your luggage.".parse().unwrap())
        );
        assert_eq!(
            parameters.descriptions.get(&LanguageTag::parse("ja").unwrap()),
            Some(&"スーツケースのコードと同じです。".parse().unwrap())
        );

        assert_eq!(parameters.fallback_description.as_ref(), "🧳");

        // Serializing the `TransactionCodeParameters` should result in the same JSON as the input JSON.
        assert_eq!(
            serde_json::to_value(parameters).unwrap(),
            TransactionCodeParameters::example_json()
        );
    }

    #[rstest]
    fn test_transaction_code_parameters_to_pre_auth_transaction_code(
        #[values(
            /// variable_code_length
            TransactionCodeLength::Variable,
            /// static_code_length
            TransactionCodeLength::Static,
        )]
        length_type: TransactionCodeLength,
        #[values(
            /// numeric_code
            None,
            /// text_code
            Some("acode")
        )]
        text_code: Option<&str>,
    ) {
        let mut parameters = TransactionCodeParameters::new_mock();
        parameters.length_type = length_type;

        let (expected_code, expected_input_mode) = if let Some(text_code) = text_code {
            parameters.code = TransactionCode::Text {
                code: text_code.parse().unwrap(),
            };

            (text_code, PreAuthTransactionCodeInputMode::Text)
        } else {
            ("12345", PreAuthTransactionCodeInputMode::Numeric)
        };

        let expected_length_hint = match length_type {
            TransactionCodeLength::Variable => None,
            TransactionCodeLength::Static => Some(5.try_into().unwrap()),
        };

        assert_eq!(parameters.code.as_ref(), expected_code);

        // Using an optional language tag, the `TransactionCodeParameters` can provide a `PreAuthTransactionCode` that
        // can be included in a `CredentialOffer`.
        let pre_auth_transaction_code =
            parameters.to_pre_auth_transaction_code(Some(&LanguageTag::parse("en").unwrap()));

        assert_eq!(pre_auth_transaction_code.input_mode, Some(expected_input_mode));
        assert_eq!(pre_auth_transaction_code.length, expected_length_hint);
        assert_eq!(
            pre_auth_transaction_code.description.as_deref(),
            Some("The same code you use on your luggage.")
        );

        // Requesting an unknown language code should result in the fallback description.
        let pre_auth_transaction_code =
            parameters.to_pre_auth_transaction_code(Some(&LanguageTag::parse("nl").unwrap()));
        assert_eq!(pre_auth_transaction_code.description.as_deref(), Some("🧳"));

        // Requesting no language code should also result in the fallback description.
        let pre_auth_transaction_code = parameters.to_pre_auth_transaction_code(None);
        assert_eq!(pre_auth_transaction_code.description.as_deref(), Some("🧳"));
    }
}
