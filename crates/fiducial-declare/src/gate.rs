use std::collections::BTreeMap;
use std::path::Path;

use ed25519_dalek::SigningKey;
use serde::Serialize;

use crate::manifest::{
    entry_for, key_id, safe_id, safe_name, write_signed, Disposition, Manifest, MANIFEST_FILE,
    MANIFEST_VERSION, RECORD_FILE, SIGNATURE_FILE,
};
use crate::patterns::{normalize, scan, Protected};

#[derive(Debug, Clone)]
pub struct Block {
    pub id: String,
    pub texts: Vec<String>,
    pub polygon: Vec<(f32, f32)>,
    pub approved: bool,
}

#[derive(Debug, Clone)]
pub struct Artifact {
    pub name: String,
    pub bytes: Vec<u8>,
    pub text_layers: Vec<String>,
    pub metadata: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct Candidate {
    pub id: String,
    pub title: String,
    pub disposition: Disposition,
    pub blocks: Vec<Block>,
    pub artifacts: Vec<Artifact>,
}

#[derive(Debug, Clone, Default)]
pub struct Confirmation {
    pub typed_title: String,
    pub public_confirmed: bool,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum GateError {
    #[error("a private document cannot be declared")]
    Private,
    #[error("invalid declaration id")]
    InvalidId,
    #[error("invalid artifact name")]
    InvalidName,
    #[error("nothing to declare: no artifacts")]
    NoArtifacts,
    #[error("protected pattern `{kind}` in {target}")]
    ProtectedPattern { kind: &'static str, target: String },
    #[error("text of block `{block}` is not approved but appears in {target}")]
    UnapprovedText { block: String, target: String },
    #[error("the typed title does not match the document title")]
    ConfirmationMismatch,
    #[error("the public disposition needs a second explicit confirmation")]
    PublicConfirmationMissing,
    #[error("embedded {kind} metadata in {target}")]
    EmbeddedMetadata { kind: &'static str, target: String },
    #[error("write failed")]
    Write,
}

#[derive(Serialize)]
struct RecordBlock<'a> {
    id: &'a str,
    sha256: String,
    texts: &'a [String],
    polygon: &'a [(f32, f32)],
}

#[derive(Serialize)]
struct Record<'a> {
    version: u32,
    id: &'a str,
    blocks: Vec<RecordBlock<'a>>,
}

pub fn declare(
    candidate: &Candidate,
    confirmation: &Confirmation,
    out_root: &Path,
    signer: &SigningKey,
    tool_version: &str,
) -> Result<Manifest, GateError> {
    check(candidate)?;
    scan_outputs(candidate)?;
    confirm(candidate, confirmation)?;
    let record = build_record(candidate);
    sign(candidate, record, out_root, signer, tool_version)
}

pub fn check(candidate: &Candidate) -> Result<(), GateError> {
    if candidate.disposition == Disposition::Private {
        return Err(GateError::Private);
    }
    if !safe_id(&candidate.id) {
        return Err(GateError::InvalidId);
    }
    if candidate.artifacts.is_empty() {
        return Err(GateError::NoArtifacts);
    }
    for artifact in &candidate.artifacts {
        if !safe_name(&artifact.name)
            || artifact.name == MANIFEST_FILE
            || artifact.name == SIGNATURE_FILE
            || artifact.name == RECORD_FILE
        {
            return Err(GateError::InvalidName);
        }
        if let Some(kind) = embedded_metadata(&artifact.bytes) {
            return Err(GateError::EmbeddedMetadata {
                kind,
                target: format!("`{}`", artifact.name),
            });
        }
    }
    Ok(())
}

pub fn embedded_metadata(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8]) {
        return jpeg_metadata(bytes);
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return png_metadata(bytes);
    }
    if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return webp_metadata(bytes);
    }
    None
}

fn jpeg_metadata(bytes: &[u8]) -> Option<&'static str> {
    match bytes.windows(2).rposition(|w| w == [0xFF, 0xD9]) {
        None => return Some("malformed"),
        Some(end) if bytes[end + 2..].iter().any(|&b| b != 0) => return Some("trailing data"),
        Some(_) => {}
    }
    let mut i = 2;
    while i + 4 <= bytes.len() {
        if bytes[i] != 0xFF {
            return Some("malformed");
        }
        let marker = bytes[i + 1];
        if marker == 0xDA || marker == 0xD9 {
            return None;
        }
        if (0xD0..=0xD7).contains(&marker) || marker == 0x01 || marker == 0xFF {
            i += if marker == 0xFF { 1 } else { 2 };
            continue;
        }
        let len = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
        let Some(payload) = bytes.get(i + 4..i + 2 + len) else {
            return Some("malformed");
        };
        match marker {
            0xE1 if payload.starts_with(b"Exif\0\0") => return Some("exif"),
            0xE1 if payload.starts_with(b"ns.adobe.com/xap") || payload.starts_with(b"http") => {
                return Some("xmp")
            }
            0xED => return Some("iptc"),
            0xFE => return Some("comment"),
            _ => {}
        }
        i += 2 + len;
    }
    Some("malformed")
}

