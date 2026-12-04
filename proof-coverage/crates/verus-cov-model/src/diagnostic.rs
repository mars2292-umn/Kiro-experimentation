//! Diagnostics: the non-fatal messages of a Coverage_Report (task 4.5;
//! Requirements 16.6, 20.3, 20.4).

use crate::source::TrustNoteKind;
use crate::span::{SourceSpan, cmp_spans_nulls_last};
use serde::{Deserialize, Serialize};

/// The closed list of Diagnostic kinds (Requirement 20.3). The JSON Schema
/// document of each Schema_Version lists the same values (task 17.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticKind {
    /// A construct that Verus_Cov cannot classify, label or analyze: an
    /// unknown Verus attribute (3.12), a construct the Trust_Mapper could not
    /// inspect (3.14), a Hypothesis the Labeler could not guard (5.6), a goal
    /// that matches no Obligation_Kind or more than one (6.5), and a construct
    /// with no per-obligation Checks (11.7).
    UnsupportedFeature,
    /// A function whose specifications Verus replaces by a spec function,
    /// without checking that the two agree (3.16).
    SpecAlias,
    /// The trait method declaration of an exec function without an ensures
    /// clause could not be located (4.4).
    TraitDeclarationNotLocated,
    /// A Source_Element or Goal_Element with no span and no macro invocation
    /// site in a Source_File (17.6).
    UnmappedElement,
    /// A span discarded because its file cannot be read or its line or column
    /// is out of range (17.9).
    DiscardedSpan,
    /// The query of a Precondition_Check could not be built (14.6).
    PreconditionCheckNotPossible,
    /// The body-independence check of a postcondition was not possible
    /// (15.5, 15.6).
    BodyIndependenceCheckNotPossible,
}

impl DiagnosticKind {
    /// Every kind, in the order the Target_Crate Rollup lists their counts
    /// (Requirement 20.4).
    pub const ALL: [DiagnosticKind; 7] = [
        DiagnosticKind::UnsupportedFeature,
        DiagnosticKind::SpecAlias,
        DiagnosticKind::TraitDeclarationNotLocated,
        DiagnosticKind::UnmappedElement,
        DiagnosticKind::DiscardedSpan,
        DiagnosticKind::PreconditionCheckNotPossible,
        DiagnosticKind::BodyIndependenceCheckNotPossible,
    ];
}

impl From<TrustNoteKind> for DiagnosticKind {
    fn from(k: TrustNoteKind) -> Self {
        match k {
            TrustNoteKind::UnsupportedFeature => DiagnosticKind::UnsupportedFeature,
            TrustNoteKind::SpecAlias => DiagnosticKind::SpecAlias,
            TrustNoteKind::TraitDeclarationNotLocated => DiagnosticKind::TraitDeclarationNotLocated,
        }
    }
}

/// One Diagnostic (Requirement 20.3): a kind, a non-empty message, and the
/// Source_Span of its cause, which is null exactly when the cause has none
/// (Requirement 16.14).
///
/// [`Diagnostic::new`] and deserialization refuse an empty message.
///
/// The order is the report's sort key for Diagnostics: span with null spans
/// last, then kind in declaration order, then message by byte value.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "DiagnosticWire")]
pub struct Diagnostic {
    kind: DiagnosticKind,
    message: String,
    span: Option<SourceSpan>,
}

impl Diagnostic {
    /// A Diagnostic, or `None` if `message` is empty.
    pub fn new(
        kind: DiagnosticKind,
        message: impl Into<String>,
        span: Option<SourceSpan>,
    ) -> Option<Self> {
        let message = message.into();
        (!message.is_empty()).then_some(Self {
            kind,
            message,
            span,
        })
    }

    pub fn kind(&self) -> DiagnosticKind {
        self.kind
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn span(&self) -> Option<&SourceSpan> {
        self.span.as_ref()
    }
}

impl Ord for Diagnostic {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        cmp_spans_nulls_last(self.span.as_ref(), other.span.as_ref())
            .then(self.kind.cmp(&other.kind))
            .then_with(|| self.message.as_bytes().cmp(other.message.as_bytes()))
    }
}

impl PartialOrd for Diagnostic {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DiagnosticWire {
    kind: DiagnosticKind,
    message: String,
    span: Option<SourceSpan>,
}

impl TryFrom<DiagnosticWire> for Diagnostic {
    type Error = &'static str;

