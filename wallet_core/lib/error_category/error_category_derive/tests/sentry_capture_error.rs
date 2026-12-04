use std::future::Future;
use std::sync::Arc;

use error_category::sentry::filter_and_scrub_sensitive_data;
use rstest::rstest;
use sentry::ClientOptions;
use sentry::Level;
use sentry::test::with_captured_events;
use sentry::test::with_captured_events_options;

// Macro is applied in module, to verify whether `pub` is handled correctly
mod my_module {
    use error_category::ErrorCategory;
    use error_category::sentry_capture_error;
    use thiserror::Error;

    // Test `sentry_capture_error` on regular functions
    #[sentry_capture_error]
    pub fn foo() -> Result<(), Error> {
        Err(Error::CriticalError)
    }

    #[sentry_capture_error]
    pub fn bar<'a, T>(_value: &'a T) -> Result<&'a str, Error> {
        Err(Error::CriticalError)
    }

    #[sentry_capture_error]
    pub async fn baz<'a, T>(_value: &'a T) -> Result<&'a str, Error> {
        Err(Error::CriticalError)
    }

    #[sentry_capture_error]
    pub fn question_mark(result: Result<(), EarlyReturnError>) -> Result<(), EarlyReturnError> {
        result?;
        Ok(())
    }

    #[sentry_capture_error]
    #[expect(
        clippy::question_mark,
        reason = "Exercise explicit early returns in the capture macro"
    )]
    pub fn explicit_return(result: Result<(), EarlyReturnError>) -> Result<(), EarlyReturnError> {
        if let Err(error) = result {
            return Err(error);
        }
        Ok(())
    }

    #[sentry_capture_error]
    pub async fn question_mark_async(result: Result<(), EarlyReturnError>) -> Result<(), EarlyReturnError> {
        std::future::ready(result).await?;
        Ok(())
    }

    #[sentry_capture_error]
    #[expect(
        clippy::question_mark,
        reason = "Exercise explicit early returns in the capture macro"
    )]
    pub async fn explicit_return_async(result: Result<(), EarlyReturnError>) -> Result<(), EarlyReturnError> {
        if let Err(error) = std::future::ready(result).await {
            return Err(error);
        }
        Ok(())
    }

    pub struct Wallet;

    #[derive(ErrorCategory, Debug, Error)]
    pub enum Error {
        #[error("Just some error")]
        #[category(critical)]
        CriticalError,
    }

    #[derive(ErrorCategory, Debug, Error)]
    pub enum EarlyReturnError {
        #[error("Just some error")]
        #[category(critical)]
        Critical,
        #[error("sensitive error: {0}")]
        #[category(pd)]
        Sensitive(#[source] SensitiveError),
        #[error("expected error")]
        #[category(expected)]
        Expected,
    }

    #[derive(Debug, Error)]
    #[error("private test message")]
    pub struct SensitiveError;

    // Test `sentry_capture_error` on functions in `impl` blocks
    impl Wallet {
        #[sentry_capture_error]
        pub fn test_method(&self) -> Result<(), Error> {
            Err(Error::CriticalError)
        }

        #[sentry_capture_error]
        pub(crate) fn test_associated_fn<'a, T>(_value: &'a T) -> Result<&'a str, Error> {
            Err(Error::CriticalError)
        }
    }

    pub trait Foo {
        fn foo(&self) -> Result<(), Error>;
        fn bar<'a, T>(&self, value: &'a T) -> Result<&'a str, Error>;
        async fn baz<'a, T>(&self, _value: &'a T) -> Result<&'a str, Error>;
    }

    // Test `sentry_capture_error` on all functions in `impl Trait` blocks
    #[sentry_capture_error]
    impl Foo for Wallet {
        fn foo(&self) -> Result<(), Error> {
            Err(Error::CriticalError)
        }

        fn bar<'a, T>(&self, _value: &'a T) -> Result<&'a str, Error> {
            Err(Error::CriticalError)
        }

        async fn baz<'a, T>(&self, _value: &'a T) -> Result<&'a str, Error> {
            Err(Error::CriticalError)
        }
    }

    pub struct Purse<T>(pub T);

    pub trait MoneyContainer<T> {
        fn foo(&self) -> Result<T, Error>;
        fn bar<'a>(&self, value: &'a T) -> Result<&'a str, Error>;
        async fn baz<'a>(&self, _value: &'a T) -> Result<&'a str, Error>;
    }

    // Test `sentry_capture_error` on all functions in `impl Trait` blocks with generics
    #[sentry_capture_error]
    impl<T> MoneyContainer<T> for Purse<T> {
        fn foo(&self) -> Result<T, Error> {
            Err(Error::CriticalError)
        }

        fn bar<'a>(&self, _value: &'a T) -> Result<&'a str, Error> {
            Err(Error::CriticalError)
        }

        async fn baz<'a>(&self, _value: &'a T) -> Result<&'a str, Error> {
            Err(Error::CriticalError)
        }
    }
}

