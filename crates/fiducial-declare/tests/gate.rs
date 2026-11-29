use std::collections::BTreeMap;
use std::fs;

use fiducial_declare::gate::{declare, Artifact, Block, Candidate, Confirmation, GateError};
use fiducial_declare::keys::{generate, KeyStore, MemoryKeyStore};
use fiducial_declare::leak;
use fiducial_declare::manifest::{
    public_key_file, verify_dir, Disposition, VerifyError, MANIFEST_FILE, RECORD_FILE,
    SIGNATURE_FILE,
};

const SECRET: &str = "Petrovic Milan private clause";

fn block(id: &str, text: &str, approved: bool) -> Block {
    Block {
        id: id.into(),
        texts: vec![text.into()],
        polygon: vec![(0.0, 0.0), (10.0, 0.0), (10.0, 4.0), (0.0, 4.0)],
        approved,
    }
}

fn candidate(disposition: Disposition) -> Candidate {
    let mut metadata = BTreeMap::new();
    metadata.insert("Title".to_string(), "Public notice".to_string());
    Candidate {
        id: "notice".into(),
        title: "Public notice".into(),
        disposition,
        blocks: vec![
            block("b1", "Opening hours are nine to five", true),
            block("b2", SECRET, false),
        ],
        artifacts: vec![Artifact {
            name: "notice.pdf".into(),
            bytes: b"%PDF-1.7 fake".to_vec(),
            text_layers: vec!["Opening hours are nine to five".into()],
            metadata,
        }],
    }
}

fn confirmed() -> Confirmation {
    Confirmation {
        typed_title: "Public notice".into(),
        public_confirmed: true,
    }
}

#[test]
fn a_clean_document_declares_and_verifies() {
    let out = tempfile::tempdir().unwrap();
    let key = generate();
    let manifest = declare(
        &candidate(Disposition::Public),
        &confirmed(),
        out.path(),
        &key,
        "test",
    )
    .unwrap();
    let dir = out.path().join("notice");
    let verified = verify_dir(&dir, &public_key_file(&key)).unwrap();
    assert_eq!(verified, manifest);
    let record = fs::read_to_string(dir.join(RECORD_FILE)).unwrap();
    assert!(record.contains("Opening hours"));
    assert!(!record.contains(SECRET));
    assert!(leak::scan(&[out.path().to_path_buf()], &[SECRET.as_bytes()]).is_empty());
}

#[test]
fn a_private_document_cannot_be_declared() {
    let out = tempfile::tempdir().unwrap();
    let err = declare(
        &candidate(Disposition::Private),
        &confirmed(),
        out.path(),
        &generate(),
        "test",
    )
    .unwrap_err();
    assert_eq!(err, GateError::Private);
    assert_eq!(fs::read_dir(out.path()).unwrap().count(), 0);
}

#[test]
fn a_protected_pattern_in_any_output_fails() {
    let out = tempfile::tempdir().unwrap();
    let key = generate();

    let mut layer = candidate(Disposition::Public);
    layer.artifacts[0]
        .text_layers
        .push("ID 0101990710006".into());
    let err = declare(&layer, &confirmed(), out.path(), &key, "t").unwrap_err();
    assert!(matches!(
        err,
        GateError::ProtectedPattern { kind: "jmbg", .. }
    ));

    let mut meta = candidate(Disposition::Public);
    meta.artifacts[0]
        .metadata
        .insert("Subject".into(), "Datum rođenja 01.01.1990".into());
    let err = declare(&meta, &confirmed(), out.path(), &key, "t").unwrap_err();
    assert!(matches!(
        err,
        GateError::ProtectedPattern {
            kind: "date-of-birth",
            ..
        }
    ));

    let mut approved = candidate(Disposition::Public);
    approved.blocks[0].texts[0] = "Ulica Kralja Petra 12".into();
    let err = declare(&approved, &confirmed(), out.path(), &key, "t").unwrap_err();
    assert!(matches!(
        err,
        GateError::ProtectedPattern {
            kind: "street-address",
            ..
        }
    ));

    assert_eq!(fs::read_dir(out.path()).unwrap().count(), 0);
}

