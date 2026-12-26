use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use ring::rand::{SecureRandom, SystemRandom};
use std::fs;
use std::path::Path;

pub const ENIGMA_KEYBOOK_MAGIC: &[u8; 16] = b"NVENIGMA_KEY_V1\0";
pub const ENIGMA_KEYBOOK_LEN: usize = 16384;
pub const ENIGMA_MASTER_KEY_OFFSET: usize = 16;
pub const ENIGMA_HINT_KEY_OFFSET: usize = 48;
pub const ENIGMA_ROTORS_OFFSET: usize = 80;
pub const ENIGMA_ROTOR_COUNT: usize = 256;
pub const ENIGMA_ROTOR_SIZE: usize = 32;
pub const ENIGMA_CORPUS_OFFSET: usize = 8272; // 80 + 256 * 32
pub const ENIGMA_CORPUS_LEN: usize = 8112; // 16384 - 8272

#[derive(Clone, Debug)]
pub struct EnigmaKeybook {
    pub raw: Vec<u8>,
}

impl EnigmaKeybook {
    pub fn generate() -> Result<Self, String> {
        let rng = SystemRandom::new();
        let mut raw = vec![0u8; ENIGMA_KEYBOOK_LEN];
        raw[0..16].copy_from_slice(ENIGMA_KEYBOOK_MAGIC);

        // Master key + Hint key + 256 rotors = 8256 bytes pure CSPRNG
        rng.fill(&mut raw[16..ENIGMA_CORPUS_OFFSET])
            .map_err(|_| "CSPRNG failure generating Enigma keybook".to_string())?;

        // Build low-entropy realistic corpus for padding
        let mut rand_pool = vec![0u8; 2048];
        rng.fill(&mut rand_pool)
            .map_err(|_| "CSPRNG failure generating Enigma corpus".to_string())?;

        const TOKENS: &[&[u8]] = &[
            b"GET /cdn-cgi/trace HTTP/1.1\r\nHost: ",
            b"application/octet-stream",
            b"session_ticket=",
            b"quic-v1;h3=\"h3-29\"",
            b"TLS_AES_128_GCM_SHA256",
            b"stun:global.stun.twilio.com",
            b"Cache-Control: no-cache\r\n",
            b"\x00\x00\x00\x01\x00\x01\x00\x00",
        ];

        let mut pos = ENIGMA_CORPUS_OFFSET;
        let mut r_idx = 0usize;
        let mut t_idx = 0usize;
        while pos < ENIGMA_KEYBOOK_LEN {
            let tok = TOKENS[(t_idx + (rand_pool[r_idx % rand_pool.len()] as usize)) % TOKENS.len()];
            let take_tok = tok.len().min(ENIGMA_KEYBOOK_LEN - pos);
            raw[pos..pos + take_tok].copy_from_slice(&tok[..take_tok]);
            pos += take_tok;
            t_idx += 1;

            let zeros = (rand_pool[(r_idx + 1) % rand_pool.len()] as usize % 6) + 2;
            let take_z = zeros.min(ENIGMA_KEYBOOK_LEN - pos);
            for b in &mut raw[pos..pos + take_z] {
                *b = rand_pool[r_idx % rand_pool.len()] & 0x3F;
            }
            pos += take_z;

            let noise = (rand_pool[(r_idx + 2) % rand_pool.len()] as usize % 8) + 2;
            let take_n = noise.min(ENIGMA_KEYBOOK_LEN - pos);
            for i in 0..take_n {
                raw[pos + i] = rand_pool[(r_idx + 3 + i) % rand_pool.len()];
            }
            pos += take_n;
            r_idx += 5;
        }

        Ok(Self { raw })
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() != ENIGMA_KEYBOOK_LEN {
            return Err(format!(
                "Некорректный размер файла ключа .nvkey: {} байт (ожидается {})",
                bytes.len(),
                ENIGMA_KEYBOOK_LEN
            ));
        }
        if &bytes[0..16] != ENIGMA_KEYBOOK_MAGIC {
            return Err("Неверный заголовок файла ключа .nvkey (ожидается NVENIGMA_KEY_V1)".to_string());
        }
        Ok(Self {
            raw: bytes.to_vec(),
        })
    }

    pub fn from_base64(b64: &str) -> Result<Self, String> {
        let cleaned: String = b64.chars().filter(|c| !c.is_whitespace()).collect();
        let bytes = BASE64
            .decode(cleaned.as_bytes())
            .map_err(|e| format!("Ошибка декодирования Base64 ключа Enigma: {}", e))?;
        Self::from_bytes(&bytes)
    }

