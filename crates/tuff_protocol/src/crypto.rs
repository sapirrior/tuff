use aes::Aes128;
use cfb8::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit, generic_array::GenericArray};
use rsa::pkcs8::DecodePublicKey;
use rsa::{Pkcs1v15Encrypt, RsaPublicKey};
use sha1::{Digest, Sha1};

pub type Aes128Cfb8Enc = cfb8::Encryptor<Aes128>;
pub type Aes128Cfb8Dec = cfb8::Decryptor<Aes128>;

pub struct StreamCipher {
    enc: Aes128Cfb8Enc,
    dec: Aes128Cfb8Dec,
}

impl StreamCipher {
    pub fn new(shared_secret: &[u8; 16]) -> Self {
        Self {
            enc: Aes128Cfb8Enc::new_from_slices(shared_secret, shared_secret)
                .expect("valid 16-byte key/iv"),
            dec: Aes128Cfb8Dec::new_from_slices(shared_secret, shared_secret)
                .expect("valid 16-byte key/iv"),
        }
    }

    pub fn encrypt(&mut self, data: &mut [u8]) {
        for byte in data.iter_mut() {
            let block = GenericArray::from_mut_slice(std::slice::from_mut(byte));
            self.enc.encrypt_block_mut(block);
        }
    }

    pub fn decrypt(&mut self, data: &mut [u8]) {
        for byte in data.iter_mut() {
            let block = GenericArray::from_mut_slice(std::slice::from_mut(byte));
            self.dec.decrypt_block_mut(block);
        }
    }
}

pub fn encrypt_rsa_pkcs1_v15(public_key_der: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    let pub_key = RsaPublicKey::from_public_key_der(public_key_der)
        .map_err(|e| format!("Invalid server RSA key: {e}"))?;
    let mut rng = rand::thread_rng();
    pub_key
        .encrypt(&mut rng, Pkcs1v15Encrypt, data)
        .map_err(|e| format!("RSA encrypt failed: {e}"))
}

/// Exact Minecraft 1.8.9 signed two's-complement SHA-1 hex digest.
pub fn minecraft_server_hash(
    server_id: &str,
    shared_secret: &[u8],
    public_key_der: &[u8],
) -> String {
    let mut hasher = Sha1::new();
    hasher.update(server_id.as_bytes());
    hasher.update(shared_secret);
    hasher.update(public_key_der);
    let mut hash: [u8; 20] = hasher.finalize().into();

    let negative = (hash[0] & 0x80) != 0;
    if negative {
        let mut carry = true;
        for byte in hash.iter_mut().rev() {
            *byte = !*byte;
            if carry {
                let (next, overflow) = byte.overflowing_add(1);
                *byte = next;
                carry = overflow;
            }
        }
    }

    let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    let trimmed = hex.trim_start_matches('0');
    let trimmed = if trimmed.is_empty() { "0" } else { trimmed };
    if negative {
        format!("-{trimmed}")
    } else {
        trimmed.to_string()
    }
}
