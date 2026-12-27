//! Seals what the database keeps and nobody may read in a copy of it: the
//! secret of an organisation's provider. AES-256-GCM with a key made from
//! `SECRET_KEY`.

use aws_lc_rs::aead::{AES_256_GCM, Aad, NONCE_LEN, Nonce, RandomizedNonceKey};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};

use crate::config::Secret;
use crate::{Error, Result};

fn key(secret: &Secret) -> Result<RandomizedNonceKey> {
    let key = Sha256::digest(format!("acta-tempus/seal/1\n{}", secret.reveal()));
    RandomizedNonceKey::new(&AES_256_GCM, &key).map_err(|_| Error::fault("no key to seal with"))
}

/// `place` belongs to it: what is sealed for one row does not open in another.
pub fn seal(secret: &Secret, place: &str, text: &str) -> Result<String> {
    let mut sealed = text.as_bytes().to_vec();
    let nonce = key(secret)?.seal_in_place_append_tag(Aad::from(place), &mut sealed);
    let nonce = nonce.map_err(|_| Error::fault("not sealed"))?;
    Ok(URL_SAFE_NO_PAD.encode([nonce.as_ref().as_slice(), &sealed].concat()))
}

/// `None`: sealed with another key, or for another place.
pub fn open(secret: &Secret, place: &str, sealed: &str) -> Option<String> {
    let mut bytes = URL_SAFE_NO_PAD.decode(sealed).ok()?;
    let (nonce, text) = bytes.split_at_mut_checked(NONCE_LEN)?;
    let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
    let text = key(secret).ok()?.open_in_place(nonce, Aad::from(place), text).ok()?;
    String::from_utf8(text.to_vec()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_opens_with_its_key_and_in_its_place() {
        let (one, two) = (Secret::from("a".repeat(32)), Secret::from("b".repeat(32)));
        let sealed = seal(&one, "org-1", "geheim ä").unwrap();
        assert_ne!(sealed, seal(&one, "org-1", "geheim ä").unwrap());
        assert_eq!(open(&one, "org-1", &sealed).as_deref(), Some("geheim ä"));
        assert_eq!(open(&two, "org-1", &sealed), None);
        assert_eq!(open(&one, "org-2", &sealed), None);
        assert_eq!(open(&one, "org-1", "kurz"), None);
    }
}
