//! A small XML tree for the formats that are XML: attributes and children
//! kept as they are written, numbers read only when they are numbers.
//!
//! `foniq-dawproject` and `foniq-als` read through it; neither knows the
//! parser behind it.

use std::collections::HashMap;

use quick_xml::events::Event;
use quick_xml::Reader;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XmlError {
    /// The text is not well-formed XML.
    Syntax(String),
    /// There is no element at all.
    NoRoot,
}

impl std::fmt::Display for XmlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Syntax(error) => write!(f, "{error}"),
            Self::NoRoot => write!(f, "no root element"),
        }
    }
}

impl std::error::Error for XmlError {}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct XmlNode {
    pub name: String,
    pub attrs: HashMap<String, String>,
    pub children: Vec<XmlNode>,
}

impl XmlNode {
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.get(key).map(String::as_str)
    }
    /// A number the file writes. "NaN" and "inf" parse as numbers and are
    /// no measure of anything, so they read as absent.
    pub fn num(&self, key: &str) -> Option<f64> {
        self.attr(key)?
            .parse()
            .ok()
            .filter(|value: &f64| value.is_finite())
    }
    pub fn child(&self, name: &str) -> Option<&XmlNode> {
        self.children.iter().find(|c| c.name == name)
    }
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a XmlNode> + 'a {
        self.children.iter().filter(move |c| c.name == name)
    }
}

pub fn parse(text: &str) -> Result<XmlNode, XmlError> {
    let mut reader = Reader::from_str(text);
    let mut stack = vec![XmlNode::default()];
    let node_of = |e: &quick_xml::events::BytesStart| -> Result<XmlNode, XmlError> {
        let mut node = XmlNode {
            name: String::from_utf8_lossy(e.name().as_ref()).into_owned(),
            ..Default::default()
        };
        for attr in e.attributes() {
            let attr = attr.map_err(|e| XmlError::Syntax(e.to_string()))?;
            let value = attr
                .unescape_value()
                .map_err(|e| XmlError::Syntax(e.to_string()))?;
            node.attrs.insert(
                String::from_utf8_lossy(attr.key.as_ref()).into_owned(),
                value.into_owned(),
            );
        }
        Ok(node)
    };
    loop {
        match reader
            .read_event()
            .map_err(|e| XmlError::Syntax(e.to_string()))?
        {
            Event::Start(e) => stack.push(node_of(&e)?),
            Event::Empty(e) => {
                let node = node_of(&e)?;
                stack
                    .last_mut()
                    .ok_or(XmlError::Syntax("unbalanced tags".into()))?
                    .children
                    .push(node);
            }
            Event::End(_) => {
                let node = stack
                    .pop()
                    .ok_or(XmlError::Syntax("unbalanced tags".into()))?;
                stack
                    .last_mut()
                    .ok_or(XmlError::Syntax("unbalanced tags".into()))?
                    .children
                    .push(node);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let root = stack.pop().ok_or(XmlError::Syntax("empty".into()))?;
    if !stack.is_empty() {
        return Err(XmlError::Syntax("unclosed tag".into()));
    }
    root.children.into_iter().next().ok_or(XmlError::NoRoot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tree_keeps_attributes_children_and_order() {
        let root = parse(r#"<A x="1"><B y="2"/><B y="3"><C/></B></A>"#).unwrap();
        assert_eq!(root.name, "A");
        assert_eq!(root.num("x"), Some(1.0));
        let ys: Vec<_> = root.all("B").filter_map(|b| b.num("y")).collect();
        assert_eq!(ys, [2.0, 3.0]);
        assert!(root.all("B").nth(1).unwrap().child("C").is_some());
    }

    #[test]
    fn nan_and_infinity_read_as_absent() {
        let root = parse(r#"<A a="NaN" b="inf" c="-inf" d="2.5"/>"#).unwrap();
        assert_eq!(root.num("a"), None);
        assert_eq!(root.num("b"), None);
        assert_eq!(root.num("c"), None);
        assert_eq!(root.num("d"), Some(2.5));
    }

    #[test]
    fn what_is_not_xml_is_an_error_never_a_panic() {
        for text in ["", "<A>", "</A>", "<A></B>", "<<", "plain text", "\u{0}"] {
            let _ = parse(text);
        }
        assert_eq!(parse(""), Err(XmlError::NoRoot));
        assert!(parse("<A>").is_err());
    }
}
