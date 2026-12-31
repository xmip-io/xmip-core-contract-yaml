#![forbid(unsafe_code)]
// A Party's Stream is read here, so no count or index taken from it wraps or
// panics; the tests' own made-up input is left to them.
#![cfg_attr(
    not(test),
    warn(clippy::arithmetic_side_effects, clippy::indexing_slicing)
)]

//! The YAML content contract — a technology of `xmip-core-contract`.
//!
//! Two claims (ADR-0042): **well-formedness is a given** — every Stream is
//! parsed as YAML and a failure names its line and column — and **conformance
//! is a given once the contract is named** — a Receive or Send Location that
//! refers to this contract with a layout bound has every Stream held to the
//! keys and types the layout names. A bare contract is the first claim alone.
//!
//! The layout language is the one the TOML contract reads, written in YAML,
//! and [`layout`] documents it. A Stream may carry several documents; every
//! one must be well-formed, and the first is the one a layout is held to.
//! Every text is held to [`budget`] before it is built: what its aliases
//! copy, and how deep it nests.
//!
//! **Built with its `declaration` feature alone** the crate is
//! [`declaration`].

#[cfg(feature = "declaration")]
pub mod declaration;

#[cfg(feature = "default")]
pub mod budget;
#[cfg(feature = "default")]
pub mod layout;

#[cfg(feature = "default")]
use contract::{
    Contract, ContractDescriptor, ContractError, ContractFactory, ContractId, ValidationIssue,
    ValidationResult,
};
#[cfg(feature = "default")]
use layout::Layout;
#[cfg(feature = "default")]
use stream::BaseStream;
#[cfg(feature = "default")]
use xcore::settings::Settings;
#[cfg(feature = "default")]
use yaml_rust2::{ScanError, Yaml};

#[cfg(feature = "default")]
const REPRESENTATION: &str = codec::mime::YAML;

/// The YAML contract, bare or bound to a layout.
#[cfg(feature = "default")]
#[derive(Debug)]
pub struct YamlContract {
    descriptor: ContractDescriptor,
    layout: Option<Layout>,
}

#[cfg(feature = "default")]
impl YamlContract {
    /// Well-formedness only.
    #[must_use]
    pub fn new() -> Self {
        Self {
            descriptor: descriptor("yaml".to_string()),
            layout: None,
        }
    }

    /// Well-formedness and conformance to `layout`, named `name` in the
    /// descriptor.
    #[must_use]
    pub fn with_layout(name: &str, layout: Layout) -> Self {
        Self {
            descriptor: descriptor(format!("yaml:{name}")),
            layout: Some(layout),
        }
    }

    /// Whether a layout is bound.
    #[must_use]
    pub const fn is_bound(&self) -> bool {
        self.layout.is_some()
    }
}

#[cfg(feature = "default")]
impl Default for YamlContract {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "default")]
fn descriptor(id: String) -> ContractDescriptor {
    ContractDescriptor {
        id: ContractId(id),
        version: "1".to_string(),
        representation: REPRESENTATION.to_string(),
    }
}

#[cfg(feature = "default")]
impl Contract for YamlContract {
    fn descriptor(&self) -> &ContractDescriptor {
        &self.descriptor
    }

    fn identify(&self, stream: &BaseStream) -> Result<bool, ContractError> {
        if let Some(media_type) = stream.media_type() {
            return Ok(is_yaml_media_type(media_type));
        }
        Ok(contract::text(stream)?.is_ok_and(looks_like_yaml))
    }

    fn validate(&self, stream: &BaseStream) -> Result<ValidationResult, ContractError> {
        let text = utf8(stream)?;
        let documents = match budget::load(text) {
            Ok(documents) => documents,
            Err(error) => return Ok(malformed(&error)),
        };
        let issues = match &self.layout {
            None => Vec::new(),
            Some(layout) => match documents.first() {
                Some(document) => layout.check(document),
                None => vec![ValidationIssue::at(
                    "required",
                    "the Stream holds no document",
                    "",
                )],
            },
        };
        Ok(ValidationResult::of(issues))
    }
}

#[cfg(feature = "default")]
fn is_yaml_media_type(media_type: &str) -> bool {
    let essence = contract::media::essence(media_type);
    [codec::mime::YAML, "application/x-yaml", "text/yaml"]
        .iter()
        .any(|known| essence.eq_ignore_ascii_case(known))
        || essence.ends_with("+yaml")
}

