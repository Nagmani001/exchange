use rand::RngCore;
use scrypt::Params;
use unicode_normalization::UnicodeNormalization;

use super::cookies::constant_time_eq;

pub const MIN_PASSWORD_LENGTH: usize = 8;
pub const MAX_PASSWORD_LENGTH: usize = 128;

fn derive(password: &str, salt: &str) -> Vec<u8> {
    let params = Params::new(14, 16, 1, 64).expect("valid scrypt params");
    let normalized: String = password.nfkc().collect();
    let mut out = vec![0u8; 64];
    scrypt::scrypt(normalized.as_bytes(), salt.as_bytes(), &params, &mut out).expect("valid output length");
    out
}

fn hash_blocking(password: &str) -> String {
    let mut salt = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt);
    let salt = hex::encode(salt);
    let key = derive(password, &salt);
    format!("{salt}:{}", hex::encode(key))
}

fn verify_blocking(hash: &str, password: &str) -> bool {
    let Some((salt, key)) = hash.split_once(':') else {
        return false;
    };
    let Ok(expected) = hex::decode(key) else {
        return false;
    };
    constant_time_eq(&derive(password, salt), &expected)
}

pub async fn hash(password: String) -> String {
    tokio::task::spawn_blocking(move || hash_blocking(&password))
        .await
        .expect("hash task panicked")
}

pub async fn verify(hash: String, password: String) -> bool {
    tokio::task::spawn_blocking(move || verify_blocking(&hash, &password))
        .await
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_and_verify() {
        let h = hash_blocking("correct horse");
        assert!(verify_blocking(&h, "correct horse"));
        assert!(!verify_blocking(&h, "wrong horse"));
        assert_eq!(h.split(':').next().unwrap().len(), 32);
        assert_eq!(h.split(':').nth(1).unwrap().len(), 128);
    }
}
