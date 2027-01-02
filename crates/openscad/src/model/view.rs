use super::*;
use serde_json::Value;

mod studio;
pub use studio::{
    LightPreset, MaterialPreset, StudioCamera, StudioColor, StudioLighting, StudioMaterial,
    StudioResolution, StudioSettings,
};

#[derive(Clone, Debug, Default)]
pub(super) struct ItemView {
    pub name: Option<String>,
    pub visible: Option<bool>,
    pub material: Option<StudioMaterial>,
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
    pub studio: Option<StudioSettings>,
    root: Range<usize>,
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
            studio: fields
                .get("studio")
                .map(|value| {
                    let settings: StudioSettings = studio::read(*value, "Invalid Studio settings")?;
                    settings.validate()?;
                    Ok(settings)
                })
                .transpose()?,
            root: object.span(),
            object: object.span(),
            last_entry: None,
            items: BTreeMap::new(),
            insertion: object.items[0].span.end,
            has_items_object: false,
        };
        if fields.keys().any(|key| !matches!(*key, "items" | "studio")) {
            return Err("Expected view({ items: { ... }, studio: { ... } })");
        }
        let Some(items) = fields.get("items") else {
            return Ok(view);
        };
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
                return Err("Expected itemId: { name, visible, material }");
            }
            let value = entry.slice(2..entry.len());
            let properties = value.options()?;
            if properties
                .keys()
                .any(|key| !matches!(*key, "name" | "visible" | "material"))
            {
                return Err("Item properties are name, visible and material");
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
            let material = properties
                .get("material")
                .map(|value| {
                    let material: StudioMaterial = studio::read(*value, "Invalid Studio material")?;
                    material.validate()?;
                    Ok(material)
                })
                .transpose()?;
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
                        value: ItemView {
                            name,
                            visible,
                            material,
                        },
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

    pub fn material_edit(
        view: Option<&Self>,
        source: &str,
        id: &str,
        after: Option<StudioMaterial>,
    ) -> Result<(Range<usize>, String), String> {
        if let Some(material) = &after {
            material.validate()?;
        }
        let before = view
            .and_then(|view| view.get(id))
            .and_then(|item| item.material);
        source_edit(view, source, &["items", id, "material"], before, after)
    }

    pub fn studio_edit(
        view: Option<&Self>,
        source: &str,
        settings: &StudioSettings,
    ) -> Result<(Range<usize>, String), String> {
        settings.validate()?;
        let before = view.and_then(|view| view.studio.as_ref());
        source_edit(view, source, &["studio"], before, Some(settings))
    }

    pub fn deletion_edit(&self, source: &str, id: &str) -> Option<(Range<usize>, String)> {
        if let Some(settings) = &self.studio
            && (settings.hidden_items.contains(id) || settings.shown_items.contains(id))
        {
            let mut next = settings.clone();
            next.hidden_items.remove(id);
            next.shown_items.remove(id);
            let (span, view) =
                Self::studio_edit(Some(self), source, &next).expect("valid Studio settings");
            let view = patch_object(&view, &["items", id], None, None).expect("valid view items");
            return Some((span, view));
        }
        Some((self.items.get(id)?.removal.clone(), String::new()))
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
        if let Some(entry) = entry
            && item.material.is_some()
        {
            let mut value = source[entry.span.clone()].to_owned();
            if item.name != entry.value.name {
                value = patch_object(
                    &value,
                    &["name"],
                    None,
                    item.name.map(Value::String).as_ref(),
                )
                .expect("valid item object");
            }
            if item.visible != entry.value.visible {
                value = patch_object(
                    &value,
                    &["visible"],
                    None,
                    item.visible.map(Value::Bool).as_ref(),
                )
                .expect("valid item object");
            }
            return (entry.span.clone(), value);
        }
        let mut fields = Vec::new();
        if let Some(name) = &item.name {
            fields.push(format!(
                "name: {}",
                serde_json::to_string(name).expect("serialize string")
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
            if !view.has_items_object && view.studio.is_some() {
                let root = view.root.clone();
                let mut properties = serde_json::Map::new();
                if let Some(name) = item.name {
                    properties.insert("name".into(), Value::String(name));
                }
                if let Some(visible) = item.visible {
                    properties.insert("visible".into(), Value::Bool(visible));
                }
                let items = Value::Object(
                    [(id.to_owned(), Value::Object(properties))]
                        .into_iter()
                        .collect(),
                );
                let text = patch_object(&source[root.clone()], &["items"], None, Some(&items))
                    .expect("valid view object");
                return (root, text);
            }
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

fn source_edit<T: serde::Serialize>(
    view: Option<&View>,
    source: &str,
    path: &[&str],
    before: Option<T>,
    after: Option<T>,
) -> Result<(Range<usize>, String), String> {
    let before = before
        .map(serde_json::to_value)
        .transpose()
        .map_err(|e| e.to_string())?;
    let after = after
        .map(serde_json::to_value)
        .transpose()
        .map_err(|e| e.to_string())?;
    if before == after {
        return Ok((source.len()..source.len(), String::new()));
    }
    if let Some(view) = view {
        let root = view.root.clone();
        let value = patch_object(&source[root.clone()], path, before.as_ref(), after.as_ref())?;
        Ok((root, value))
    } else {
        let value = patch_object("{}", path, None, after.as_ref())?;
        Ok((source.len()..source.len(), format!("\nview({value});\n")))
    }
}

// Change the value or list of properties in place; keep the surrounding source spelling and comments.
fn patch_object(
    source: &str,
    path: &[&str],
    before: Option<&Value>,
    after: Option<&Value>,
) -> Result<String, String> {
    let (key, rest) = path.split_first().ok_or("Missing view property")?;
    if !is_identifier(key) {
        return Err("Invalid view property ID".into());
    }
    let tokens = lex(source).map_err(|e| e.to_string())?;
    let object = Tokens {
        source,
        items: &tokens,
    };
    let parts = object.list("{", "}")?;
    let mut result = source.to_owned();
    if let Some(part) = parts.iter().find(|part| part.ident(0) == Some(key)) {
        let value = part.slice(2..part.len());
        if rest.is_empty() && after.is_none() {
            let span = part.span();
            // Remove the adjacent comma separately so intervening comments survive.
            let comma = tokens
                .iter()
                .find(|t| t.span.start >= span.end)
                .filter(|t| t.token == Token::Comma)
                .or_else(|| {
                    tokens
                        .iter()
                        .rev()
                        .find(|t| t.span.end <= span.start)
                        .filter(|t| t.token == Token::Comma)
                });
            if let Some(comma) = comma.filter(|comma| comma.span.start > span.start) {
                result.replace_range(comma.span.clone(), "");
            }
            result.replace_range(span.clone(), "");
            if let Some(comma) = comma.filter(|comma| comma.span.start < span.start) {
                result.replace_range(comma.span.clone(), "");
            }
        } else {
            let replacement = if !rest.is_empty() {
                patch_object(value.text(), rest, before, after)?
            } else if let (Some(Value::Object(before)), Some(Value::Object(after))) =
                (before, after)
            {
                let mut patched = value.text().to_owned();
                for key in before.keys().chain(after.keys()).collect::<BTreeSet<_>>() {
                    if before.get(key) != after.get(key) {
                        patched = patch_object(&patched, &[key], before.get(key), after.get(key))?;
                    }
                }
                patched
            } else {
                notation(after.expect("non-removal"))
            };
            result.replace_range(value.span(), &replacement);
        }
    } else if let Some(after) = after {
        let value = if rest.is_empty() {
            notation(after)
        } else {
            patch_object("{}", rest, None, Some(after))?
        };
        let close = tokens.last().ok_or("Missing view object")?.span.start;
        let last = parts.last().map(|part| part.span().end);
        let comma = tokens
            .iter()
            .rev()
            .nth(1)
            .is_some_and(|t| t.token == Token::Comma);
        if let Some(line) = source[..close].rfind('\n').map(|i| i + 1)
            && let Some(indent) = line_indent(source, close)
        {
            let newline = if source.as_bytes().get(line.saturating_sub(2)) == Some(&b'\r') {
                "\r\n"
            } else {
                "\n"
            };
            let fallback = format!("{indent}    ");
            let indent = parts
                .last()
                .and_then(|part| line_indent(source, part.span().start))
                .unwrap_or(&fallback);
            result.insert_str(line, &format!("{indent}{key}: {value}{newline}"));
            if let Some(last) = last.filter(|_| !comma) {
                result.insert(last, ',');
            }
        } else if let Some(last) = last {
            let insertion = if comma {
                tokens[tokens.len() - 2].span.end
            } else {
                last
            };
            result.insert_str(
                insertion,
                &format!("{} {key}: {value}", if comma { "" } else { "," }),
            );
        } else {
            result.insert_str(close, &format!(" {key}: {value} "));
        }
    }
    Ok(result)
}

fn notation(value: &Value) -> String {
    if let Value::Object(fields) = value {
        let body = fields
            .iter()
            .map(|(key, value)| format!("{key}: {}", notation(value)))
            .collect::<Vec<_>>()
            .join(", ");
        format!("{{{body}}}")
    } else {
        value.to_string()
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

#[cfg(test)]
mod tests {
    use super::*;

    const GEOMETRY: &str = "// scadence-model:1\nconst part = box({ size: [10, 10, 10] });\n";

    #[test]
    fn studio_view_defaults_and_rejects_bad_values() {
        let source = format!("{GEOMETRY}view({{ studio: {{}} }});");
        assert_eq!(
            super::super::read(&source)
                .unwrap()
                .studio_settings()
                .unwrap(),
            &StudioSettings::default()
        );
        for view in [
            "studio: { resolution: \"42p\" }",
            "studio: { hiddenItems: [\"part\"], shownItems: [\"part\"] }",
            "studio: { lighting: { brightness: 3 } }",
            "items: { part: { material: { color: \"not-a-color\" } } }",
            "items: { part: { material: { transparency: -1 } } }",
        ] {
            assert!(
                super::super::read(&format!("{GEOMETRY}view({{{view}}});")).is_err(),
                "{view}"
            );
        }
    }

    #[test]
    fn studio_edits_keep_comments_and_adjacent_modeling_fields() {
        let mut source = format!(
            "{GEOMETRY}view({{\n    items: {{ part: {{ name: \"Sample\", /* keep note */ visible: false, material: {{ color: \"#AABBCC\", /* keep finish */ roughness: 0.6 }} }} }},\n    studio: {{ lighting: {{ /* keep light */ brightness: 1.6 }}, resolution: \"1080p\" }}\n}});"
        );
        let model = super::super::read(&source).unwrap();
        let material = StudioMaterial {
            roughness: Some(0.7),
            ..model.studio_material("part").unwrap()
        };
        let (range, value) = model
            .studio_material_edit(&source, "part", Some(material))
            .unwrap();
        source.replace_range(range, &value);
        let model = super::super::read(&source).unwrap();
        let mut shot = model.studio_settings().unwrap().clone();
        shot.lighting.brightness = Some(2.0);
        shot.resolution = StudioResolution::Uhd;
        let (range, value) = model.studio_edit(&source, &shot).unwrap();
        source.replace_range(range, &value);
        let model = super::super::read(&source).unwrap();
        assert_eq!(model.studio_material("part"), Some(material));
        assert_eq!(model.studio_settings(), Some(&shot));
        assert!(source.starts_with(GEOMETRY));
        for text in [
            "name: \"Sample\"",
            "/* keep note */ visible: false",
            "/* keep finish */ roughness:",
            "/* keep light */ brightness:",
        ] {
            assert!(source.contains(text), "{source}");
        }
        let (range, value) = model.studio_material_edit(&source, "part", None).unwrap();
        source.replace_range(range, &value);
        let model = super::super::read(&source).unwrap();
        assert!(model.studio_material("part").is_none());
        assert_eq!(model.studio_settings(), Some(&shot));
        assert!(model.feature("part").unwrap().body.hidden);
    }

    #[test]
    fn deleting_a_solid_cleans_overrides_and_does_not_retarget() {
        let source = format!(
            "{GEOMETRY}const other = box({{ size: [5, 5, 5] }});\nview({{ items: {{ part: {{ name: \"Sample\", material: {{ color: \"#AABBCC\" }} }}, other: {{ name: \"Other\" }} }}, studio: {{ hiddenItems: [\"part\"], shownItems: [\"other\"] }} }});"
        );
        let model = super::super::read(&source).unwrap();
        let feature = model.feature("part").unwrap();
        // A manual source deletion may leave the metadata orphaned. It never follows the next body.
        let mut manually_deleted = source.clone();
        manually_deleted.replace_range(feature.declaration.clone(), "");
        let orphaned = super::super::read(&manually_deleted).unwrap();
        assert!(orphaned.studio_material("other").is_none());
        let (range, value) = model.deletion_edit(&source, feature.declaration.clone(), "part");
        let mut deleted = source;
        deleted.replace_range(range, &value);
        let parsed = super::super::read(&deleted).unwrap();
        assert!(parsed.studio_material("part").is_none());
        assert!(parsed.studio_settings().unwrap().hidden_items.is_empty());
        assert!(
            parsed
                .studio_settings()
                .unwrap()
                .shown_items
                .contains("other")
        );
        assert_eq!(parsed.feature("other").unwrap().body.name, "Other");
    }

    #[test]
    fn adding_modeling_metadata_to_a_studio_only_view_keeps_the_shot() {
        let mut source = format!("{GEOMETRY}view({{ studio: {{ resolution: \"4K\" }} }});");
        let model = super::super::read(&source).unwrap();
        let (range, value) = model.name_edit(&source, "part", "Named part").unwrap();
        source.replace_range(range, &value);
        let parsed = super::super::read(&source).unwrap();
        assert_eq!(parsed.studio_settings(), model.studio_settings());
        assert_eq!(parsed.feature("part").unwrap().body.name, "Named part");
    }
}