use my_module::*;

#[test]
fn test_foo() {
    let events = with_captured_events(|| {
        let _ = foo();
    });
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].level, Level::Error);
    assert_eq!(
        events[0].exception.values[0].ty,
        "sentry_capture_error::my_module::Error::CriticalError".to_string()
    );
    assert_eq!(events[0].exception.values[0].value, Some("Just some error".to_string()));
}

#[test]
fn test_bar() {
    let events = with_captured_events(|| {
        let _ = bar(&42);
    });
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].level, Level::Error);
    assert_eq!(
        events[0].exception.values[0].ty,
        "sentry_capture_error::my_module::Error::CriticalError".to_string()
    );
    assert_eq!(events[0].exception.values[0].value, Some("Just some error".to_string()));
}

#[test]
fn test_baz() {
    let events = with_captured_events(|| {
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        rt.block_on(async {
            let _ = baz(&42).await;
        });
    });
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].level, Level::Error);
    assert_eq!(
        events[0].exception.values[0].ty,
        "sentry_capture_error::my_module::Error::CriticalError".to_string()
    );
    assert_eq!(events[0].exception.values[0].value, Some("Just some error".to_string()));
}

#[test]
fn test_test_method() {
    let wallet = Wallet;
    let events = with_captured_events(|| {
        let _ = wallet.test_method();
    });
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].level, Level::Error);
    assert_eq!(
        events[0].exception.values[0].ty,
        "sentry_capture_error::my_module::Error::CriticalError".to_string()
    );
    assert_eq!(events[0].exception.values[0].value, Some("Just some error".to_string()));
}

#[test]
fn test_test_associated_fn() {
    let events = with_captured_events(|| {
        let _ = Wallet::test_associated_fn(&42);
    });
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].level, Level::Error);
    assert_eq!(
        events[0].exception.values[0].ty,
        "sentry_capture_error::my_module::Error::CriticalError".to_string()
    );
    assert_eq!(events[0].exception.values[0].value, Some("Just some error".to_string()));
}

#[test]
fn test_wallet_foo() {
    let wallet = Wallet;

    let events = with_captured_events(|| {
        let _ = wallet.foo();
    });
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].level, Level::Error);
    assert_eq!(
        events[0].exception.values[0].ty,
        "sentry_capture_error::my_module::Error::CriticalError".to_string()
    );
    assert_eq!(events[0].exception.values[0].value, Some("Just some error".to_string()));
}

#[test]
fn test_wallet_bar() {
    let wallet = Wallet;
    let events = with_captured_events(|| {
        let _ = wallet.bar(&42);
    });
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].level, Level::Error);
    assert_eq!(
        events[0].exception.values[0].ty,
        "sentry_capture_error::my_module::Error::CriticalError".to_string()
    );
    assert_eq!(events[0].exception.values[0].value, Some("Just some error".to_string()));
}

#[test]
fn test_wallet_baz() {
    let wallet = Wallet;
    let events = with_captured_events(|| {
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        rt.block_on(async {
            let _ = wallet.baz(&42).await;
        });
    });
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].level, Level::Error);
    assert_eq!(
        events[0].exception.values[0].ty,
        "sentry_capture_error::my_module::Error::CriticalError".to_string()
    );
    assert_eq!(events[0].exception.values[0].value, Some("Just some error".to_string()));
}

