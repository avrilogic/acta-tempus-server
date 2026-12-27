//! Rules of what an agent writes and of the reports to the developers
//! (specs/013, 014, 016).

/// A closed set of names as the tables and the JSON have them.
macro_rules! named {
    ($(#[$meta:meta])* pub enum $t:ident { $($(#[$vmeta:meta])* $v:ident = $name:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
        pub enum $t { $($(#[$vmeta])* #[serde(rename = $name)] $v),+ }

        impl $t {
            pub const ALL: &'static [$t] = &[$($t::$v),+];
            pub fn as_str(self) -> &'static str {
                match self { $($t::$v => $name),+ }
            }
            pub fn parse(s: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|v| v.as_str() == s)
            }
        }
    };
}
pub(crate) use named;

pub mod errors;
pub mod overlap;
pub mod postgate;
pub mod program;
pub mod report;
pub mod split;
pub mod text;
pub mod time_input;
pub mod window;

pub use errors::{AgentReason, AgentRuleError};
