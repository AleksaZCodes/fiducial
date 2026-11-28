use std::fs;
use std::path::Path;

const FORBIDDEN_SOURCE: &[&str] = &[
    "std::net",
    "TcpStream",
    "TcpListener",
    "UdpSocket",
    "reqwest",
    "hyper",
    "ureq",
    "isahc",
    "curl",
    "wget",
    "tokio::net",
    "async_std::net",
    "socket2",
    "http://",
    "https://",
];

const FORBIDDEN_DEPENDENCIES: &[&str] = &[
    "reqwest",
    "hyper",
    "ureq",
    "isahc",
    "surf",
    "attohttpc",
    "tokio",
    "async-std",
    "socket2",
    "rustls",
    "native-tls",
    "openssl",
    "keyring",
];

fn sources(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn the_source_makes_no_network_calls() {
    let mut files = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    assert!(!files.is_empty());
    for file in files {
        let text = fs::read_to_string(&file).unwrap();
        for token in FORBIDDEN_SOURCE {
            assert!(
                !text.contains(token),
                "{} mentions `{token}`: the workbench makes no outbound calls",
                file.display()
            );
        }
    }
}

#[test]
fn no_dependency_can_reach_the_network() {
    let manifest =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
    for name in FORBIDDEN_DEPENDENCIES {
        assert!(
            !manifest
                .lines()
                .any(|l| l.trim_start().starts_with(&format!("{name} "))
                    || l.trim_start().starts_with(&format!("{name}="))),
            "dependency `{name}` can reach the network"
        );
    }
}
