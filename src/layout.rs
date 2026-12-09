//! The layout a Location binds to the YAML contract: which keys a document
//! must hold, and of what type each.
//!
//! A layout is itself a small YAML document, the same language the TOML
//! contract reads written in YAML. Every leaf is a key the document must
//! have, and its value names the type: `string`, `integer`, `float`,
//! `boolean`, `table` (a mapping), `array` (a sequence) or `datetime` (a
//! scalar in the ISO 8601 shape a YAML timestamp takes). Keys nest by mapping,
//! and an issue names the dotted path where the document departed. Anything a
//! layout does not name is not the layout's business.
//!
//! A type the layout does not know is refused when it is bound, not when a
//! Stream arrives (ADR-0042). The seven types and the required key are the
//! capability's, shared with the TOML layout (ADR-0044); what is YAML's is
//! whether a YAML value is of a kind, and what YAML calls a value.

use std::fmt::Write as _;

use contract::layout::{Kind, Required};
use contract::{ContractError, ValidationIssue};
use yaml_rust2::Yaml;

/// Whether `value` is of `kind`.
#[must_use]
pub fn holds(kind: Kind, value: &Yaml) -> bool {
    match (kind, value) {
        (Kind::String, Yaml::String(_))
        | (Kind::Integer, Yaml::Integer(_))
        | (Kind::Float, Yaml::Real(_))
        | (Kind::Boolean, Yaml::Boolean(_))
        | (Kind::Table, Yaml::Hash(_))
        | (Kind::Array, Yaml::Array(_)) => true,
        (Kind::Datetime, Yaml::String(text)) => is_timestamp(text),
        _ => false,
    }
}

/// The name a layout would use for `value`.
#[must_use]
pub fn name_of(value: &Yaml) -> &'static str {
    match value {
        Yaml::String(text) if is_timestamp(text) => "datetime",
        Yaml::String(_) => "string",
        Yaml::Integer(_) => "integer",
        Yaml::Real(_) => "float",
        Yaml::Boolean(_) => "boolean",
        Yaml::Hash(_) => "table",
        Yaml::Array(_) => "array",
        Yaml::Null => "null",
        Yaml::Alias(_) => "alias",
        Yaml::BadValue => "nothing",
    }
}

/// `YYYY-MM-DD`, alone or followed by a time — the shape a YAML timestamp
/// takes; the digits are not checked against the calendar.
fn is_timestamp(text: &str) -> bool {
    let bytes = text.as_bytes();
    let digits = |range: std::ops::Range<usize>| {
        bytes
            .get(range)
            .is_some_and(|part| part.iter().all(u8::is_ascii_digit))
    };
    digits(0..4)
        && bytes.get(4) == Some(&b'-')
        && digits(5..7)
        && bytes.get(7) == Some(&b'-')
        && digits(8..10)
        && matches!(bytes.get(10), None | Some(b'T' | b't' | b' '))
}

/// The keys a bound layout requires, in the order the layout names them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    required: Vec<Required>,
    /// Each required key's path as the mapping keys a lookup walks, built
    /// once at bind time rather than at every Stream.
    keys: Vec<Vec<Yaml>>,
}

impl Layout {
    /// Read a layout document.
    ///
    /// # Errors
    /// The layout is not YAML, is not a mapping, a leaf is not a type name,
    /// or a name is not one of the seven types.
    pub fn parse(text: &str) -> Result<Self, ContractError> {
        let documents = crate::budget::load(text)
            .map_err(|error| ContractError::new(format!("the layout is not YAML: {error}")))?;
        let mut required = Vec::new();
        match documents.first() {
            Some(Yaml::Hash(entries)) => collect(entries, &mut String::new(), &mut required)?,
            Some(other) => {
                return Err(ContractError::new(format!(
                    "the layout is {}; a layout is a mapping",
                    name_of(other)
                )));
            }
            None => {}
        }
        let keys = required
            .iter()
            .map(|required| {
                required
                    .path
                    .split('.')
                    .map(|segment| Yaml::String(segment.to_string()))
                    .collect()
            })
            .collect();
        Ok(Self { required, keys })
    }

    /// The keys required, in layout order.
    #[must_use]
    pub fn required(&self) -> &[Required] {
        &self.required
    }

    /// Every way `document` departs from the layout: a required key that is
    /// missing, or one of another type than the layout names.
    #[must_use]
    pub fn check(&self, document: &Yaml) -> Vec<ValidationIssue> {
        self.required
            .iter()
            .zip(&self.keys)
            .filter_map(|(required, keys)| match lookup(document, keys) {
                None => Some(required.missing()),
                Some(value) if !holds(required.kind, value) => {
                    Some(required.mismatched(name_of(value)))
                }
                Some(_) => None,
            })
            .collect()
    }
}

