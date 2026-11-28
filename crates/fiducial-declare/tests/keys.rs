use std::cell::RefCell;

use ed25519_dalek::SigningKey;
use fiducial_declare::keys::{
    generate, CommandOutput, CommandRunner, KeyError, KeyStore, KeychainKeyStore, Platform,
};

type Call = (String, Vec<String>, Option<Vec<u8>>);

#[derive(Default)]
struct Fake {
    calls: RefCell<Vec<Call>>,
    reply: RefCell<Option<Vec<u8>>>,
}

impl CommandRunner for &Fake {
    fn run(
        &self,
        program: &str,
        args: &[String],
        stdin: Option<&[u8]>,
    ) -> Result<CommandOutput, KeyError> {
        self.calls
            .borrow_mut()
            .push((program.into(), args.to_vec(), stdin.map(|s| s.to_vec())));
        let reply = self.reply.borrow().clone();
        Ok(CommandOutput {
            success: true,
            stdout: reply.unwrap_or_default(),
        })
    }
}

fn secret_of(key: &SigningKey) -> String {
    hex::encode(key.to_bytes())
}

#[test]
fn linux_passes_the_secret_on_stdin_only() {
    let fake = Fake::default();
    let store = KeychainKeyStore::new(&fake, Platform::Linux, "owner");
    let key = generate();
    store.store(&key).unwrap();
    let calls = fake.calls.borrow();
    assert_eq!(calls[0].0, "secret-tool");
    assert!(calls[0].1.iter().all(|a| !a.contains(&secret_of(&key))));
    assert_eq!(calls[0].2.as_deref(), Some(secret_of(&key).as_bytes()));
}

#[test]
fn macos_passes_the_secret_on_stdin_only() {
    let fake = Fake::default();
    let store = KeychainKeyStore::new(&fake, Platform::MacOs, "owner");
    let key = generate();
    store.store(&key).unwrap();
    let calls = fake.calls.borrow();
    assert_eq!(calls[0].0, "security");
    assert_eq!(calls[0].1, vec!["-i".to_string()]);
    let stdin = String::from_utf8(calls[0].2.clone().unwrap()).unwrap();
    assert!(stdin.contains(&secret_of(&key)));
    assert!(stdin.starts_with("add-generic-password"));
}

#[test]
fn load_round_trips_through_the_tool_output() {
    let fake = Fake::default();
    let key = generate();
    *fake.reply.borrow_mut() = Some(format!("{}\n", secret_of(&key)).into_bytes());
    let store = KeychainKeyStore::new(&fake, Platform::Linux, "owner");
    assert_eq!(store.load().unwrap().unwrap().to_bytes(), key.to_bytes());
    *fake.reply.borrow_mut() = Some(b"not hex\n".to_vec());
    assert!(matches!(store.load(), Err(KeyError::Corrupt)));
    *fake.reply.borrow_mut() = Some(Vec::new());
    assert!(store.load().unwrap().is_none());
}

#[test]
fn an_unsupported_platform_refuses_rather_than_falling_back_to_a_file() {
    let fake = Fake::default();
    let store = KeychainKeyStore::new(&fake, Platform::Other, "owner");
    assert!(matches!(store.load(), Err(KeyError::Unsupported)));
    assert!(matches!(
        store.store(&generate()),
        Err(KeyError::Unsupported)
    ));
    assert!(fake.calls.borrow().is_empty());
}
