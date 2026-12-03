//! Identifiers of the objects a Coverage_Report refers to (Requirement 16.9).
//!
//! Each identifier is a string that the producer derives deterministically
//! from the input (source paths, spans, Verus's own ids), never from time,
//! memory addresses or iteration order of hashed collections, so that two runs
//! over the same input produce the same identifiers (Requirement 19.5).
//! Identifiers order by byte value, which is the tie-break of Requirement 8.2.

use serde::{Deserialize, Serialize};
use std::fmt;

macro_rules! string_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl $name {
            /// Wraps an identifier string. The string must be non-empty.
            ///
            /// # Panics
            /// If `id` is empty: an empty identifier is a producer bug.
            pub fn new(id: impl Into<String>) -> Self {
                let id = id.into();
                assert!(!id.is_empty(), concat!(stringify!($name), " must not be empty"));
                Self(id)
            }

            /// The identifier text.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = String;
            fn try_from(id: String) -> Result<Self, Self::Error> {
                if id.is_empty() {
                    Err(concat!(stringify!($name), " must not be empty").to_owned())
                } else {
                    Ok(Self(id))
                }
            }
        }

        impl From<$name> for String {
            fn from(id: $name) -> String {
                id.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

string_id!(
    /// A function of the Target_Crate.
    FunctionId
);
string_id!(
    /// A Source_Element.
    ElementId
);
string_id!(
    /// A Proof_Obligation.
    ObligationId
);
string_id!(
    /// A Check_Record.
    CheckId
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_order_by_byte_value() {
        // 'B' (0x42) sorts before 'a' (0x61): byte order, not case-insensitive order.
        assert!(ElementId::new("B") < ElementId::new("a"));
        assert!(ElementId::new("e10") < ElementId::new("e9"));
    }

    #[test]
    fn ids_serialize_as_plain_strings() {
        let id = CheckId::new("chk-1");
        assert_eq!(serde_json::to_string(&id).unwrap(), "\"chk-1\"");
        let back: CheckId = serde_json::from_str("\"chk-1\"").unwrap();
        assert_eq!(back, id);
    }

    #[test]
    fn empty_id_is_rejected_when_parsed() {
        assert!(serde_json::from_str::<ElementId>("\"\"").is_err());
    }

    #[test]
    #[should_panic]
    fn empty_id_is_rejected() {
        let _ = FunctionId::new("");
    }
}
