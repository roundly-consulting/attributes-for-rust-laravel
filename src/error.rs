//! The package's one error type, with the PHP twin's exception messages (English, as in PHP:
//! the twin ships no language files). No variant ever holds an attribute's value.

use package_toolkit_for_rust_laravel::config::ConfigError;

use crate::definition::UniqueScope;

/// Everything the attributes API can fail with. Each variant names the PHP exception factory it
/// mirrors.
#[derive(Debug, Clone, thiserror::Error, laravel::errors::Status)]
#[non_exhaustive]
pub enum AttributesError {
    /// `InvalidAttributeValueException::forName`: the value can't be stored in its type.
    #[error("Attribute [{name}] has an invalid value: {reason}")]
    #[status(422)]
    InvalidValue {
        /// The attribute (or, from the type itself, the type) name.
        name: String,
        /// Why, such as `expected a value of type [integer]`.
        reason: String,
    },

    /// `InvalidAttributeValueException::failedValidation` / `failedSetValidation`: a rule
    /// failed. Messages naming an encrypted attribute's value have it redacted.
    #[error("Attribute [{name}] failed validation: {first}")]
    #[status(422)]
    FailedValidation {
        /// The first failing attribute.
        name: String,
        /// Its first message.
        first: String,
        /// Every message, as `name: message`.
        messages: Vec<String>,
    },

    /// `UnknownAttributeException`: strict mode and no definition knows the name.
    #[error("Attribute [{name}] is not registered.")]
    #[status(422)]
    Unknown {
        /// The attribute name.
        name: String,
    },

    /// `MissingRequiredAttributeException`.
    #[error("Required attribute [{name}] is missing.")]
    #[status(422)]
    MissingRequired {
        /// The attribute name.
        name: String,
    },

    /// `DuplicateAttributeValueException`: another owner holds the value.
    #[error("Attribute [{name}] must be unique ({scope}); the given value already exists.")]
    #[status(409)]
    Duplicate {
        /// The attribute name.
        name: String,
        /// The scope it is unique within.
        scope: UniqueScope,
    },

    /// `AttributesException::unsavedOwner`: the owner has no key yet.
    #[error("Attribute [{name}] cannot be written to an unsaved owner [{owner}]; save the owner first.")]
    #[status(409)]
    UnsavedOwner {
        /// The attribute name.
        name: String,
        /// The owner's morph name.
        owner: String,
    },

    /// `AttributesException::invalidActor`: a revision actor without an integer key.
    #[error("A revision actor must be a saved model or null, [{actor}] given.")]
    #[status(422)]
    InvalidActor {
        /// The actor, as `morph#key`.
        actor: String,
    },

    /// `AttributesException::unresolvedUniqueScope`: the owner resolved no scope.
    #[error(
        "Attribute [{name}] is unique per scope, but its owner resolved no scope ({resolved}); give the owner its scope model first."
    )]
    #[status(422)]
    UnresolvedScope {
        /// The attribute name.
        name: String,
        /// What it resolved: `null` or a blank `string`.
        resolved: &'static str,
    },

    /// A `scope`-unique definition without a resolver while `ATTRIBUTES_UNIQUE_SCOPE` is blank.
    #[error(
        "Attribute [{name}] is unique per scope but names no scope: set its definition's unique_scope or attributes.unique_scope."
    )]
    #[status(500)]
    NoScope {
        /// The attribute name.
        name: String,
    },

    /// An encrypted value couldn't be decrypted (another application key).
    #[error("Attribute [{name}] could not be decrypted.")]
    #[status(500)]
    Decryption {
        /// The attribute name.
        name: String,
    },

    /// The application has no usable key, so an encrypted value can't be sealed or hashed.
    #[error("The application key is missing or invalid: encrypted attributes need APP_KEY.")]
    #[status(500)]
    MissingKey,

    /// A setting the package can't run with (the PHP `InvalidConfigurationException`).
    #[error("{0}")]
    #[status(500)]
    InvalidConfiguration(ConfigError),

    /// A framework error: the database or the container failed.
    #[error("{0}")]
    #[status(500)]
    Framework(laravel::Error),
}

impl From<laravel::Error> for AttributesError {
    fn from(error: laravel::Error) -> Self {
        Self::lift(error)
    }
}

impl AttributesError {
    /// The package error inside a framework error (one that crossed a transaction), else the
    /// framework error itself.
    #[must_use]
    pub fn lift(error: laravel::Error) -> Self {
        if let Some(attributes) = error.downcast_ref::<Self>() {
            return attributes.clone();
        }
        Self::Framework(error)
    }

    /// The attribute the error is about, when it names one.
    #[must_use]
    pub fn attribute(&self) -> Option<&str> {
        match self {
            Self::InvalidValue { name, .. }
            | Self::FailedValidation { name, .. }
            | Self::Unknown { name }
            | Self::MissingRequired { name }
            | Self::Duplicate { name, .. }
            | Self::UnsavedOwner { name, .. }
            | Self::UnresolvedScope { name, .. }
            | Self::NoScope { name }
            | Self::Decryption { name } => Some(name),
            _ => None,
        }
    }

    /// A validation failure's messages, each as `name: message` (the PHP `messages()`); empty
    /// for any other error.
    #[must_use]
    pub fn messages(&self) -> &[String] {
        match self {
            Self::FailedValidation { messages, .. } => messages,
            _ => &[],
        }
    }

    /// Whether the database refused a write on a unique index.
    pub(crate) fn is_unique_violation(&self) -> bool {
        matches!(self, Self::Framework(error) if laravel::db::is_unique_violation(error))
    }
}

/// The package error as a framework error, unwrapping a framework error it wrapped.
pub(crate) fn framework(error: AttributesError) -> laravel::Error {
    match error {
        AttributesError::Framework(inner) => inner,
        other => laravel::Error::from(other),
    }
}
