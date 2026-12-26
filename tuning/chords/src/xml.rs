//! As much of XML as MusicXML files need.

pub struct Node {
    pub name: String,
    attributes: String,
    pub text: String,
    pub children: Vec<Node>,
}

impl Node {
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children.iter().filter(move |child| child.name == name)
    }

    pub fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|child| child.name == name)
    }

    pub fn has(&self, name: &str) -> bool {
        self.child(name).is_some()
    }

    /// The text of the element at `path`, names with `/` between them.
    pub fn at(&self, path: &str) -> Option<&str> {
        let mut node = self;
        for name in path.split('/') {
            node = node.child(name)?;
        }
        Some(node.text.trim())
    }

    pub fn number(&self, path: &str) -> Option<f64> {
        self.at(path)?.parse().ok()
    }

    pub fn attribute(&self, name: &str) -> Option<&str> {
        let mut rest = self.attributes.as_str();
        while let Some((key, after)) = rest.split_once('=') {
            let after = after.trim_start();
            let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            let (value, after) = after[1..].split_once(quote)?;
            if key.trim() == name {
                return Some(value);
            }
            rest = after;
        }
        None
    }
}

/// The root element of `text`; entities stay as written.
pub fn parse(text: &str) -> Option<Node> {
    let mut open = vec![Node {
        name: String::new(),
        attributes: String::new(),
        text: String::new(),
        children: Vec::new(),
    }];
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('<') {
        open.last_mut()?.text.push_str(before);
        if let Some(comment) = after.strip_prefix("!--") {
            rest = comment.split_once("-->")?.1;
            continue;
        }
        let (tag, after) = after.split_once('>')?;
        rest = after;
        if tag.starts_with(['!', '?']) {
            continue;
        }
        if tag.starts_with('/') {
            let done = open.pop()?;
            open.last_mut()?.children.push(done);
            continue;
        }
        let bare = tag.strip_suffix('/');
        let tag = bare.unwrap_or(tag);
        let (name, attributes) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
        let node = Node {
            name: name.to_owned(),
            attributes: attributes.to_owned(),
            text: String::new(),
            children: Vec::new(),
        };
        if bare.is_some() {
            open.last_mut()?.children.push(node);
        } else {
            open.push(node);
        }
    }
    let [root] = &mut open[..] else { return None };
    root.children.pop()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_elements_texts_and_attributes() {
        let text =
            "<?xml version='1.0'?><!DOCTYPE a><!-- <no> --><a><b n=\"1\" m='2'>x</b><c/></a>";
        let root = parse(text).unwrap();
        assert_eq!(root.at("b"), Some("x"));
        assert_eq!(root.child("b").unwrap().attribute("m"), Some("2"));
        assert!(root.has("c"));
    }
}