#[test]
fn a_non_approved_block_cannot_surface_in_an_artifact() {
    let out = tempfile::tempdir().unwrap();
    let mut c = candidate(Disposition::Public);
    c.artifacts[0]
        .text_layers
        .push(format!("  {}  ", SECRET.to_uppercase()));
    let err = declare(&c, &confirmed(), out.path(), &generate(), "t").unwrap_err();
    assert_eq!(
        err,
        GateError::UnapprovedText {
            block: "b2".into(),
            target: "text layer 1 of `notice.pdf`".into()
        }
    );
    let shown = err.to_string();
    assert!(!shown.to_lowercase().contains("petrovic"));

    let mut meta = candidate(Disposition::Public);
    meta.artifacts[0]
        .metadata
        .insert("Keywords".into(), SECRET.into());
    assert!(matches!(
        declare(&meta, &confirmed(), out.path(), &generate(), "t").unwrap_err(),
        GateError::UnapprovedText { .. }
    ));
}

#[test]
fn confirmation_is_required() {
    let out = tempfile::tempdir().unwrap();
    let key = generate();
    let wrong = Confirmation {
        typed_title: "public notice".into(),
        public_confirmed: true,
    };
    assert_eq!(
        declare(
            &candidate(Disposition::Public),
            &wrong,
            out.path(),
            &key,
            "t"
        )
        .unwrap_err(),
        GateError::ConfirmationMismatch
    );
    assert_eq!(
        declare(
            &candidate(Disposition::Public),
            &Confirmation::default(),
            out.path(),
            &key,
            "t"
        )
        .unwrap_err(),
        GateError::ConfirmationMismatch
    );
    let first_only = Confirmation {
        typed_title: "Public notice".into(),
        public_confirmed: false,
    };
    assert_eq!(
        declare(
            &candidate(Disposition::Public),
            &first_only,
            out.path(),
            &key,
            "t"
        )
        .unwrap_err(),
        GateError::PublicConfirmationMissing
    );
    assert!(declare(
        &candidate(Disposition::Preview),
        &first_only,
        out.path(),
        &key,
        "t"
    )
    .is_ok());
}

#[test]
fn unsafe_names_and_ids_are_refused() {
    let out = tempfile::tempdir().unwrap();
    let key = generate();
    let mut c = candidate(Disposition::Public);
    c.artifacts[0].name = "../escape.pdf".into();
    assert_eq!(
        declare(&c, &confirmed(), out.path(), &key, "t").unwrap_err(),
        GateError::InvalidName
    );
    let mut c = candidate(Disposition::Public);
    c.artifacts[0].name = RECORD_FILE.into();
    assert_eq!(
        declare(&c, &confirmed(), out.path(), &key, "t").unwrap_err(),
        GateError::InvalidName
    );
    let mut c = candidate(Disposition::Public);
    c.id = "../up".into();
    assert_eq!(
        declare(&c, &confirmed(), out.path(), &key, "t").unwrap_err(),
        GateError::InvalidId
    );
}

#[test]
fn tampering_and_foreign_keys_fail_verification() {
    let out = tempfile::tempdir().unwrap();
    let key = generate();
    declare(
        &candidate(Disposition::Public),
        &confirmed(),
        out.path(),
        &key,
        "t",
    )
    .unwrap();
    let dir = out.path().join("notice");
    let public = public_key_file(&key);
    assert!(verify_dir(&dir, &public).is_ok());

    let other = public_key_file(&generate());
    assert!(verify_dir(&dir, &other).is_err());

    let artifact = dir.join("notice.pdf");
    let original = fs::read(&artifact).unwrap();
    fs::write(&artifact, b"%PDF-1.7 swapped").unwrap();
    assert_eq!(
        verify_dir(&dir, &public).unwrap_err(),
        VerifyError::HashMismatch("notice.pdf".into())
    );
    fs::write(&artifact, &original).unwrap();

    fs::write(dir.join("extra.png"), b"x").unwrap();
    assert_eq!(
        verify_dir(&dir, &public).unwrap_err(),
        VerifyError::Unlisted("extra.png".into())
    );
    fs::remove_file(dir.join("extra.png")).unwrap();

    #[cfg(unix)]
    {
        let outside = out.path().join("outside.pdf");
        fs::write(&outside, &original).unwrap();
        fs::remove_file(&artifact).unwrap();
        std::os::unix::fs::symlink(&outside, &artifact).unwrap();
        assert_eq!(
            verify_dir(&dir, &public).unwrap_err(),
            VerifyError::UnsafeName
        );
        fs::remove_file(&artifact).unwrap();
        fs::write(&artifact, &original).unwrap();
    }

    let manifest = fs::read_to_string(dir.join(MANIFEST_FILE)).unwrap();
    fs::write(
        dir.join(MANIFEST_FILE),
        manifest.replace("Public notice", "Other"),
    )
    .unwrap();
    assert_eq!(
        verify_dir(&dir, &public).unwrap_err(),
        VerifyError::SignatureInvalid
    );
    fs::write(dir.join(MANIFEST_FILE), &manifest).unwrap();

    fs::remove_file(dir.join(SIGNATURE_FILE)).unwrap();
    assert_eq!(
        verify_dir(&dir, &public).unwrap_err(),
        VerifyError::SignatureMissing
    );
}