    fn try_from(w: DiagnosticWire) -> Result<Self, Self::Error> {
        Diagnostic::new(w.kind, w.message, w.span).ok_or("a Diagnostic message must not be empty")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_serialize_snake_case_and_all_is_complete() {
        let names: Vec<String> = DiagnosticKind::ALL
            .iter()
            .map(|k| serde_json::to_string(k).unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "\"unsupported_feature\"",
                "\"spec_alias\"",
                "\"trait_declaration_not_located\"",
                "\"unmapped_element\"",
                "\"discarded_span\"",
                "\"precondition_check_not_possible\"",
                "\"body_independence_check_not_possible\"",
            ]
        );
        // A match without a wildcard: a new kind must be added to ALL.
        for k in DiagnosticKind::ALL {
            match k {
                DiagnosticKind::UnsupportedFeature
                | DiagnosticKind::SpecAlias
                | DiagnosticKind::TraitDeclarationNotLocated
                | DiagnosticKind::UnmappedElement
                | DiagnosticKind::DiscardedSpan
                | DiagnosticKind::PreconditionCheckNotPossible
                | DiagnosticKind::BodyIndependenceCheckNotPossible => {}
            }
        }
        let mut sorted = DiagnosticKind::ALL;
        sorted.sort();
        assert_eq!(sorted, DiagnosticKind::ALL, "ALL is in declaration order");
    }

    #[test]
    fn trust_notes_map_to_their_kinds() {
        assert_eq!(
            DiagnosticKind::from(TrustNoteKind::SpecAlias),
            DiagnosticKind::SpecAlias
        );
        assert_eq!(
            DiagnosticKind::from(TrustNoteKind::TraitDeclarationNotLocated),
            DiagnosticKind::TraitDeclarationNotLocated
        );
        assert_eq!(
            DiagnosticKind::from(TrustNoteKind::UnsupportedFeature),
            DiagnosticKind::UnsupportedFeature
        );
    }

    #[test]
    fn empty_message_is_refused() {
        assert!(Diagnostic::new(DiagnosticKind::SpecAlias, "", None).is_none());
        let json = r#"{"kind":"spec_alias","message":"","span":null}"#;
        assert!(serde_json::from_str::<Diagnostic>(json).is_err());
    }

    #[test]
    fn order_is_span_with_nulls_last_then_kind_then_message() {
        let span = |l| Some(SourceSpan::new("src/lib.rs", l, 1, l, 2).unwrap());
        let d = |k, m: &str, s| Diagnostic::new(k, m, s).unwrap();
        let mut v = [
            d(DiagnosticKind::SpecAlias, "a", None),
            d(DiagnosticKind::UnsupportedFeature, "b", None),
            d(DiagnosticKind::SpecAlias, "z", span(2)),
            d(DiagnosticKind::UnsupportedFeature, "b", span(2)),
            d(DiagnosticKind::UnsupportedFeature, "a", span(2)),
            d(DiagnosticKind::DiscardedSpan, "m", span(1)),
        ];
        v.sort();
        let got: Vec<(Option<u32>, DiagnosticKind, &str)> = v
            .iter()
            .map(|x| (x.span().map(|s| s.start_line()), x.kind(), x.message()))
            .collect();
        assert_eq!(
            got,
            [
                (Some(1), DiagnosticKind::DiscardedSpan, "m"),
                (Some(2), DiagnosticKind::UnsupportedFeature, "a"),
                (Some(2), DiagnosticKind::UnsupportedFeature, "b"),
                (Some(2), DiagnosticKind::SpecAlias, "z"),
                (None, DiagnosticKind::UnsupportedFeature, "b"),
                (None, DiagnosticKind::SpecAlias, "a"),
            ]
        );
    }

    #[test]
    fn null_span_round_trips() {
        let d = Diagnostic::new(DiagnosticKind::DiscardedSpan, "e1: src/gone.rs", None).unwrap();
        let json = serde_json::to_string(&d).unwrap();
        assert_eq!(
            json,
            r#"{"kind":"discarded_span","message":"e1: src/gone.rs","span":null}"#
        );
        assert_eq!(serde_json::from_str::<Diagnostic>(&json).unwrap(), d);
        let extra = r#"{"kind":"discarded_span","message":"m","span":null,"x":1}"#;
        assert!(serde_json::from_str::<Diagnostic>(extra).is_err());
    }
}
