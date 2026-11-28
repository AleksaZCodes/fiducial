use std::io::{self, Write};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use ed25519_dalek::SigningKey;
use rand_core::OsRng;

pub const SERVICE: &str = "fiducial-declaration";

#[derive(Debug, thiserror::Error)]
pub enum KeyError {
    #[error("no key store is available on this platform")]
    Unsupported,
    #[error("the key store tool is not installed: {0}")]
    ToolMissing(String),
    #[error("the key store refused the request")]
    Refused,
    #[error("the stored key is unreadable")]
    Corrupt,
    #[error("io: {0}")]
    Io(#[from] io::Error),
}

pub trait KeyStore {
    fn load(&self) -> Result<Option<SigningKey>, KeyError>;
    fn store(&self, key: &SigningKey) -> Result<(), KeyError>;
}

pub fn generate() -> SigningKey {
    SigningKey::generate(&mut OsRng)
}

#[derive(Default)]
pub struct MemoryKeyStore {
    slot: Mutex<Option<[u8; 32]>>,
}

impl KeyStore for MemoryKeyStore {
    fn load(&self) -> Result<Option<SigningKey>, KeyError> {
        let slot = self.slot.lock().map_err(|_| KeyError::Refused)?;
        Ok(slot.as_ref().map(SigningKey::from_bytes))
    }

    fn store(&self, key: &SigningKey) -> Result<(), KeyError> {
        let mut slot = self.slot.lock().map_err(|_| KeyError::Refused)?;
        *slot = Some(key.to_bytes());
        Ok(())
    }
}

pub struct CommandOutput {
    pub success: bool,
    pub stdout: Vec<u8>,
}

pub trait CommandRunner {
    fn run(
        &self,
        program: &str,
        args: &[String],
        stdin: Option<&[u8]>,
    ) -> Result<CommandOutput, KeyError>;
}

pub struct SystemRunner;

impl CommandRunner for SystemRunner {
    fn run(
        &self,
        program: &str,
        args: &[String],
        stdin: Option<&[u8]>,
    ) -> Result<CommandOutput, KeyError> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(if stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| match e.kind() {
                io::ErrorKind::NotFound => KeyError::ToolMissing(program.to_string()),
                _ => KeyError::Io(e),
            })?;
        if let (Some(data), Some(mut pipe)) = (stdin, child.stdin.take()) {
            pipe.write_all(data)?;
        }
        let out = child.wait_with_output()?;
        Ok(CommandOutput {
            success: out.status.success(),
            stdout: out.stdout,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Linux,
    MacOs,
    Other,
}

impl Platform {
    pub fn current() -> Platform {
        if cfg!(target_os = "linux") {
            Platform::Linux
        } else if cfg!(target_os = "macos") {
            Platform::MacOs
        } else {
            Platform::Other
        }
    }
}

pub struct KeychainKeyStore<R: CommandRunner> {
    runner: R,
    platform: Platform,
    account: String,
}

impl KeychainKeyStore<SystemRunner> {
    pub fn system(account: &str) -> Self {
        Self::new(SystemRunner, Platform::current(), account)
    }
}

impl<R: CommandRunner> KeychainKeyStore<R> {
    pub fn new(runner: R, platform: Platform, account: &str) -> Self {
        Self {
            runner,
            platform,
            account: account.to_string(),
        }
    }
}

fn quote(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

impl<R: CommandRunner> KeyStore for KeychainKeyStore<R> {
    fn load(&self) -> Result<Option<SigningKey>, KeyError> {
        let out = match self.platform {
            Platform::Linux => self.runner.run(
                "secret-tool",
                &[
                    "lookup".into(),
                    "service".into(),
                    SERVICE.into(),
                    "account".into(),
                    self.account.clone(),
                ],
                None,
            )?,
            Platform::MacOs => self.runner.run(
                "security",
                &[
                    "find-generic-password".into(),
                    "-s".into(),
                    SERVICE.into(),
                    "-a".into(),
                    self.account.clone(),
                    "-w".into(),
                ],
                None,
            )?,
            Platform::Other => return Err(KeyError::Unsupported),
        };
        if !out.success || out.stdout.iter().all(|b| b.is_ascii_whitespace()) {
            return Ok(None);
        }
        let text = String::from_utf8(out.stdout).map_err(|_| KeyError::Corrupt)?;
        let raw = hex::decode(text.trim()).map_err(|_| KeyError::Corrupt)?;
        let seed: [u8; 32] = raw.try_into().map_err(|_| KeyError::Corrupt)?;
        Ok(Some(SigningKey::from_bytes(&seed)))
    }

    fn store(&self, key: &SigningKey) -> Result<(), KeyError> {
        let secret = hex::encode(key.to_bytes());
        let out = match self.platform {
            Platform::Linux => self.runner.run(
                "secret-tool",
                &[
                    "store".into(),
                    "--label=Fiducial declaration key".into(),
                    "service".into(),
                    SERVICE.into(),
                    "account".into(),
                    self.account.clone(),
                ],
                Some(secret.as_bytes()),
            )?,
            Platform::MacOs => {
                let line = format!(
                    "add-generic-password -U -s {} -a {} -w {}\n",
                    quote(SERVICE),
                    quote(&self.account),
                    quote(&secret)
                );
                self.runner
                    .run("security", &["-i".into()], Some(line.as_bytes()))?
            }
            Platform::Other => return Err(KeyError::Unsupported),
        };
        if out.success {
            Ok(())
        } else {
            Err(KeyError::Refused)
        }
    }
}

pub fn account_for(repo: &std::path::Path) -> String {
    use sha2::{Digest, Sha256};
    let real = std::fs::canonicalize(repo).unwrap_or_else(|_| repo.to_path_buf());
    hex::encode(&Sha256::digest(real.to_string_lossy().as_bytes())[..8])
}