    pub fn to_base64(&self) -> String {
        BASE64.encode(&self.raw)
    }

    pub fn from_file(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path)
            .map_err(|e| format!("Не удалось прочитать файл ключа {}: {}", path.display(), e))?;
        Self::from_bytes(&bytes)
    }

    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Ошибка создания папки {}: {}", parent.display(), e))?;
        }
        fs::write(path, &self.raw)
            .map_err(|e| format!("Ошибка записи файла ключа {}: {}", path.display(), e))
    }

    #[inline]
    pub fn master_key(&self) -> &[u8] {
        &self.raw[ENIGMA_MASTER_KEY_OFFSET..ENIGMA_MASTER_KEY_OFFSET + 32]
    }

    #[inline]
    pub fn hint_key(&self) -> &[u8] {
        &self.raw[ENIGMA_HINT_KEY_OFFSET..ENIGMA_HINT_KEY_OFFSET + 32]
    }

    #[inline]
    pub fn rotor(&self, idx: u8) -> &[u8] {
        let start = ENIGMA_ROTORS_OFFSET + (idx as usize) * ENIGMA_ROTOR_SIZE;
        &self.raw[start..start + ENIGMA_ROTOR_SIZE]
    }

    #[inline]
    pub fn copy_corpus(&self, start_offset: usize, dst: &mut [u8]) {
        if dst.is_empty() {
            return;
        }
        let corpus = &self.raw[ENIGMA_CORPUS_OFFSET..ENIGMA_KEYBOOK_LEN];
        let mut idx = start_offset % ENIGMA_CORPUS_LEN;
        for b in dst.iter_mut() {
            *b = corpus[idx];
            idx += 1;
            if idx >= ENIGMA_CORPUS_LEN {
                idx = 0;
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct EnigmaTelemetry {
    pub handshakes_sent: u64,
    pub decoys_sent: u64,
    pub last_rotor_summary: Option<String>,
    pub packets_tx: u64,
    pub packets_rx: u64,
}

/// Validates that `candidate` is a strictly local, non-UNC path residing inside `key_dir`.
/// Prevents Windows UNC/SMB NTLMv2 leaks and arbitrary local file reads from untrusted URIs.
fn resolve_safe_local_keybook_path(key_dir: &Path, candidate: &str) -> Option<std::path::PathBuf> {
    let trimmed = candidate.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("\\\\")
        || trimmed.starts_with("//")
        || trimmed.contains("..")
    {
        return None;
    }
    let canon_dir = fs::canonicalize(key_dir).ok()?;
    let canon_file = fs::canonicalize(Path::new(trimmed)).ok()?;
    if canon_file.starts_with(&canon_dir) && canon_file.is_file() {
        Some(canon_file)
    } else {
        None
    }
}

pub fn ensure_profile_keybook(
    app_data_dir: &Path,
    profile_id: &str,
    b64_opt: Option<&str>,
    path_opt: Option<&str>,
) -> Result<(EnigmaKeybook, String), String> {
    let safe_id: String = profile_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    let safe_id = if safe_id.is_empty() {
        "profile".to_string()
    } else {
        safe_id
    };
    let key_dir = app_data_dir.join("enigma_keys");

    if let Some(b64) = b64_opt {
        if !b64.trim().is_empty() {
            let kb = EnigmaKeybook::from_base64(b64)?;
            let file_path = key_dir.join(format!("{}.nvkey", safe_id));
            let _ = kb.save_to_file(&file_path);
            return Ok((kb, file_path.to_string_lossy().to_string()));
        }
    }
    if let Some(p_str) = path_opt {
        if let Some(safe_path) = resolve_safe_local_keybook_path(&key_dir, p_str) {
            let kb = EnigmaKeybook::from_file(&safe_path)?;
            return Ok((kb, safe_path.to_string_lossy().to_string()));
        }
    }
    let fallback_path = key_dir.join(format!("{}.nvkey", safe_id));
    if fallback_path.exists() {
        let kb = EnigmaKeybook::from_file(&fallback_path)?;
        return Ok((kb, fallback_path.to_string_lossy().to_string()));
    }
    Err("Для профиля Hydra v2 не найден файл ключа (.nvkey). Импортируйте .nvkey или перевыпустите профиль с VPS.".to_string())
}