#[test]
fn test_purse_foo() {
    let purse = Purse(42);

    let events = with_captured_events(|| {
        let _ = purse.foo();
    });
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].level, Level::Error);
    assert_eq!(
        events[0].exception.values[0].ty,
        "sentry_capture_error::my_module::Error::CriticalError".to_string()
    );
    assert_eq!(events[0].exception.values[0].value, Some("Just some error".to_string()));
}

#[test]
fn test_purse_bar() {
    let purse = Purse(42);

    let events = with_captured_events(|| {
        let _ = purse.bar(&42);
    });
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].level, Level::Error);
    assert_eq!(
        events[0].exception.values[0].ty,
        "sentry_capture_error::my_module::Error::CriticalError".to_string()
    );
    assert_eq!(events[0].exception.values[0].value, Some("Just some error".to_string()));
}

#[test]
fn test_purse_baz() {
    let purse = Purse(42);

    let events = with_captured_events(|| {
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        rt.block_on(async {
            let _ = purse.baz(&42).await;
        });
    });
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].level, Level::Error);
    assert_eq!(
        events[0].exception.values[0].ty,
        "sentry_capture_error::my_module::Error::CriticalError".to_string()
    );
    assert_eq!(events[0].exception.values[0].value, Some("Just some error".to_string()));
}

fn assert_early_return_reporting(run: impl Fn(Result<(), EarlyReturnError>) -> Result<(), EarlyReturnError>) {
    let events = with_captured_events(|| {
        assert!(matches!(
            run(Err(EarlyReturnError::Critical)),
            Err(EarlyReturnError::Critical)
        ));
    });
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].level, Level::Error);
    assert_eq!(
        events[0].exception.values[0].ty,
        "sentry_capture_error::my_module::EarlyReturnError::Critical"
    );
    assert_eq!(events[0].exception.values[0].value.as_deref(), Some("Just some error"));

    let events = with_captured_events(|| {
        assert!(run(Ok(())).is_ok());
    });
    assert!(events.is_empty());
}

#[rstest]
#[case::question_mark(question_mark)]
#[case::explicit_return(explicit_return)]
fn test_sync_early_returns(#[case] run: fn(Result<(), EarlyReturnError>) -> Result<(), EarlyReturnError>) {
    assert_early_return_reporting(run);
}

#[rstest]
#[case::question_mark(question_mark_async)]
#[case::explicit_return(explicit_return_async)]
fn test_async_early_returns<F: Future<Output = Result<(), EarlyReturnError>>>(
    #[case] run: impl Fn(Result<(), EarlyReturnError>) -> F,
) {
    let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
    assert_early_return_reporting(|result| rt.block_on(run(result)));
}

#[test]
fn test_early_return_sensitive_error_keeps_cause_types_without_messages() {
    let events = with_captured_events_options(
        || {
            let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
            let result = rt.block_on(question_mark_async(Err(EarlyReturnError::Sensitive(SensitiveError))));
            assert!(matches!(result, Err(EarlyReturnError::Sensitive(_))));
        },
        ClientOptions {
            before_send: Some(Arc::new(filter_and_scrub_sensitive_data)),
            ..Default::default()
        },
    );

    assert_eq!(events.len(), 1);
    assert_eq!(events[0].tags.get("category").map(String::as_str), Some("pd"));
    assert_eq!(events[0].exception.values.len(), 2);
    assert_eq!(events[0].exception.values[0].ty, "SensitiveError");
    assert_eq!(
        events[0].exception.values[1].ty,
        "sentry_capture_error::my_module::EarlyReturnError::Sensitive"
    );
    assert!(events[0].exception.iter().all(|exception| exception.value.is_none()));
    assert!(!format!("{:?}", events[0]).contains("private test message"));
}

#[test]
fn test_early_return_expected_error_is_filtered() {
    let events = with_captured_events_options(
        || {
            assert!(matches!(
                explicit_return(Err(EarlyReturnError::Expected)),
                Err(EarlyReturnError::Expected)
            ));
        },
        ClientOptions {
            before_send: Some(Arc::new(filter_and_scrub_sensitive_data)),
            ..Default::default()
        },
    );

    assert!(events.is_empty());
}
