//! A small reader for the XML a VPN portal or gateway answers with: elements, attributes, text,
//! CDATA and the usual entities. Comments, processing instructions and a document type are
//! passed over. Sizes and depth are limited, since the answer comes from the network.

const MOST_TEXT: usize = 1 << 20;
const MOST_DEPTH: usize = 32;
const MOST_ELEMENTS: usize = 20_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Element {
    pub name: String,
    pub attributes: Vec<(String, String)>,
    pub text: String,
    pub children: Vec<Element>,
}

impl Element {
    /// The first child named `name`.
    pub fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|c| c.name == name)
    }
    /// Every child named `name`.
    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> {
        self.children.iter().filter(move |c| c.name == name)
    }
    /// The element at the end of `path`, child by child.
    pub fn path(&self, path: &[&str]) -> Option<&Element> {
        path.iter().try_fold(self, |e, name| e.child(name))
    }
    /// The first element named `name` here or anywhere below, depth first.
    pub fn find(&self, name: &str) -> Option<&Element> {
        if self.name == name {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.find(name))
    }
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
    /// The trimmed text of the element at `path`, when it has some.
    pub fn text_at(&self, path: &[&str]) -> Option<String> {
        let text = self.path(path)?.text.trim().to_string();
        (!text.is_empty()).then_some(text)
    }
    /// The trimmed text of each `member` (or other named child) of the element at `path`.
    pub fn members(&self, path: &[&str], member: &str) -> Vec<String> {
        self.path(path)
            .map(|e| {
                e.children_named(member)
                    .map(|m| m.text.trim().to_string())
                    .filter(|t| !t.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    }
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
    elements: usize,
}

fn name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.')
}

/// Replaces the five named entities and numeric references.
pub fn unescape(text: &str) -> Result<String, String> {
    if !text.contains('&') {
        return Ok(text.to_string());
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        let end = rest
            .find(';')
            .filter(|&e| e <= 10)
            .ok_or("An unfinished entity in the answer.")?;
        let entity = &rest[..end];
        let c = match entity {
            "lt" => '<',
            "gt" => '>',
            "amp" => '&',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let number =
                    if let Some(hex) = entity.strip_prefix("#x").or(entity.strip_prefix("#X")) {
                        u32::from_str_radix(hex, 16).ok()
                    } else if let Some(decimal) = entity.strip_prefix('#') {
                        decimal.parse().ok()
                    } else {
                        None
                    };
                number
                    .and_then(char::from_u32)
                    .ok_or_else(|| format!("An unknown entity in the answer: &{entity};"))?
            }
        };
        out.push(c);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

impl Reader<'_> {
    fn rest(&self) -> &str {
        &self.text[self.at..]
    }
    fn skip_to(&mut self, end: &str) -> Result<(), String> {
        let i = self
            .rest()
            .find(end)
            .ok_or("The answer ends inside a comment or declaration.")?;
        self.at += i + end.len();
        Ok(())
    }
    fn skip_space(&mut self) {
        let trimmed = self.rest().trim_start();
        self.at = self.text.len() - trimmed.len();
    }
    fn name(&mut self) -> Result<String, String> {
        let len = self
            .rest()
            .char_indices()
            .find(|(_, c)| !name_char(*c))
            .map(|(i, _)| i)
            .unwrap_or(self.rest().len());
        if len == 0 {
            return Err("A tag without a name in the answer.".into());
        }
        let name = self.rest()[..len].to_string();
        self.at += len;
        Ok(name)
    }
    /// Passes over declarations, comments and document types before or between elements.
    fn skip_markup(&mut self) -> Result<bool, String> {
        if self.rest().starts_with("<?") {
            self.skip_to("?>")?;
        } else if self.rest().starts_with("<!--") {
            self.skip_to("-->")?;
        } else if self.rest().starts_with("<!") && !self.rest().starts_with("<![CDATA[") {
            self.skip_to(">")?;
        } else {
            return Ok(false);
        }
        Ok(true)
    }
    fn element(&mut self, depth: usize) -> Result<Element, String> {
        if depth > MOST_DEPTH {
            return Err("The answer is nested too deeply.".into());
        }
        self.elements += 1;
        if self.elements > MOST_ELEMENTS {
            return Err("The answer has too many elements.".into());
        }
        // At '<'.
        self.at += 1;
        let mut element = Element {
            name: self.name()?,
            ..Element::default()
        };
        loop {
            self.skip_space();
            if self.rest().starts_with("/>") {
                self.at += 2;
                return Ok(element);
            }
            if self.rest().starts_with('>') {
                self.at += 1;
                break;
            }
            let name = self.name()?;
            self.skip_space();
            if !self.rest().starts_with('=') {
                return Err(format!("The attribute {name} has no value in the answer."));
            }
            self.at += 1;
            self.skip_space();
            let quote = self
                .rest()
                .chars()
                .next()
                .filter(|c| *c == '"' || *c == '\'')
                .ok_or("An attribute value without quotes in the answer.")?;
            self.at += 1;
            let end = self
                .rest()
                .find(quote)
                .ok_or("An unfinished attribute value in the answer.")?;
            let value = unescape(&self.rest()[..end])?;
            self.at += end + 1;
            element.attributes.push((name, value));
        }
        loop {
            let next = self
                .rest()
                .find('<')
                .ok_or_else(|| format!("The answer ends inside <{}>.", element.name))?;
            element.text.push_str(&unescape(&self.rest()[..next])?);
            self.at += next;
            if self.rest().starts_with("</") {
                self.at += 2;
                let name = self.name()?;
                if name != element.name {
                    return Err(format!(
                        "<{}> is closed by </{name}> in the answer.",
                        element.name
                    ));
                }
                self.skip_space();
                if !self.rest().starts_with('>') {
                    return Err("A closing tag without its end in the answer.".into());
                }
                self.at += 1;
                return Ok(element);
            }
            if let Some(cdata) = self.rest().strip_prefix("<![CDATA[") {
                let end = cdata.find("]]>").ok_or("An unfinished CDATA section.")?;
                element.text.push_str(&cdata[..end]);
                self.at += "<![CDATA[".len() + end + 3;
                continue;
            }
            if self.skip_markup()? {
                continue;
            }
            let child = self.element(depth + 1)?;
            element.children.push(child);
        }
    }
}

/// Reads the document's root element.
pub fn parse(text: &str) -> Result<Element, String> {
    if text.len() > MOST_TEXT {
        return Err("The answer is too long.".into());
    }
    let mut reader = Reader {
        text: text.trim_start_matches('\u{feff}'),
        at: 0,
        elements: 0,
    };
    loop {
        reader.skip_space();
        if reader.rest().is_empty() {
            return Err("The answer has no XML in it.".into());
        }
        if reader.skip_markup()? {
            continue;
        }
        if !reader.rest().starts_with('<') {
            return Err("The answer is not XML.".into());
        }
        return reader.element(0);
    }
}
