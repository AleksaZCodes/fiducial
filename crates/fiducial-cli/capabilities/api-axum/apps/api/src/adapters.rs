//! The adapters this service uses, built from the environment.
//!
//! The self-hosted deploy target writes these variables from `[adapters]` and
//! `[ai]` in `fiducial.toml`; nothing here names a vendor by hand. A variable
//! that is absent means that contract is `none`.

#[cfg(feature = "ollama")]
use fiducial_adapters::ollama::OllamaAi;
#[cfg(feature = "sqlite")]
use fiducial_adapters::sqlite::SqliteDatabase;

#[derive(Default)]
pub struct Adapters {
    #[cfg(feature = "sqlite")]
    pub database: Option<SqliteDatabase>,
    #[cfg(feature = "ollama")]
    pub ai: Option<OllamaAi>,
}

impl Adapters {
    pub async fn from_env(env: &dyn Fn(&str) -> Option<String>) -> Result<Self, String> {
        let mut a = Adapters::default();
        if let Some(path) = env("DATABASE_PATH") {
            #[cfg(feature = "sqlite")]
            {
                a.database = Some(SqliteDatabase::open(&path).await.map_err(|e| e.to_string())?);
            }
            #[cfg(not(feature = "sqlite"))]
            return Err(format!(
                "DATABASE_PATH={path}: database = \"sqlite\" is selected, but this build \
                 has the `sqlite` feature off"
            ));
        }
        if let Some(url) = env("AI_BASE_URL") {
            let model = env("AI_MODEL").unwrap_or_default();
            #[cfg(feature = "ollama")]
            {
                a.ai = Some(OllamaAi::new(&url, &model).map_err(|e| e.to_string())?);
            }
            #[cfg(not(feature = "ollama"))]
            return Err(format!(
                "AI_BASE_URL={url} (model `{model}`): ai = \"ollama\" is selected, but this \
                 build has the `ollama` feature off"
            ));
        }
        Ok(a)
    }
}
