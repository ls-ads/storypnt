//! XML, which an EPUB and a DOCX are made of: text made safe to write in
//! it, and a small reader that checks what storypnt wrote before it goes
//! out (OUT-010). The reader takes well-formed XML only and gives back its
//! elements and their text. It knows nothing of schemas, and keeps each
//! name as written, prefix and all (`dc:title`): storypnt writes every
//! prefix itself, so the names are known.

/// `text` made safe as the text of an element: `&`, `<` and `>` escaped,
/// and any character XML cannot hold at all, such as a control character
/// pasted into a scene, left out.
pub fn text(text: &str) -> String {
    escape(text, false)
}

/// `text` made safe inside an attribute's double quotes.
pub fn attribute(text: &str) -> String {
    escape(text, true)
}

fn escape(text: &str, in_quotes: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if in_quotes => out.push_str("&quot;"),
            c if allowed(c) => out.push(c),
            _ => {}
        }
    }
    out
}

/// Whether XML 1.0 can hold `c` anywhere.
pub fn allowed(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..)
}

/// An element as read: its name as written, its attributes in order, and
/// what it holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    pub name: String,
    pub attributes: Vec<(String, String)>,
    pub children: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Element(Element),
    Text(String),
}

impl Element {
    /// The value of the attribute `name`, entities read.
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// The elements directly inside this one.
    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|node| match node {
            Node::Element(element) => Some(element),
            Node::Text(_) => None,
        })
    }

    /// This element and every element inside it, in the order written.
    pub fn all(&self) -> Vec<&Element> {
        let mut found = vec![self];
        for child in self.elements() {
            found.extend(child.all());
        }
        found
    }

    /// Every element named `name`, this one included, in the order written.
    pub fn find(&self, name: &str) -> Vec<&Element> {
        self.all().into_iter().filter(|element| element.name == name).collect()
    }

    /// All the text inside, entities read.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for child in &self.children {
            match child {
                Node::Text(text) => out.push_str(text),
                Node::Element(element) => out.push_str(&element.text()),
            }
        }
        out
    }
}

/// The root element of `text` if it is well-formed XML; if not, what is
/// wrong and on which line.
pub fn parse(text: &str) -> Result<Element, String> {
    let mut reader = Reader { text, at: 0 };
    reader.before_root()?;
    let root = reader.element()?;
    reader.after_root()?;
    if reader.at < text.len() {
        return Err(reader.wrong("there is something after the root element"));
    }
    Ok(root)
}

struct Reader<'t> {
    text: &'t str,
    at: usize,
}

