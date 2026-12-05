use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng},
};
use rand::{RngCore, rngs::OsRng as RandomOsRng};

use crate::application::auth::{Passwords, SessionTokens};

pub struct Argon2Passwords;
impl Passwords for Argon2Passwords {
    fn hash(&self, password: &str) -> anyhow::Result<String> {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map(|hash| hash.to_string())
            .map_err(|error| anyhow::anyhow!("Password hashing failed: {error}"))
    }
    fn verify(&self, password: &str, hash: &str) -> bool {
        PasswordHash::new(hash).ok().is_some_and(|parsed| {
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok()
        })
    }
}

pub struct RandomSessionTokens;
impl SessionTokens for RandomSessionTokens {
    fn generate(&self) -> String {
        let mut bytes = [0_u8; 32];
        RandomOsRng.fill_bytes(&mut bytes);
        hex::encode(bytes)
    }
}