#[test]
fn a_moved_declaration_does_not_verify() {
    let out = tempfile::tempdir().unwrap();
    let key = generate();
    declare(
        &candidate(Disposition::Public),
        &confirmed(),
        out.path(),
        &key,
        "t",
    )
    .unwrap();
    fs::rename(out.path().join("notice"), out.path().join("renamed")).unwrap();
    assert_eq!(
        verify_dir(&out.path().join("renamed"), &public_key_file(&key)).unwrap_err(),
        VerifyError::IdMismatch
    );
}

#[test]
fn the_memory_key_store_round_trips() {
    let store = MemoryKeyStore::default();
    assert!(store.load().unwrap().is_none());
    let key = generate();
    store.store(&key).unwrap();
    assert_eq!(store.load().unwrap().unwrap().to_bytes(), key.to_bytes());
}

fn jpeg_with(marker: u8, payload: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xD8, 0xFF, marker];
    bytes.extend_from_slice(&((payload.len() as u16 + 2).to_be_bytes()));
    bytes.extend_from_slice(payload);
    bytes.extend_from_slice(&[0xFF, 0xDA, 0, 2, 0xFF, 0xD9]);
    bytes
}

fn png_with(chunk: &[u8; 4]) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, body) in [
        (b"IHDR", vec![0u8; 13]),
        (chunk, b"k\0v".to_vec()),
        (b"IEND", vec![]),
    ] {
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(kind);
        bytes.extend_from_slice(&body);
        bytes.extend_from_slice(&[0, 0, 0, 0]);
    }
    bytes
}

#[test]
fn embedded_metadata_in_pictures_fails_the_gate() {
    use fiducial_declare::gate::embedded_metadata;
    assert_eq!(
        embedded_metadata(&jpeg_with(0xE1, b"Exif\0\0II*\0")),
        Some("exif")
    );
    assert_eq!(
        embedded_metadata(&jpeg_with(0xE1, b"ns.adobe.com/xap/1.0/\0x")),
        Some("xmp")
    );
    assert_eq!(embedded_metadata(&jpeg_with(0xE0, b"JFIF\0")), None);
    assert_eq!(embedded_metadata(&png_with(b"eXIf")), Some("exif"));
    assert_eq!(embedded_metadata(&png_with(b"tEXt")), Some("text"));
    assert_eq!(embedded_metadata(&png_with(b"pHYs")), None);

    let mut padded = png_with(b"pHYs");
    padded.extend_from_slice(b"hidden original");
    assert_eq!(embedded_metadata(&padded), Some("trailing data"));
    let mut padded = jpeg_with(0xE0, b"JFIF\0");
    padded.extend_from_slice(b"hidden original");
    assert_eq!(embedded_metadata(&padded), Some("trailing data"));
    let mut truncated = png_with(b"pHYs");
    truncated.truncate(truncated.len() - 12);
    assert_eq!(embedded_metadata(&truncated), Some("malformed"));
    assert_eq!(
        embedded_metadata(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0xFF, 0xD9]),
        Some("malformed")
    );

    let out = tempfile::tempdir().unwrap();
    let mut c = candidate(Disposition::Public);
    c.artifacts[0].name = "photo.jpg".into();
    c.artifacts[0].bytes = jpeg_with(0xE1, b"Exif\0\0II*\0");
    assert!(matches!(
        declare(&c, &confirmed(), out.path(), &generate(), "t").unwrap_err(),
        GateError::EmbeddedMetadata { kind: "exif", .. }
    ));
    c.artifacts[0].bytes = jpeg_with(0xE0, b"JFIF\0");
    assert!(declare(&c, &confirmed(), out.path(), &generate(), "t").is_ok());
}
