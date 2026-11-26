use std::marker::PhantomData;

use derive_more::AsRef;
use derive_more::Debug;
use derive_more::Into;

#[derive(Clone)]
pub struct InitializationVector(pub Vec<u8>);

#[derive(Clone)]
pub struct Encrypted<T> {
    pub data: Vec<u8>,
    pub iv: InitializationVector,
    _decrypted_data: PhantomData<T>,
}

impl<T> Encrypted<T> {
    pub fn new(data: Vec<u8>, iv: InitializationVector) -> Self {
        Self {
            data,
            iv,
            _decrypted_data: PhantomData,
        }
    }
}

impl<T> std::fmt::Debug for Encrypted<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Encrypted")
            .field("iv", &self.iv.0)
            .field("_decrypted_data", &self._decrypted_data)
            .finish_non_exhaustive()
    }
}

/// The deterministic AES-SIV ciphertext (RFC 5297) of a `T`, as produced by
/// [`Hsm::encrypt_siv()`](crate::model::Hsm::encrypt_siv). Unlike [`Encrypted`] there is no IV: the same plaintext
/// under the same key always gives the same ciphertext, which is what allows looking it up.
#[derive(Debug, Clone, AsRef, Into, PartialEq, Eq)]
pub struct SivEncrypted<T> {
    #[debug(skip)]
    #[as_ref([u8])]
    #[into]
    data: Vec<u8>,
    _decrypted_data: PhantomData<T>,
}

impl<T> SivEncrypted<T> {
    pub(crate) fn new(data: Vec<u8>) -> Self {
        Self {
            data,
            _decrypted_data: PhantomData,
        }
    }

    /// Wraps a ciphertext without it having been produced by [`Hsm::encrypt_siv()`](crate::model::Hsm::encrypt_siv).
    /// This should only be used for ciphertexts read from a trusted source, i.e. the database.
    pub fn dangerous_from_storage(data: Vec<u8>) -> Self {
        Self::new(data)
    }
}