/// Every leaf of `entries` into `into`, each by its dotted path; `path` is
/// the mapping's own, one buffer grown and cut back as the walk goes.
fn collect(
    entries: &yaml_rust2::yaml::Hash,
    path: &mut String,
    into: &mut Vec<Required>,
) -> Result<(), ContractError> {
    let base = path.len();
    for (key, value) in entries {
        if base > 0 {
            path.push('.');
        }
        match key.as_str() {
            Some(key) => path.push_str(key),
            None => write!(path, "{key:?}")
                .map_err(|error| ContractError::new(format!("a key cannot be written: {error}")))?,
        }
        match value {
            Yaml::Hash(nested) => collect(nested, path, into)?,
            Yaml::String(name) => match Kind::named(name) {
                Some(kind) => into.push(Required {
                    path: path.clone(),
                    kind,
                }),
                None => return Err(Kind::unknown(path, name)),
            },
            other => return Err(Kind::not_a_name(path, name_of(other))),
        }
        path.truncate(base);
    }
    Ok(())
}

/// The value the mapping `keys` lead to, through mappings only.
fn lookup<'a>(document: &'a Yaml, keys: &[Yaml]) -> Option<&'a Yaml> {
    keys.iter()
        .try_fold(document, |current, key| match current {
            Yaml::Hash(entries) => entries.get(key),
            _ => None,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(text: &str) -> Yaml {
        crate::budget::load(text)
            .expect("the document should parse")
            .into_iter()
            .next()
            .expect("the text should hold a document")
    }

    #[test]
    fn a_layout_lists_its_keys_by_dotted_path() {
        let layout = Layout::parse("service:\n  name: string\n  port: integer\nmodules: array")
            .expect("the layout should load");
        let paths: Vec<(&str, Kind)> = layout
            .required()
            .iter()
            .map(|r| (r.path.as_str(), r.kind))
            .collect();
        assert_eq!(
            paths,
            vec![
                ("service.name", Kind::String),
                ("service.port", Kind::Integer),
                ("modules", Kind::Array)
            ]
        );
        assert_eq!(
            Layout::parse("")
                .expect("an empty layout should load")
                .required(),
            []
        );
    }

    #[test]
    fn an_unknown_type_a_leaf_that_is_not_a_name_or_a_non_mapping_is_refused() {
        let unknown = Layout::parse("port: number").expect_err("the text should be refused");
        assert!(unknown.message.contains("port asks for \"number\""));
        let not_a_name = Layout::parse("port: 80").expect_err("the text should be refused");
        assert!(not_a_name.message.contains("port is integer"));
        let sequence = Layout::parse("- a\n- b").expect_err("the text should be refused");
        assert!(sequence.message.contains("a layout is a mapping"));
        assert!(Layout::parse("a: [1, 2").is_err());
    }

    #[test]
    fn a_missing_key_and_a_key_of_the_wrong_type_are_named_by_their_path() {
        let layout = Layout::parse(
            "service:\n  name: string\n  port: integer\nstarted: datetime\nratio: float",
        )
        .expect("the layout should load");
        let issues = layout.check(&document("service:\n  name: 1\n  port: 80\nratio: 0.5"));
        assert_eq!(issues.len(), 2, "{issues:?}");
        assert_eq!(issues[0].code, "type");
        assert_eq!(issues[0].path.as_deref(), Some("service.name"));
        assert!(issues[0].message.contains("is integer"));
        assert_eq!(issues[1].code, "required");
        assert_eq!(issues[1].path.as_deref(), Some("started"));
        let held = document(
            "service:\n  name: edge\n  port: 80\nstarted: 2026-09-10T08:00:00Z\nratio: 1.5",
        );
        assert!(layout.check(&held).is_empty(), "{:?}", layout.check(&held));
        let not_a_date = document("service: {name: a, port: 1}\nstarted: soon\nratio: 1.0");
        let issues = layout.check(&not_a_date);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].path.as_deref(), Some("started"));
    }

    #[test]
    fn every_yaml_value_has_a_layout_name_and_holds_its_own_kind() {
        let document = document("s: a\ni: 1\nf: 1.5\nb: true\nt: {}\na: []\nd: 2026-09-10\nn: ~");
        for (key, name) in [
            ("s", "string"),
            ("i", "integer"),
            ("f", "float"),
            ("b", "boolean"),
            ("t", "table"),
            ("a", "array"),
            ("d", "datetime"),
        ] {
            let value = &document[key];
            assert_eq!(name_of(value), name);
            assert!(
                holds(
                    Kind::named(name).expect("every value name should be a layout kind"),
                    value
                ),
                "{name}"
            );
        }
        assert_eq!(name_of(&document["n"]), "null");
        assert!(!holds(Kind::String, &document["i"]));
    }
}