impl<'t> Reader<'t> {
    fn rest(&self) -> &'t str {
        &self.text[self.at..]
    }

    fn wrong(&self, what: &str) -> String {
        let line = self.text[..self.at].matches('\n').count() + 1;
        format!("line {line}: {what}")
    }

    fn skip_space(&mut self) {
        let rest = self.rest();
        self.at += rest.len() - rest.trim_start_matches([' ', '\t', '\n', '\r']).len();
    }

    /// What comes before `end`, which is then passed; `what` is the
    /// complaint if it never comes.
    fn up_to(&mut self, end: &str, what: &str) -> Result<&'t str, String> {
        let rest = self.rest();
        match rest.find(end) {
            Some(found) => {
                self.at += found + end.len();
                Ok(&rest[..found])
            }
            None => Err(self.wrong(what)),
        }
    }

    /// The declaration, a doctype, comments and instructions before the
    /// root element.
    fn before_root(&mut self) -> Result<(), String> {
        loop {
            self.skip_space();
            let rest = self.rest();
            if rest.starts_with("<!--") {
                self.comment()?;
            } else if rest.starts_with("<?") {
                self.up_to("?>", "a declaration is never closed")?;
            } else if rest.starts_with("<!DOCTYPE") {
                // storypnt writes no declarations inside a doctype, so one
                // ends at its first `>`.
                if self.up_to(">", "the doctype is never closed")?.contains('[') {
                    return Err(self.wrong("the doctype has declarations inside it"));
                }
            } else {
                return Ok(());
            }
        }
    }

    fn after_root(&mut self) -> Result<(), String> {
        loop {
            self.skip_space();
            let rest = self.rest();
            if rest.starts_with("<!--") {
                self.comment()?;
            } else if rest.starts_with("<?") {
                self.up_to("?>", "an instruction is never closed")?;
            } else {
                return Ok(());
            }
        }
    }

    fn comment(&mut self) -> Result<(), String> {
        self.at += "<!--".len();
        if self.up_to("-->", "a comment is never closed")?.contains("--") {
            return Err(self.wrong("a comment holds `--`"));
        }
        Ok(())
    }

    fn name(&mut self) -> Result<String, String> {
        let rest = self.rest();
        let end = rest
            .char_indices()
            .find(|&(at, c)| !(c.is_alphanumeric() || matches!(c, '_' | ':') || (at > 0 && matches!(c, '-' | '.'))))
            .map_or(rest.len(), |(at, _)| at);
        let name = &rest[..end];
        if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
            return Err(self.wrong("a name was expected"));
        }
        self.at += end;
        Ok(name.to_string())
    }

    fn element(&mut self) -> Result<Element, String> {
        if !self.rest().starts_with('<') {
            return Err(self.wrong("an element was expected"));
        }
        self.at += 1;
        let mut element = Element {
            name: self.name()?,
            attributes: Vec::new(),
            children: Vec::new(),
        };
        loop {
            let before = self.at;
            self.skip_space();
            let rest = self.rest();
            if rest.starts_with("/>") {
                self.at += 2;
                return Ok(element);
            }
            if rest.starts_with('>') {
                self.at += 1;
                break;
            }
            if self.at == before {
                return Err(self.wrong(&format!("`<{}` is not written as XML", element.name)));
            }
            let key = self.name()?;
            self.skip_space();
            if !self.rest().starts_with('=') {
                return Err(self.wrong(&format!("`{key}` has no value")));
            }
            self.at += 1;
            self.skip_space();
            let quote = match self.rest().chars().next() {
                Some(quote @ ('"' | '\'')) => quote,
                _ => return Err(self.wrong(&format!("the value of `{key}` is not in quotes"))),
            };
            self.at += 1;
            let raw = self.up_to(&quote.to_string(), &format!("the value of `{key}` is never closed"))?;
            if raw.contains('<') {
                return Err(self.wrong(&format!("the value of `{key}` holds `<`")));
            }
            let value = self.unescape(raw)?;
            if element.attribute(&key).is_some() {
                return Err(self.wrong(&format!("`{key}` is given twice in `<{}>`", element.name)));
            }
            element.attributes.push((key, value));
        }
        self.content(&mut element)?;
        Ok(element)
    }

    /// What an element holds, up to and through its closing tag.
    fn content(&mut self, element: &mut Element) -> Result<(), String> {
        loop {
            let rest = self.rest();
            if rest.is_empty() {
                return Err(self.wrong(&format!("`<{}>` is never closed", element.name)));
            }
            if rest.starts_with("</") {
                self.at += 2;
                let name = self.name()?;
                self.skip_space();
                if !self.rest().starts_with('>') {
                    return Err(self.wrong(&format!("`</{name}` is not closed with `>`")));
                }
                self.at += 1;
                if name != element.name {
                    return Err(self.wrong(&format!("`</{name}>` closes `<{}>`", element.name)));
                }
                return Ok(());
            }
            if rest.starts_with("<!--") {
                self.comment()?;
            } else if rest.starts_with("<![CDATA[") {
                self.at += "<![CDATA[".len();
                let inside = self.up_to("]]>", "a CDATA section is never closed")?;
                push_text(element, inside);
            } else if rest.starts_with("<?") {
                self.up_to("?>", "an instruction is never closed")?;
            } else if rest.starts_with('<') {
                let child = self.element()?;
                element.children.push(Node::Element(child));
            } else {
                let end = rest.find('<').unwrap_or(rest.len());
                let text = self.unescape(&rest[..end])?;
                self.at += end;
                push_text(element, &text);
            }
        }
    }

    /// `raw` with its entities read; an `&` that begins none, or a
    /// character XML cannot hold, is an error.
    fn unescape(&self, raw: &str) -> Result<String, String> {
        if let Some(c) = raw.chars().find(|&c| !allowed(c)) {
            return Err(self.wrong(&format!("U+{:04X} cannot be in XML", c as u32)));
        }
        let mut out = String::with_capacity(raw.len());
        let mut rest = raw;
        while let Some(at) = rest.find('&') {
            out.push_str(&rest[..at]);
            let after = &rest[at + 1..];
            let Some(end) = after.find(';') else {
                return Err(self.wrong("an `&` begins no entity"));
            };
            let entity = &after[..end];
            let c = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => entity
                    .strip_prefix("#x")
                    .map(|hex| u32::from_str_radix(hex, 16))
                    .or_else(|| entity.strip_prefix('#').map(str::parse::<u32>))
                    .and_then(Result::ok)
                    .and_then(char::from_u32)
                    .filter(|&c| allowed(c)),
            };
            match c {
                Some(c) => out.push(c),
                None => return Err(self.wrong(&format!("`&{entity};` is not an entity XML knows"))),
            }
            rest = &after[end + 1..];
        }
        out.push_str(rest);
        Ok(out)
    }
}

