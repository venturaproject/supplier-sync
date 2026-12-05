use ring::{
    aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey},
    rand::{SecureRandom, SystemRandom},
};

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

    pub fn encrypt(&self, plaintext: &str) -> anyhow::Result<Vec<u8>> {
        let key = self
            .key
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("credential_encryption_not_configured"))?;
        let random = SystemRandom::new();
        let mut nonce_bytes = [0; 12];
        random
            .fill(&mut nonce_bytes)
            .map_err(|_| anyhow::anyhow!("credential_encryption_failed"))?;
        let unbound = UnboundKey::new(&AES_256_GCM, key)
            .map_err(|_| anyhow::anyhow!("credential_encryption_failed"))?;
        let key = LessSafeKey::new(unbound);
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);
        let mut ciphertext = plaintext.as_bytes().to_vec();
        key.seal_in_place_append_tag(nonce, Aad::empty(), &mut ciphertext)
            .map_err(|_| anyhow::anyhow!("credential_encryption_failed"))?;
        let mut result = nonce_bytes.to_vec();
        result.extend(ciphertext);
        Ok(result)
    }

    #[allow(dead_code)]
    pub fn decrypt(&self, ciphertext: &[u8]) -> anyhow::Result<String> {
        let key = self
            .key
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("credential_encryption_not_configured"))?;
        anyhow::ensure!(ciphertext.len() >= 12, "invalid_credential_ciphertext");
        let unbound = UnboundKey::new(&AES_256_GCM, key)
            .map_err(|_| anyhow::anyhow!("credential_decryption_failed"))?;
        let key = LessSafeKey::new(unbound);
        let nonce_bytes: [u8; 12] = ciphertext[..12]
            .try_into()
            .map_err(|_| anyhow::anyhow!("invalid_credential_ciphertext"))?;
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);
        let mut plaintext = ciphertext[12..].to_vec();
        let plaintext = key
            .open_in_place(nonce, Aad::empty(), &mut plaintext)
            .map_err(|_| anyhow::anyhow!("credential_decryption_failed"))?;
        Ok(std::str::from_utf8(plaintext)?.to_owned())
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