fn png_metadata(bytes: &[u8]) -> Option<&'static str> {
    let mut i = 8;
    while i + 8 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]) as usize;
        match &bytes[i + 4..i + 8] {
            b"eXIf" => return Some("exif"),
            b"tEXt" | b"zTXt" | b"iTXt" => return Some("text"),
            b"tIME" => return Some("timestamp"),
            b"IEND" if i + 12 + len == bytes.len() => return None,
            b"IEND" => return Some("trailing data"),
            _ => {}
        }
        i += 12 + len;
    }
    Some("malformed")
}

fn webp_metadata(bytes: &[u8]) -> Option<&'static str> {
    let size = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    if size + 8 != bytes.len() {
        return Some("trailing data");
    }
    let mut i = 12;
    while i + 8 <= bytes.len() {
        let len =
            u32::from_le_bytes([bytes[i + 4], bytes[i + 5], bytes[i + 6], bytes[i + 7]]) as usize;
        match &bytes[i..i + 4] {
            b"EXIF" => return Some("exif"),
            b"XMP " => return Some("xmp"),
            _ => {}
        }
        i += 8 + len + (len & 1);
    }
    (i != bytes.len()).then_some("malformed")
}

fn build_record(candidate: &Candidate) -> Vec<u8> {
    let blocks = candidate
        .blocks
        .iter()
        .filter(|b| b.approved)
        .map(|b| RecordBlock {
            id: &b.id,
            sha256: block_hash(b),
            texts: &b.texts,
            polygon: &b.polygon,
        })
        .collect();
    let record = Record {
        version: 1,
        id: &candidate.id,
        blocks,
    };
    let mut bytes = serde_json::to_vec_pretty(&record).unwrap_or_default();
    bytes.push(b'\n');
    bytes
}

fn block_hash(block: &Block) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    for text in &block.texts {
        hasher.update((text.len() as u64).to_le_bytes());
        hasher.update(text.as_bytes());
    }
    hex::encode(hasher.finalize())
}

fn scan_outputs(candidate: &Candidate) -> Result<(), GateError> {
    for block in candidate.blocks.iter().filter(|b| b.approved) {
        for text in &block.texts {
            if let Some(kind) = first_hit(text) {
                return Err(GateError::ProtectedPattern {
                    kind: kind.code(),
                    target: format!("approved block `{}`", block.id),
                });
            }
        }
    }
    if let Some(kind) = first_hit(&candidate.title) {
        return Err(GateError::ProtectedPattern {
            kind: kind.code(),
            target: "title".into(),
        });
    }
    let unapproved: Vec<(&Block, Vec<String>)> = candidate
        .blocks
        .iter()
        .filter(|b| !b.approved)
        .map(|b| {
            (
                b,
                b.texts
                    .iter()
                    .map(|t| normalize(t))
                    .filter(|t| t.chars().count() >= 3)
                    .collect(),
            )
        })
        .collect();
    for artifact in &candidate.artifacts {
        let mut targets: Vec<(String, String)> = vec![("file name".into(), artifact.name.clone())];
        for (key, value) in &artifact.metadata {
            targets.push((
                format!("metadata `{key}` of `{}`", artifact.name),
                value.clone(),
            ));
            targets.push((format!("metadata key of `{}`", artifact.name), key.clone()));
        }
        for (idx, layer) in artifact.text_layers.iter().enumerate() {
            targets.push((
                format!("text layer {idx} of `{}`", artifact.name),
                layer.clone(),
            ));
        }
        for (target, text) in targets {
            if let Some(kind) = first_hit(&text) {
                return Err(GateError::ProtectedPattern {
                    kind: kind.code(),
                    target,
                });
            }
            let hay = normalize(&text);
            for (block, needles) in &unapproved {
                if needles.iter().any(|n| hay.contains(n.as_str())) {
                    return Err(GateError::UnapprovedText {
                        block: block.id.clone(),
                        target,
                    });
                }
            }
        }
    }
    Ok(())
}

fn first_hit(text: &str) -> Option<Protected> {
    scan(text).into_iter().next()
}

fn confirm(candidate: &Candidate, confirmation: &Confirmation) -> Result<(), GateError> {
    if confirmation.typed_title.trim() != candidate.title.trim()
        || candidate.title.trim().is_empty()
    {
        return Err(GateError::ConfirmationMismatch);
    }
    if candidate.disposition == Disposition::Public && !confirmation.public_confirmed {
        return Err(GateError::PublicConfirmationMissing);
    }
    Ok(())
}

fn sign(
    candidate: &Candidate,
    record: Vec<u8>,
    out_root: &Path,
    signer: &SigningKey,
    tool_version: &str,
) -> Result<Manifest, GateError> {
    let mut files: Vec<(String, Vec<u8>)> = candidate
        .artifacts
        .iter()
        .map(|a| (a.name.clone(), a.bytes.clone()))
        .collect();
    files.push((RECORD_FILE.to_string(), record));
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let manifest = Manifest {
        version: MANIFEST_VERSION,
        id: candidate.id.clone(),
        title: candidate.title.clone(),
        disposition: candidate.disposition,
        tool_version: tool_version.to_string(),
        key_id: key_id(&signer.verifying_key()),
        files: files.iter().map(|(n, b)| entry_for(n, b)).collect(),
    };
    std::fs::create_dir_all(out_root).map_err(|_| GateError::Write)?;
    write_signed(out_root, &manifest, &files, signer).map_err(|_| GateError::Write)?;
    Ok(manifest)
}
