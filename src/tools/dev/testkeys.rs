use std::path::PathBuf;
use std::sync::OnceLock;

use ed25519_dalek::SigningKey;
use pkcs8::{EncodePrivateKey as _, EncodePublicKey as _, LineEnding};
use tempfile::TempDir;

fn folder() -> &'static TempDir {
    static KEYS: OnceLock<TempDir> = OnceLock::new();
    KEYS.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
        let rsa = rsa::PrivateKey::new(&mut getrandom::SysRng, 2048).unwrap();
        write("rsa.pem", &rsa.to_pkcs8_pem(LineEnding::LF).unwrap());
        write(
            "rsa.pub.pem",
            &rsa.to_public_key()
                .to_public_key_pem(LineEnding::LF)
                .unwrap(),
        );
        let ec = (0..64)
            .find_map(|_| p256::SecretKey::from_slice(&rand::random::<[u8; 32]>()).ok())
            .unwrap();
        write("ec256.pem", &ec.to_pkcs8_pem(LineEnding::LF).unwrap());
        write(
            "ec256.pub.pem",
            &ec.public_key().to_public_key_pem(LineEnding::LF).unwrap(),
        );
        let ed = SigningKey::from_bytes(&rand::random::<[u8; 32]>());
        write("ed.pem", &ed.to_pkcs8_pem(LineEnding::LF).unwrap());
        write(
            "ed.pub.pem",
            &ed.verifying_key()
                .to_public_key_pem(LineEnding::LF)
                .unwrap(),
        );
        dir
    })
}

pub(super) fn key(name: &str) -> String {
    let path: PathBuf = folder().path().join(name);
    path.display().to_string()
}
