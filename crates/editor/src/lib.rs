#![forbid(unsafe_code)]

use scadence_language::Diagnostic;

#[derive(Clone, Debug, Default)]
pub struct Document {
    text: String,
    revision: u64,
    diagnostics: Vec<Diagnostic>,
}

impl Document {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn replace_text(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    pub fn set_diagnostics(&mut self, diagnostics: Vec<Diagnostic>) {
        self.diagnostics = diagnostics;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacing_text_advances_the_revision() {
        let mut document = Document::new("cube(10);");
        document.replace_text("sphere(5);");
        assert_eq!(document.revision(), 1);
        assert_eq!(document.text(), "sphere(5);");
    }
}
