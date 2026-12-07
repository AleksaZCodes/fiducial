//! Conformance vectors for the public-read policy (`[access] public_read`).
//!
//! `authorize()` exists twice, Rust here and TypeScript in
//! `@fiducial/identity`, and both replay `docs/identity/access-vectors.json`.
//! Same mechanism as `vectors.rs`; regenerate after an intentional change:
//!
//! ```sh
//! FIDUCIAL_WRITE_VECTORS=1 cargo test -p fiducial-identity --test access_vectors
//! ```

use fiducial_identity::{
    authorize, explain, AccessPolicy, Action, DeviceId, Grant, Principal, Reason, Resource, Role,
    ServiceId, UserId,
};

const VECTORS_PATH: &str = "../../docs/identity/access-vectors.json";
const PUBLIC: &str = "status_board";
const PRIVATE: &str = "device_settings";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn principal_json(p: &Principal) -> serde_json::Value {
    match p {
        Principal::Anonymous => serde_json::json!({ "kind": "anonymous" }),
        Principal::User(u) => serde_json::json!({ "kind": "user", "id": hex(u.as_bytes()) }),
        Principal::Device(d) => serde_json::json!({ "kind": "device", "id": hex(d.as_bytes()) }),
        Principal::Service(s) => serde_json::json!({ "kind": "service", "id": hex(s.as_bytes()) }),
    }
}

fn reason_name(r: Reason) -> &'static str {
    match r {
        Reason::Granted => "granted",
        Reason::DeviceReadingItself => "device_reading_itself",
        Reason::NotIdentified => "not_identified",
        Reason::NoGrant => "no_grant",
        Reason::RoleTooWeak => "role_too_weak",
        Reason::Expired => "expired",
        Reason::NoClock => "no_clock",
        Reason::DelegatorLacksAuthority => "delegator_lacks_authority",
        Reason::DelegationTooDeep => "delegation_too_deep",
        Reason::PublicRead => "public_read",
        Reason::AnonymousWrite => "anonymous_write",
    }
}

fn action_name(a: Action) -> &'static str {
    match a {
        Action::Read => "read",
        Action::Write => "write",
        Action::Admin => "admin",
    }
}

fn render() -> String {
    let alice = Principal::User(UserId::new([0x0a; 16]));
    let dev = Principal::Device(DeviceId::new([0xda; 8]));
    let svc = Principal::Service(ServiceId::new([0x5c; 8]));
    let zero = Principal::Device(DeviceId::ZERO);
    let target = Resource::Device(DeviceId::new([0xda; 8]));
    // Alice holds a Viewer grant: she can read the target and nothing more,
    // so a public listing must never be what lets her write.
    let grants = [Grant::new(alice, target, Role::Viewer)];
    let policy = AccessPolicy {
        public_read: &[PUBLIC],
    };

    let mut probes = Vec::new();
    for p in [Principal::Anonymous, zero, alice, dev, svc] {
        for name in [PUBLIC, PRIVATE] {
            for a in [Action::Read, Action::Write, Action::Admin] {
                let d = authorize(&policy, name, &p, a, &target, &grants, None);
                // The invariant the policy exists to preserve: it is purely
                // additive on top of `explain`, and only ever for reads.
                if d.reason != Reason::PublicRead && d.reason != Reason::AnonymousWrite {
                    assert_eq!(d, explain(&p, a, &target, &grants, None));
                }
                if d.allowed && d.reason == Reason::PublicRead {
                    assert_eq!(a, Action::Read, "public never reaches past read");
                }
                probes.push(serde_json::json!({
                    "principal": principal_json(&p),
                    "name": name,
                    "action": action_name(a),
                    "allowed": d.allowed,
                    "reason": reason_name(d.reason),
                }));
            }
        }
    }

    let doc = serde_json::json!({
        "note": "Generated from crates/fiducial-identity. Do not edit by hand — \
                 run FIDUCIAL_WRITE_VECTORS=1 cargo test -p fiducial-identity --test access_vectors",
        "public_read": [PUBLIC],
        "resource": { "kind": "device", "id": hex(&[0xda; 8]) },
        "grants": [{
            "principal": principal_json(&alice),
            "resource": { "kind": "device", "id": hex(&[0xda; 8]) },
            "role": "viewer",
            "expires_at": null,
            "delegated_by": null,
        }],
        "rules": [
            "an unidentified principal is refused any action that is not a read, whatever is listed",
            "an unidentified principal may read exactly the names listed in public_read",
            "an identified principal is decided by explain(); a listed name only rescues a denied read",
            "a listing never widens write or admin, for anyone",
        ],
        "probes": probes,
    });
    let mut s = serde_json::to_string_pretty(&doc).expect("serializing access vectors");
    s.push('\n');
    s
}

#[test]
fn access_vectors_are_fresh() {
    let rendered = render();
    if std::env::var("FIDUCIAL_WRITE_VECTORS").is_ok() {
        std::fs::write(VECTORS_PATH, &rendered).expect("writing access vectors");
        return;
    }
    let committed = std::fs::read_to_string(VECTORS_PATH).unwrap_or_else(|e| {
        panic!(
            "reading {VECTORS_PATH}: {e}\n\nGenerate it with:\n  \
             FIDUCIAL_WRITE_VECTORS=1 cargo test -p fiducial-identity --test access_vectors"
        )
    });
    assert_eq!(
        committed, rendered,
        "\ndocs/identity/access-vectors.json is stale — the public-read rule changed \
         without regenerating it. Run:\n  \
         FIDUCIAL_WRITE_VECTORS=1 cargo test -p fiducial-identity --test access_vectors\n"
    );
}

#[test]
fn the_vectors_discriminate() {
    let rendered = render();
    let doc: serde_json::Value = serde_json::from_str(&rendered).unwrap();
    let probes = doc["probes"].as_array().unwrap();
    let reasons = |r: &str| probes.iter().filter(|p| p["reason"] == r).count();
    assert!(reasons("public_read") > 0, "some read is rescued");
    assert!(
        reasons("anonymous_write") > 0,
        "some anonymous write is refused"
    );
    assert!(
        reasons("not_identified") > 0,
        "unlisted anonymous read is refused"
    );
    assert!(probes.iter().any(|p| p["allowed"] == true));
    assert!(probes.iter().any(|p| p["allowed"] == false));
}
