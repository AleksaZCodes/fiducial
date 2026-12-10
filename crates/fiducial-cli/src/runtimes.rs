//! Runtimes: how a program runs on a target.
//!
//! A runtime is data (`runtimes/<id>.toml`): which target families it supports,
//! and whether it is `std`. Its bring-up for a family — the code that starts the
//! executor and builds the `Board` from a unit's net table — is a template the
//! derived runner is written from. A new chip in a supported family is a target
//! row; a new family is a bring-up.

use std::collections::BTreeMap;

use serde::Deserialize;

const LIBRARY: &[&str] = &[
    include_str!("../runtimes/embassy.toml"),
    include_str!("../runtimes/esp-idf.toml"),
];

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Runtime {
    pub id: String,
    pub description: String,
    pub std: bool,
    /// Target families it runs on.
    pub families: Vec<String>,
}

/// The templates a bring-up is written from.
#[derive(Debug, Clone, Copy)]
pub struct Bringup {
    pub main: &'static str,
    pub board: &'static str,
    /// Further files of the runner, by path from its root: a linker script and the
    /// build script that puts it where the linker looks.
    pub extras: &'static [(&'static str, &'static str)],
}

const BRINGUPS: &[(&str, &str, Bringup)] = &[
    (
        "embassy",
        "esp32",
        Bringup {
            main: include_str!("../runtimes/embassy/esp32/main.rs"),
            board: include_str!("../runtimes/embassy/esp32/board.rs"),
            extras: &[(
                "src/network.rs",
                include_str!("../runtimes/embassy/esp32/network.rs"),
            )],
        },
    ),
    (
        "esp-idf",
        "esp32",
        Bringup {
            main: include_str!("../runtimes/esp-idf/esp32/main.rs"),
            board: include_str!("../runtimes/esp-idf/esp32/board.rs"),
            extras: &[
                (
                    "build.rs",
                    include_str!("../runtimes/esp-idf/esp32/build.rs"),
                ),
                (
                    "sdkconfig.defaults",
                    include_str!("../runtimes/esp-idf/esp32/sdkconfig.defaults"),
                ),
                (
                    "src/network.rs",
                    include_str!("../runtimes/esp-idf/esp32/network.rs"),
                ),
            ],
        },
    ),
    (
        "embassy",
        "stm32",
        Bringup {
            main: include_str!("../runtimes/embassy/stm32/main.rs"),
            board: include_str!("../runtimes/embassy/stm32/board.rs"),
            extras: &[
                (
                    "build.rs",
                    include_str!("../runtimes/embassy/stm32/build.rs"),
                ),
                (
                    "memory.x",
                    include_str!("../runtimes/embassy/stm32/memory.x"),
                ),
            ],
        },
    ),
    (
        "embassy",
        "rp2",
        Bringup {
            main: include_str!("../runtimes/embassy/rp2/main.rs"),
            board: include_str!("../runtimes/embassy/rp2/board.rs"),
            extras: &[
                ("build.rs", include_str!("../runtimes/embassy/rp2/build.rs")),
                ("memory.x", include_str!("../runtimes/embassy/rp2/memory.x")),
            ],
        },
    ),
];

pub fn library() -> BTreeMap<String, Runtime> {
    LIBRARY
        .iter()
        .map(|s| {
            let r: Runtime = toml::from_str(s).expect("a built-in runtime parses");
            (r.id.clone(), r)
        })
        .collect()
}

pub fn bringup(runtime: &str, family: &str) -> Option<Bringup> {
    BRINGUPS
        .iter()
        .find(|(r, f, _)| *r == runtime && *f == family)
        .map(|(_, _, b)| *b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_library_parses_and_every_bringup_belongs_to_a_runtime_that_lists_its_family() {
        let lib = library();
        assert!(lib.contains_key("embassy") && lib.contains_key("esp-idf"));
        for (r, f, _) in BRINGUPS {
            assert!(
                lib.get(*r)
                    .is_some_and(|x| x.families.iter().any(|y| y == f)),
                "bring-up {r}/{f} is for a family the runtime does not list"
            );
        }
    }
}