/// Add text to what `element` holds, joined to text just before it.
fn push_text(element: &mut Element, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some(Node::Text(last)) = element.children.last_mut() {
        last.push_str(text);
    } else {
        element.children.push(Node::Text(text.to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_escaped_and_what_xml_cannot_hold_is_left_out() {
        assert_eq!(text("Ledger & <Lies>"), "Ledger &amp; &lt;Lies&gt;");
        assert_eq!(attribute("a \"novel\""), "a &quot;novel&quot;");
        assert_eq!(text("form\u{c}feed and a bell\u{7}"), "formfeed and a bell");
        assert_eq!(text("tab\tand line\n"), "tab\tand line\n");
    }

    #[test]
    fn a_document_is_read_as_its_elements_and_text() {
        let root = parse(
            "<?xml version=\"1.0\"?>\n<!DOCTYPE html>\n<!-- made by hand -->\n\
             <html xmlns=\"x\"><body><p class='a'>One &amp; <em>two</em>&#160;&#x2014;</p><br/></body></html>\n",
        )
        .unwrap();
        assert_eq!(root.name, "html");
        assert_eq!(root.attribute("xmlns"), Some("x"));
        let p = &root.find("p")[0];
        assert_eq!(p.attribute("class"), Some("a"));
        assert_eq!(p.text(), "One & two\u{a0}\u{2014}");
        assert_eq!(root.find("br").len(), 1);
        assert_eq!(root.all().len(), 5);
    }

    #[test]
    fn what_is_not_well_formed_is_said_with_its_line() {
        let wrong = |text: &str| parse(text).unwrap_err();
        assert!(wrong("<a><b></a>").contains("`</a>` closes `<b>`"));
        assert!(wrong("<a>\n<b>").starts_with("line 2:"));
        assert!(wrong("<a x=1/>").contains("not in quotes"));
        assert!(wrong("<a x='1' x='2'/>").contains("given twice"));
        assert!(wrong("<p>&nbsp;</p>").contains("`&nbsp;`"));
        assert!(wrong("<p>a & b</p>").contains("`&`"));
        assert!(wrong("<p>\u{1}</p>").contains("U+0001"));
        assert!(wrong("<a/><b/>").contains("after the root"));
        assert!(wrong("<a><!-- a -- b --></a>").contains("`--`"));
        assert!(wrong("<a").contains("never closed") || wrong("<a").contains("not written"));
    }
}