/// The first line that is neither blank nor a comment is a document marker,
/// a directive, a sequence item, or a `key: value` with a YAML-shaped key.
#[cfg(feature = "default")]
fn looks_like_yaml(text: &str) -> bool {
    let Some(line) = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
    else {
        return false;
    };
    if line == "---" || line.starts_with("--- ") || line.starts_with("%YAML") {
        return true;
    }
    if line == "-" || line.starts_with("- ") {
        return true;
    }
    line.split_once(':').is_some_and(|(key, rest)| {
        let key = key.trim();
        !key.is_empty()
            && !key.starts_with(['[', '{', '"', '\''])
            && !key.contains('=')
            && !key.contains('[')
            && (rest.is_empty() || rest.starts_with(' '))
    })
}

#[cfg(feature = "default")]
fn malformed(error: &ScanError) -> ValidationResult {
    let marker = error.marker();
    ValidationResult::of(vec![ValidationIssue::at(
        "malformed",
        format!("not valid YAML: {}", error.info()),
        format!(
            "line {} column {}",
            marker.line(),
            marker.col().saturating_add(1)
        ),
    )])
}

/// Loads the contract a Location names: `yaml` or an empty reference is the
/// bare contract, anything else is the path of a layout file.
#[cfg(feature = "default")]
#[derive(Debug)]
pub struct YamlFactory;

#[cfg(feature = "default")]
impl ContractFactory for YamlFactory {
    fn technology(&self) -> &'static str {
        declaration::NAME
    }

    fn settings(&self) -> &'static Settings {
        declaration::SETTINGS
    }

    fn load(&self, reference: &str) -> Result<Box<dyn Contract>, ContractError> {
        let reference = reference.trim();
        if reference.is_empty() || reference == self.technology() {
            return Ok(Box::new(YamlContract::new()));
        }
        let text = std::fs::read_to_string(reference).map_err(|error| {
            ContractError::new(format!("cannot read layout {reference}: {error}"))
        })?;
        let layout = Layout::parse(&text)
            .map_err(|error| ContractError::new(format!("layout {reference}: {error}")))?;
        let name = std::path::Path::new(reference)
            .file_stem()
            .and_then(std::ffi::OsStr::to_str)
            .unwrap_or(reference);
        Ok(Box::new(YamlContract::with_layout(name, layout)))
    }
}

/// The first document of a well-formed Stream, for callers that want the
/// value and not only the verdict.
///
/// # Errors
/// The Stream is not UTF-8 or not YAML.
#[cfg(feature = "default")]
pub fn first_document(stream: &BaseStream) -> Result<Option<Yaml>, ContractError> {
    let documents = budget::load(utf8(stream)?)
        .map_err(|error| ContractError::new(format!("not valid YAML: {error}")))?;
    Ok(documents.into_iter().next())
}

