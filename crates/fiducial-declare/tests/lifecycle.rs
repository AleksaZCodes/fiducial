use std::fs;
use std::time::Duration;

use fiducial_declare::gate::{declare, Artifact, Block, Candidate, Confirmation};
use fiducial_declare::keys::generate;
use fiducial_declare::leak;
use fiducial_declare::manifest::{public_key_file, verify_dir, Disposition};
use fiducial_declare::repo::{check, RepoCheck};
use fiducial_declare::session::{Session, SessionOptions};

const ORIGINAL: &[u8] = b"ORIGINAL-BYTES-0f81c2d4";
const PRIVATE_TEXT: &str = "Confidential indemnity wording 77aa";
const PUBLIC_TEXT: &str = "Opening hours are nine to five";

#[test]
fn originals_exist_only_inside_the_session_and_nowhere_after() {
    let product = tempfile::tempdir().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let key = generate();
    let declared = product.path().join("declared");
    fs::create_dir_all(product.path().join("declarations")).unwrap();
    fs::write(
        product.path().join("declarations/signing-key.pub.json"),
        serde_json::to_vec(&public_key_file(&key)).unwrap(),
    )
    .unwrap();
    fs::create_dir_all(product.path().join("logs")).unwrap();
    fs::create_dir_all(product.path().join(".cache")).unwrap();
    fs::create_dir_all(product.path().join("dist")).unwrap();

    let session = Session::begin(&SessionOptions {
        root: temp.path().join("sessions"),
        repository: Some(product.path().to_path_buf()),
        timeout: Duration::from_secs(600),
        require_interactive: false,
        allow_build_context: true,
    })
    .unwrap();
    fs::write(session.path("original.pdf").unwrap(), ORIGINAL).unwrap();
    fs::write(session.path("ocr.txt").unwrap(), PRIVATE_TEXT).unwrap();
    fs::write(session.path("page-1.png").unwrap(), ORIGINAL).unwrap();

    let candidate = Candidate {
        id: "notice".into(),
        title: "Notice".into(),
        disposition: Disposition::Public,
        blocks: vec![
            Block {
                id: "b1".into(),
                texts: vec![PUBLIC_TEXT.into()],
                polygon: vec![(0.0, 0.0), (1.0, 1.0)],
                approved: true,
            },
            Block {
                id: "b2".into(),
                texts: vec![PRIVATE_TEXT.into()],
                polygon: vec![(0.0, 2.0), (1.0, 3.0)],
                approved: false,
            },
        ],
        artifacts: vec![Artifact {
            name: "notice.pdf".into(),
            bytes: b"%PDF-1.7 public".to_vec(),
            text_layers: vec![PUBLIC_TEXT.into()],
            metadata: Default::default(),
        }],
    };
    declare(
        &candidate,
        &Confirmation {
            typed_title: "Notice".into(),
            public_confirmed: true,
        },
        &declared,
        &key,
        "t",
    )
    .unwrap();

    let canaries: [&[u8]; 3] = [ORIGINAL, PRIVATE_TEXT.as_bytes(), b"Confidential"];
    let outside = vec![product.path().to_path_buf()];
    assert!(
        leak::scan(&outside, &canaries).is_empty(),
        "nothing private may exist outside the session while it runs"
    );
    let inside = leak::scan(&[session.workspace().to_path_buf()], &canaries);
    assert!(
        !inside.is_empty(),
        "the scanner must see what is inside the session"
    );

    verify_dir(&declared.join("notice"), &public_key_file(&key)).unwrap();
    assert!(check(&RepoCheck::standard(product.path())).is_empty());

    session.finish().unwrap();

    let everywhere = vec![product.path().to_path_buf(), temp.path().to_path_buf()];
    assert!(leak::scan(&everywhere, &canaries).is_empty());
    assert!(!temp.path().join("sessions").exists());
}
