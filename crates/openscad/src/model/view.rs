use super::*;

#[derive(Clone, Debug, Default)]
pub(super) struct ItemView {
    pub name: Option<String>,
    pub visible: Option<bool>,
}

#[derive(Debug)]
struct Entry {
    value: ItemView,
    span: Range<usize>,
    removal: Range<usize>,
}

#[derive(Debug)]
pub(super) struct View {
    pub declaration: Range<usize>,
    object: Range<usize>,
    last_entry: Option<(usize, bool)>,
    items: BTreeMap<String, Entry>,
    // The end of the last entry (before its trailing comma), or just inside `{`.
    insertion: usize,
    has_items_object: bool,
}

impl View {
    pub fn read(object: Tokens<'_>, declaration: Range<usize>) -> Result<Self, &'static str> {
        let fields = object.options()?;
        let mut view = Self {
            declaration,
            object: object.span(),
            last_entry: None,
            items: BTreeMap::new(),
            insertion: object.items[0].span.end,
            has_items_object: false,
        };
        if fields.is_empty() {
            return Ok(view);
        }
        let items = fields
            .get("items")
            .filter(|_| fields.len() == 1)
            .ok_or("Expected view({ items: { ... } })")?;
        view.has_items_object = true;
        view.object = items.span();
        let entries = items.list("{", "}")?;
        view.insertion = items.items[0].span.end;
        if let Some(entry) = entries.last() {
            let span = entry.span();
            view.insertion = span.end;
            let trailing_comma = items
                .items
                .iter()
                .find(|t| t.span.start >= span.end)
                .is_some_and(|t| t.token == Token::Comma);
            view.last_entry = Some((span.start, trailing_comma));
        }
        for entry in &entries {
            let id = entry
                .ident(0)
                .filter(|id| is_identifier(id))
                .ok_or("Expected an item ID in view.items")?;
            if entry.word(1) != ":" {
                return Err("Expected itemId: { name, visible }");
            }
            let value = entry.slice(2..entry.len());
            let properties = value.options()?;
            if properties
                .keys()
                .any(|key| !matches!(*key, "name" | "visible"))
            {
                return Err("Item properties are name and visible");
            }
            let name = properties
                .get("name")
                .map(|name| {
                    let name: String = serde_json::from_str(name.text())
                        .map_err(|_| "An item name must be a double-quoted string")?;
                    if name.trim().is_empty() || name.contains(['\n', '\r']) {
                        return Err("Enter a name on one line");
                    }
                    Ok(name)
                })
                .transpose()?;
            let visible = match properties.get("visible").map(|v| v.text()) {
                None => None,
                Some("true") => Some(true),
                Some("false") => Some(false),
                _ => return Err("visible must be true or false"),
            };
            let mut removal = entry.span();
            let after = items.items.iter().find(|t| t.span.start >= removal.end);
            let before = items
                .items
                .iter()
                .rev()
                .find(|t| t.span.end <= removal.start);
            if let Some(after) = after.filter(|t| t.token == Token::Comma) {
                removal.end = after.span.end;
            } else if let Some(before) = before.filter(|t| t.token == Token::Comma) {
                removal.start = before.span.start;
            }
            if view
                .items
                .insert(
                    id.into(),
                    Entry {
                        value: ItemView { name, visible },
                        span: value.span(),
                        removal,
                    },
                )
                .is_some()
            {
                return Err("Duplicate item ID in view.items");
            }
        }
        Ok(view)
    }

    pub fn get(&self, id: &str) -> Option<&ItemView> {
        self.items.get(id).map(|entry| &entry.value)
    }

    pub fn visibility_edit(view: Option<&Self>, source: &str, id: &str) -> (Range<usize>, String) {
        Self::edit(view, source, id, |item| {
            item.visible = item.visible.unwrap_or(true).then_some(false)
        })
    }

    pub fn name_edit(
        view: Option<&Self>,
        source: &str,
        id: &str,
        name: &str,
    ) -> Result<(Range<usize>, String), String> {
        let name = name.trim();
        if name.is_empty() || name.contains(['\n', '\r']) {
            return Err("Enter a name on one line.".into());
        }
        Ok(Self::edit(view, source, id, |item| {
            item.name = Some(name.into())
        }))
    }

    pub fn removal(&self, id: &str) -> Option<Range<usize>> {
        Some(self.items.get(id)?.removal.clone())
    }

    fn multiline_insert(&self, source: &str, pair: &str) -> Option<(Range<usize>, String)> {
        let closing = self.object.end - 1;
        let line = source[..closing].rfind('\n')? + 1;
        if line <= self.object.start {
            return None;
        }
        let closing_indent = &source[line..closing];
        if !closing_indent.bytes().all(|b| matches!(b, b' ' | b'\t')) {
            // The object is multiline but its closing brace shares the last item's line.
            let (start, _) = self.last_entry?;
            let indent = line_indent(source, start)?;
            let newline = if source.as_bytes().get(line - 2) == Some(&b'\r') {
                "\r\n"
            } else {
                "\n"
            };
            return Some((
                self.insertion..self.insertion,
                format!(",{newline}{indent}{pair}"),
            ));
        }
        let newline = if source.as_bytes().get(line - 2) == Some(&b'\r') {
            "\r\n"
        } else {
            "\n"
        };
        if !self.has_items_object {
            return Some((
                line..line,
                format!(
                    "{closing_indent}    items: {{{newline}{closing_indent}        {pair}{newline}{closing_indent}    }}{newline}"
                ),
            ));
        }
        let fallback = format!("{closing_indent}    ");
        let indent = self
            .last_entry
            .and_then(|(start, _)| line_indent(source, start))
            .unwrap_or(&fallback);
        let trailing = self.last_entry.is_some_and(|(_, comma)| comma);
        let (start, prefix) = if self.last_entry.is_some() && !trailing {
            // Insert a comma before any end-of-line comment on the previous entry.
            (
                self.insertion,
                format!(",{}", &source[self.insertion..line]),
            )
        } else {
            (line, String::new())
        };
        let comma = if trailing { "," } else { "" };
        Some((
            start..line,
            format!("{prefix}{indent}{pair}{comma}{newline}"),
        ))
    }

    fn edit(
        view: Option<&Self>,
        source: &str,
        id: &str,
        update: impl FnOnce(&mut ItemView),
    ) -> (Range<usize>, String) {
        let entry = view.and_then(|view| view.items.get(id));
        let mut item = entry.map_or_else(ItemView::default, |entry| entry.value.clone());
        update(&mut item);
        let mut fields = Vec::new();
        if let Some(name) = item.name {
            fields.push(format!(
                "name: {}",
                serde_json::to_string(&name).expect("serialize string")
            ));
        }
        if item.visible == Some(false) {
            fields.push("visible: false".to_owned());
        }
        if let Some(entry) = entry
            && fields.is_empty()
        {
            return (entry.removal.clone(), String::new());
        }
        let value = format!("{{ {} }}", fields.join(", "));
        if let Some(entry) = entry {
            return (entry.span.clone(), value);
        }
        let pair = format!("{id}: {value}");
        if let Some(view) = view {
            if let Some(edit) = view.multiline_insert(source, &pair) {
                return edit;
            }
            let text = if !view.has_items_object {
                format!(" items: {{ {pair} }}")
            } else if view.items.is_empty() {
                format!(" {pair} ")
            } else {
                format!(", {pair}")
            };
            (view.insertion..view.insertion, text)
        } else {
            (
                source.len()..source.len(),
                format!("\nview({{ items: {{ {pair} }} }});\n"),
            )
        }
    }
}

fn line_indent(source: &str, offset: usize) -> Option<&str> {
    let line = source[..offset].rfind('\n').map_or(0, |i| i + 1);
    let prefix = &source[line..offset];
    prefix
        .bytes()
        .all(|b| matches!(b, b' ' | b'\t'))
        .then_some(prefix)
}
