use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const MANIFEST_FILE: &str = "manifest.json";
pub const SIGNATURE_FILE: &str = "manifest.sig";
pub const RECORD_FILE: &str = "blocks.json";
pub const MANIFEST_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Disposition {
    Private,
    Preview,
    Public,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    pub name: String,
    pub sha256: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: u32,
    pub id: String,
    pub title: String,
    pub disposition: Disposition,
    pub tool_version: String,
    pub key_id: String,
    pub files: Vec<FileEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicKeyFile {
    pub algorithm: String,
    pub key_id: String,
    pub public_key: String,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum VerifyError {
    #[error("manifest-missing")]
    ManifestMissing,
    #[error("signature-missing")]
    SignatureMissing,
    #[error("manifest-unreadable")]
    ManifestUnreadable,
    #[error("signature-invalid")]
    SignatureInvalid,
    #[error("key-mismatch")]
    KeyMismatch,
    #[error("public-key-invalid")]
    PublicKeyInvalid,
    #[error("id-mismatch")]
    IdMismatch,
    #[error("disposition-private")]
    DispositionPrivate,
    #[error("file-missing:{0}")]
    FileMissing(String),
    #[error("hash-mismatch:{0}")]
    HashMismatch(String),
    #[error("unlisted-file:{0}")]
    Unlisted(String),
    #[error("unsafe-name")]
    UnsafeName,
    #[error("io")]
    Io,
}

pub fn key_id(key: &VerifyingKey) -> String {
    let digest = Sha256::digest(key.as_bytes());
    hex::encode(&digest[..8])
}

pub fn public_key_file(key: &SigningKey) -> PublicKeyFile {
    let verifying = key.verifying_key();
    PublicKeyFile {
        algorithm: "ed25519".into(),
        key_id: key_id(&verifying),
        public_key: hex::encode(verifying.as_bytes()),
    }
}

pub fn read_public_key(path: &Path) -> Result<PublicKeyFile, VerifyError> {
    let bytes = fs::read(path).map_err(|_| VerifyError::PublicKeyInvalid)?;
    let file: PublicKeyFile =
        serde_json::from_slice(&bytes).map_err(|_| VerifyError::PublicKeyInvalid)?;
    verifying_key(&file)?;
    Ok(file)
}

fn verifying_key(file: &PublicKeyFile) -> Result<VerifyingKey, VerifyError> {
    if file.algorithm != "ed25519" {
        return Err(VerifyError::PublicKeyInvalid);
    }
    let raw = hex::decode(&file.public_key).map_err(|_| VerifyError::PublicKeyInvalid)?;
    let array: [u8; 32] = raw.try_into().map_err(|_| VerifyError::PublicKeyInvalid)?;
    let key = VerifyingKey::from_bytes(&array).map_err(|_| VerifyError::PublicKeyInvalid)?;
    if key_id(&key) != file.key_id {
        return Err(VerifyError::PublicKeyInvalid);
    }
    Ok(key)
}

pub fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

pub fn safe_id(id: &str) -> bool {
    safe_name(id) && !id.contains('.')
}

pub fn entry_for(name: &str, bytes: &[u8]) -> FileEntry {
    FileEntry {
        name: name.to_string(),
        sha256: hex::encode(Sha256::digest(bytes)),
        bytes: bytes.len() as u64,
    }
}

pub fn write_signed(
    out_root: &Path,
    manifest: &Manifest,
    files: &[(String, Vec<u8>)],
    signer: &SigningKey,
) -> io::Result<()> {
    let staging = out_root.join(format!(".staging-{}", manifest.id));
    if staging.exists() {
        fs::remove_dir_all(&staging)?;
    }
    fs::create_dir_all(&staging)?;
    for (name, bytes) in files {
        fs::write(staging.join(name), bytes)?;
    }
    let mut body = serde_json::to_vec_pretty(manifest).map_err(io::Error::other)?;
    body.push(b'\n');
    let signature = signer.sign(&body);
    fs::write(staging.join(MANIFEST_FILE), &body)?;
    fs::write(
        staging.join(SIGNATURE_FILE),
        format!("{}\n", hex::encode(signature.to_bytes())),
    )?;
    let target = out_root.join(&manifest.id);
    if target.exists() {
        fs::remove_dir_all(&target)?;
    }
    fs::rename(&staging, &target)
}

pub fn verify_dir(dir: &Path, key: &PublicKeyFile) -> Result<Manifest, VerifyError> {
    let verifying = verifying_key(key)?;
    let body = fs::read(dir.join(MANIFEST_FILE)).map_err(|_| VerifyError::ManifestMissing)?;
    let sig_text =
        fs::read_to_string(dir.join(SIGNATURE_FILE)).map_err(|_| VerifyError::SignatureMissing)?;
    let sig_raw = hex::decode(sig_text.trim()).map_err(|_| VerifyError::SignatureInvalid)?;
    let sig_array: [u8; 64] = sig_raw
        .try_into()
        .map_err(|_| VerifyError::SignatureInvalid)?;
    let signature = Signature::from_bytes(&sig_array);
    verifying
        .verify(&body, &signature)
        .map_err(|_| VerifyError::SignatureInvalid)?;
    let manifest: Manifest =
        serde_json::from_slice(&body).map_err(|_| VerifyError::ManifestUnreadable)?;
    if manifest.version != MANIFEST_VERSION {
        return Err(VerifyError::ManifestUnreadable);
    }
    if manifest.key_id != key.key_id {
        return Err(VerifyError::KeyMismatch);
    }
    if manifest.disposition == Disposition::Private {
        return Err(VerifyError::DispositionPrivate);
    }
    let dir_name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(VerifyError::IdMismatch)?;
    if dir_name != manifest.id {
        return Err(VerifyError::IdMismatch);
    }
    let mut listed = BTreeSet::new();
    for entry in &manifest.files {
        if !safe_name(&entry.name) || entry.name == MANIFEST_FILE || entry.name == SIGNATURE_FILE {
            return Err(VerifyError::UnsafeName);
        }
        let path = dir.join(&entry.name);
        let meta = fs::symlink_metadata(&path)
            .map_err(|_| VerifyError::FileMissing(entry.name.clone()))?;
        if !meta.is_file() {
            return Err(VerifyError::UnsafeName);
        }
        let bytes = fs::read(&path).map_err(|_| VerifyError::FileMissing(entry.name.clone()))?;
        if hex::encode(Sha256::digest(&bytes)) != entry.sha256 || bytes.len() as u64 != entry.bytes
        {
            return Err(VerifyError::HashMismatch(entry.name.clone()));
        }
        listed.insert(entry.name.clone());
    }
    for item in fs::read_dir(dir).map_err(|_| VerifyError::Io)?.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        if name == MANIFEST_FILE || name == SIGNATURE_FILE {
            continue;
        }
        if !listed.contains(&name) {
            return Err(VerifyError::Unlisted(name));
        }
    }
    Ok(manifest)
}
