use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use ed25519_dalek::SigningKey;
use fiducial_declare::gate::{declare, Artifact, Candidate, Confirmation};
use fiducial_declare::manifest::{public_key_file, Disposition};

fn artifact(name: &str, bytes: &[u8]) -> Artifact {
    Artifact {
        name: name.into(),
        bytes: bytes.to_vec(),
        text_layers: Vec::new(),
        metadata: BTreeMap::new(),
    }
}

fn main() {
    let out = PathBuf::from(std::env::args().nth(1).expect("output directory"));
    let declared = out.join("declared");
    fs::create_dir_all(&declared).unwrap();
    let key = SigningKey::from_bytes(&[7u8; 32]);
    fs::write(
        out.join("signing-key.pub.json"),
        serde_json::to_vec_pretty(&public_key_file(&key)).unwrap(),
    )
    .unwrap();

    let hero = br#"{"id":"hero","kind":"image","status":"published","visibility":"public","description":"A fiducial marker","language":"en","variants":[{"file":"hero.webp","format":"webp","width":8,"height":6},{"file":"hero.png","format":"png","width":8,"height":6}]}"#;
    let terms = br#"{"id":"terms","kind":"document","status":"published","visibility":"public","title":"Terms","description":"The terms","language":"en","tags":["legal"],"variants":[{"file":"terms.pdf","format":"pdf","bytes":9,"pages":1}]}"#;

    for (id, title, descriptor, files) in [
        (
            "hero",
            "Hero",
            &hero[..],
            vec![("hero.webp", &b"webp"[..]), ("hero.png", &b"png"[..])],
        ),
        (
            "terms",
            "Terms",
            &terms[..],
            vec![("terms.pdf", &b"%PDF-1.7 x"[..])],
        ),
    ] {
        let mut artifacts = vec![artifact("asset.json", descriptor)];
        artifacts.extend(files.into_iter().map(|(n, b)| artifact(n, b)));
        let candidate = Candidate {
            id: id.into(),
            title: title.into(),
            disposition: Disposition::Public,
            blocks: Vec::new(),
            artifacts,
        };
        declare(
            &candidate,
            &Confirmation {
                typed_title: title.into(),
                public_confirmed: true,
            },
            &declared,
            &key,
            "fixture",
        )
        .unwrap();
    }
}