/// The Stream's bytes as text, or the error that says they are not.
#[cfg(feature = "default")]
fn utf8(stream: &BaseStream) -> Result<&str, ContractError> {
    contract::text(stream)?.map_err(|error| ContractError::new(format!("not UTF-8 text: {error}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::fixture::stream_as as stream;
    use stream::XmipStream;
    use xcore::XmipStreamId;

    fn service_layout() -> Layout {
        Layout::parse("service:\n  name: string\n  port: integer").expect("the layout should load")
    }

    #[test]
    fn the_bare_contract_holds_well_formed_yaml_and_names_where_it_breaks() {
        let bare = YamlContract::new();
        assert!(!bare.is_bound());
        assert_eq!(bare.descriptor().id.0, "yaml");
        let held = bare
            .validate(&stream("any:\n  shape: true\n---\nsecond: 1", None))
            .expect("the Stream should be judged");
        assert!(held.valid, "{:?}", held.issues);
        let broken = bare
            .validate(&stream("service:\n  name: a\n  port: [1, 2\n", None))
            .expect("the Stream should be judged");
        assert!(!broken.valid);
        assert_eq!(broken.issues[0].code, "malformed");
        assert!(
            broken.issues[0]
                .path
                .as_deref()
                .is_some_and(|path| path.starts_with("line ") && path.contains(" column ")),
            "{:?}",
            broken.issues[0].path
        );
        let bytes = XmipStream::new(XmipStreamId::new(2), vec![0xff, 0xfe], None);
        assert!(
            bare.validate(&bytes).is_err(),
            "not text is an error, not an issue"
        );
    }

    #[test]
    fn the_bound_contract_holds_the_layout_and_names_every_departure() {
        let bound = YamlContract::with_layout("service", service_layout());
        assert!(bound.is_bound());
        assert_eq!(bound.descriptor().id.0, "yaml:service");
        let held = bound
            .validate(&stream(
                "service:\n  name: edge\n  port: 80\nextra: 1",
                None,
            ))
            .expect("the Stream should be judged");
        assert!(held.valid, "{:?}", held.issues);
        let departed = bound
            .validate(&stream("service:\n  name: 1", None))
            .expect("the Stream should be judged");
        assert!(!departed.valid);
        let codes: Vec<(&str, Option<&str>)> = departed
            .issues
            .iter()
            .map(|issue| (issue.code.as_ref(), issue.path.as_deref()))
            .collect();
        assert_eq!(
            codes,
            vec![
                ("type", Some("service.name")),
                ("required", Some("service.port"))
            ]
        );
        let empty = bound
            .validate(&stream("", None))
            .expect("the Stream should be judged");
        assert_eq!(empty.issues[0].message, "the Stream holds no document");
    }

    #[test]
    fn identifies_by_media_type_or_by_the_first_line() {
        let bare = YamlContract::new();
        let is = |text: &str, media: Option<&str>| {
            bare.identify(&stream(text, media))
                .expect("the Stream should be looked at")
        };
        assert!(is("x", Some(codec::mime::YAML)));
        assert!(is("x", Some("application/x-yaml")));
        assert!(is("x", Some("text/yaml; charset=utf-8")));
        assert!(!is("a: 1", Some(codec::mime::CSV)));
        assert!(is("# comment\n\n---\nservice:\n  name: a", None));
        assert!(is("name: a", None));
        assert!(is("- one\n- two", None));
        assert!(!is("name = \"a\"", None));
        assert!(!is("{\"name\": \"a\"}", None));
        assert!(!is("tags[2]: a,b", None));
        assert!(!is("", None));
    }

    #[test]
    fn the_factory_loads_bare_and_bound_and_refuses_a_bad_layout() {
        let factory = YamlFactory;
        assert_eq!(factory.technology(), "yaml");
        assert_eq!(
            factory
                .load("")
                .expect("an empty reference should load the bare contract")
                .descriptor()
                .id
                .0,
            "yaml"
        );
        assert_eq!(
            factory
                .load("yaml")
                .expect("the technology's name should load the bare contract")
                .descriptor()
                .id
                .0,
            "yaml"
        );
        let dir = file::temporary::Folder::new("contract-yaml");
        let file = dir.join("service.layout.yaml");
        std::fs::write(&file, "service:\n  name: string")
            .expect("the layout file should be written");
        let bound = factory
            .load(file.to_str().expect("the temporary path should be UTF-8"))
            .expect("the reference should open the bound contract");
        assert_eq!(bound.descriptor().id.0, "yaml:service.layout");
        let bad = dir.join("bad.layout.yaml");
        std::fs::write(&bad, "service:\n  name: text").expect("the layout file should be written");
        let refused = factory
            .load(bad.to_str().expect("the temporary path should be UTF-8"))
            .err()
            .expect("a layout naming an unknown type should be refused");
        assert!(refused.message.contains("service.name asks for \"text\""));
        assert!(
            factory
                .load(
                    dir.join("missing.yaml")
                        .to_str()
                        .expect("the temporary path should be UTF-8")
                )
                .is_err()
        );
    }

    #[test]
    fn the_first_document_comes_back_as_a_value() {
        let first =
            first_document(&stream("a: 1\n---\nb: 2", None)).expect("the Stream should be YAML");
        assert_eq!(
            first.expect("the Stream should hold a document")["a"].as_i64(),
            Some(1)
        );
        assert!(
            first_document(&stream("", None))
                .expect("the Stream should be YAML")
                .is_none()
        );
        assert!(first_document(&stream("a: [", None)).is_err());
    }

    #[test]
    fn yaml_declares_its_settings_and_reads_through_them() {
        use declaration::SETTINGS;
        use xcore::settings::{Applies, given};
        SETTINGS.assert_sound();
        assert!(YamlFactory.open(Applies::Both, &[]).is_ok(), "bare");
        let unread = YamlFactory
            .open(
                Applies::Receive,
                &[given("reference", "/no/such/service.yaml")],
            )
            .err()
            .expect("an unread file should be refused");
        assert!(
            unread.message.contains("/no/such/service.yaml"),
            "{}",
            unread.message
        );
        let refused = YamlFactory
            .open(Applies::Send, &[given("unheard_of", "x")])
            .err()
            .expect("an unknown setting should be refused");
        assert!(
            refused.message.contains("unheard_of"),
            "{}",
            refused.message
        );
    }
}
