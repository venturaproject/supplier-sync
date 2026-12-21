use ring::{
    aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey},
    rand::{SecureRandom, SystemRandom},
};

#[derive(Debug, thiserror::Error)]
pub enum CredentialCipherError {
    #[error("credential encryption is not configured")]
    NotConfigured,
    #[error("credential encryption failed")]
    EncryptionFailed,
    #[error("credential ciphertext is invalid")]
    InvalidCiphertext,
    #[error("credential decryption failed")]
    DecryptionFailed,
}

#[derive(Clone, Default)]
pub struct CredentialCipher {
    key: Option<[u8; 32]>,
}

impl CredentialCipher {
    pub fn from_env() -> anyhow::Result<Self> {
        let Some(value) = std::env::var("SUPPLIER_SYNC_CREDENTIALS_KEY")
            .ok()
            .filter(|value| !value.trim().is_empty())
        else {
            return Ok(Self::default());
        };
        let decoded = hex::decode(value.trim())?;
        let key: [u8; 32] = decoded.try_into().map_err(|_| {
            anyhow::anyhow!("SUPPLIER_SYNC_CREDENTIALS_KEY must be 64 hexadecimal characters")
        })?;
        Ok(Self { key: Some(key) })
    }

    pub fn encrypt(&self, plaintext: &str) -> Result<Vec<u8>, CredentialCipherError> {
        let key = self
            .key
            .as_ref()
            .ok_or(CredentialCipherError::NotConfigured)?;
        let random = SystemRandom::new();
        let mut nonce_bytes = [0; 12];
        random
            .fill(&mut nonce_bytes)
            .map_err(|_| CredentialCipherError::EncryptionFailed)?;
        let unbound = UnboundKey::new(&AES_256_GCM, key)
            .map_err(|_| CredentialCipherError::EncryptionFailed)?;
        let key = LessSafeKey::new(unbound);
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);
        let mut ciphertext = plaintext.as_bytes().to_vec();
        key.seal_in_place_append_tag(nonce, Aad::empty(), &mut ciphertext)
            .map_err(|_| CredentialCipherError::EncryptionFailed)?;
        let mut result = nonce_bytes.to_vec();
        result.extend(ciphertext);
        Ok(result)
    }

    #[allow(dead_code)]
    pub fn decrypt(&self, ciphertext: &[u8]) -> Result<String, CredentialCipherError> {
        let key = self
            .key
            .as_ref()
            .ok_or(CredentialCipherError::NotConfigured)?;
        if ciphertext.len() < 12 {
            return Err(CredentialCipherError::InvalidCiphertext);
        }
        let unbound = UnboundKey::new(&AES_256_GCM, key)
            .map_err(|_| CredentialCipherError::DecryptionFailed)?;
        let key = LessSafeKey::new(unbound);
        let nonce_bytes: [u8; 12] = ciphertext[..12]
            .try_into()
            .map_err(|_| CredentialCipherError::InvalidCiphertext)?;
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);
        let mut plaintext = ciphertext[12..].to_vec();
        let plaintext = key
            .open_in_place(nonce, Aad::empty(), &mut plaintext)
            .map_err(|_| CredentialCipherError::DecryptionFailed)?;
        Ok(std::str::from_utf8(plaintext)
            .map_err(|_| CredentialCipherError::InvalidCiphertext)?
            .to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::CredentialCipher;

    #[test]
    fn encrypts_and_decrypts_source_token() {
        let cipher = CredentialCipher { key: Some([7; 32]) };
        let token = "supplier-token-value";

        let encrypted = cipher.encrypt(token).unwrap();
        assert!(
            !encrypted
                .windows(token.len())
                .any(|window| window == token.as_bytes())
        );
        assert_eq!(cipher.decrypt(&encrypted).unwrap(), token);
    }

    #[test]
    fn rejects_encryption_without_a_configured_key() {
        assert!(CredentialCipher::default().encrypt("token").is_err());
    }
}
