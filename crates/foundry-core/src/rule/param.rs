use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;

/// The TOML type of a rule parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamType {
    /// A TOML string.
    String,
    /// A TOML integer.
    Integer,
    /// A TOML boolean.
    Boolean,
}

impl ParamType {
    /// The type's name, as shown by `explain` and in config errors.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Integer => "integer",
            Self::Boolean => "boolean",
        }
    }
}

impl fmt::Display for ParamType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The value of a rule parameter: a default, or a value from `foundry.toml` of the same
/// type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParamValue {
    /// A [`ParamType::String`] value.
    String(Cow<'static, str>),
    /// A [`ParamType::Integer`] value.
    Integer(i64),
    /// A [`ParamType::Boolean`] value.
    Boolean(bool),
}

impl ParamValue {
    /// The type of the value.
    pub const fn ty(&self) -> ParamType {
        match self {
            Self::String(_) => ParamType::String,
            Self::Integer(_) => ParamType::Integer,
            Self::Boolean(_) => ParamType::Boolean,
        }
    }

    /// The value as text, if it is a string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(text) => Some(text),
            Self::Integer(_) | Self::Boolean(_) => None,
        }
    }

    /// The value, if it is an integer.
    pub const fn as_integer(&self) -> Option<i64> {
        match self {
            Self::Integer(number) => Some(*number),
            Self::String(_) | Self::Boolean(_) => None,
        }
    }

    /// The value, if it is a boolean.
    pub const fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Boolean(flag) => Some(*flag),
            Self::String(_) | Self::Integer(_) => None,
        }
    }
}

/// Writes the value in TOML syntax, for example `"text"`, `500` or `true`.
impl fmt::Display for ParamValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::String(text) => write!(f, "{text:?}"),
            Self::Integer(number) => write!(f, "{number}"),
            Self::Boolean(flag) => write!(f, "{flag}"),
        }
    }
}

/// A parameter of a rule's `[rules]` table entry. Every parameter has a default,
/// and its type is the default's type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param {
    /// The key in the rule's table, for example `limit`. Never `level`.
    pub name: &'static str,
    /// The value used when `foundry.toml` does not set the parameter.
    pub default: ParamValue,
}

impl Param {
    /// The type a configured value must have.
    pub const fn ty(&self) -> ParamType {
        self.default.ty()
    }
}

/// The resolved parameters of a rule: every declared parameter, with its configured or
/// default value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Params(BTreeMap<&'static str, ParamValue>);

impl Params {
    /// The defaults of `params`.
    pub(crate) fn defaults(params: &[Param]) -> Self {
        Self(
            params
                .iter()
                .map(|param| (param.name, param.default.clone()))
                .collect(),
        )
    }

    /// Replaces the value of a declared parameter.
    pub(crate) fn set(&mut self, name: &'static str, value: ParamValue) {
        self.0.insert(name, value);
    }

    /// Every parameter with its value, in name order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&'static str, &ParamValue)> {
        self.0.iter().map(|(name, value)| (*name, value))
    }

    /// The value of a parameter, or `None` when the rule does not declare it.
    pub fn get(&self, name: &str) -> Option<&ParamValue> {
        self.0.get(name)
    }
}
