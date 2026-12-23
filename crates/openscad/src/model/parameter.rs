use super::*;

#[derive(Debug)]
pub struct Parameter {
    pub binding: String,
    pub label: String,
    pub description: Option<String>,
    pub literal: Range<usize>,
    pub step: Option<f64>,
    value: f64,
    min: Option<f64>,
    max: Option<f64>,
}

impl Parameter {
    pub(super) fn read(binding: &str, rhs: Tokens<'_>) -> Result<Self, &'static str> {
        let args = rhs.slice(1..rhs.len()).list("(", ")")?;
        let [default, rest @ ..] = args.as_slice() else {
            return Err("Expected parameter(defaultValue, { label, description, min, max, step })");
        };
        let options = match rest {
            [] => BTreeMap::new(),
            [options] => options.options()?,
            _ => return Err("Expected at most one parameter options object"),
        };
        if options
            .keys()
            .any(|key| !matches!(*key, "label" | "description" | "min" | "max" | "step"))
        {
            return Err("Unknown parameter option");
        }
        let number = |name| options.get(name).map(|tokens| literal(*tokens)).transpose();
        let parameter = Self {
            binding: binding.into(),
            label: options.get("label").map_or_else(
                || Ok(binding.into()),
                |tokens| {
                    serde_json::from_str(tokens.text())
                        .map_err(|_| "A parameter label must be a double-quoted string")
                },
            )?,
            description: options
                .get("description")
                .map(|tokens| {
                    serde_json::from_str(tokens.text())
                        .map_err(|_| "A parameter description must be a double-quoted string")
                })
                .transpose()?,
            literal: default.span(),
            value: literal(*default)?,
            min: number("min")?,
            max: number("max")?,
            step: number("step")?,
        };
        if parameter
            .min
            .zip(parameter.max)
            .is_some_and(|(lo, hi)| lo > hi)
        {
            return Err("Parameter minimum must not exceed its maximum");
        }
        if parameter.step.is_some_and(|step| step <= 0.) {
            return Err("Parameter step must be positive");
        }
        parameter.validate(parameter.value)?;
        Ok(parameter)
    }

    /// Return a normalized replacement, or None if the value has not changed.
    pub fn edit(&self, input: &str) -> Result<Option<String>, String> {
        let input = input.trim();
        let items = lex(input).map_err(|_| "Enter a finite numeric literal")?;
        let tokens = Tokens {
            source: input,
            items: &items,
        };
        if tokens.text() != input {
            return Err("Enter a finite numeric literal".into());
        }
        let value = literal(tokens)?;
        self.validate(value)?;
        Ok((value != self.value).then(|| value.to_string()))
    }

    /// Move one increment from the committed value, or None at a bound.
    pub fn stepped(&self, increase: bool) -> Option<String> {
        let step = self.step?;
        let base = self.min.unwrap_or(0.);
        let index = ((self.value - base) / step).round() + if increase { 1. } else { -1. };
        // Present decimal steps such as 0.1 without binary rounding tails.
        let decimals = |n: f64| {
            n.to_string()
                .split_once('.')
                .map_or(0, |(_, fraction)| fraction.len())
        };
        let precision = decimals(step).max(decimals(base));
        let next = step.mul_add(index, base);
        let value: f64 = format!("{next:.precision$}").parse().ok()?;
        if !value.is_finite()
            || (increase && value <= self.value)
            || (!increase && value >= self.value)
        {
            return None;
        }
        self.validate(value).ok()?;
        Some(value.to_string())
    }

    fn validate(&self, value: f64) -> Result<(), &'static str> {
        if self.min.is_some_and(|min| value < min) {
            return Err("Value is below the minimum");
        }
        if self.max.is_some_and(|max| value > max) {
            return Err("Value is above the maximum");
        }
        if let Some(step) = self.step {
            let increments = (value - self.min.unwrap_or(0.)) / step;
            let tolerance = (8. * f64::EPSILON * increments.abs().max(1.)).min(1e-7);
            if !increments.is_finite() || (increments - increments.round()).abs() > tolerance {
                return Err("Value must match the declared step");
            }
        }
        Ok(())
    }
}

fn literal(tokens: Tokens<'_>) -> Result<f64, &'static str> {
    let error = "Expected a finite numeric literal";
    let value = match tokens.items {
        [number] => match number.token {
            Token::Number(value) => value,
            _ => return Err(error),
        },
        [sign, number] => match (&sign.token, &number.token) {
            (Token::Minus, Token::Number(value)) => -*value,
            (Token::Plus, Token::Number(value)) => *value,
            _ => return Err(error),
        },
        _ => return Err(error),
    };
    // Keep the source span replaceable as a single literal, without swallowing comments.
    if !value.is_finite() || tokens.text().parse::<f64>().is_err() {
        return Err(error);
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_only_explicit_literals_in_source_order() {
        let source = format!(
            "{HEADER}\nconst z = parameter(-0.2, {{ label: \"Size\", min: -0.5, max: 1, step: 0.1 }});\nconst a = parameter(5);\nconst parameter = 2;\nconst width = parameter * (a + z);\nconst body = box({{ size: [width, 1, 1] }});"
        );
        let model = super::super::read(&source).unwrap();
        let [size, plain] = model.exposed_parameters.as_slice() else {
            panic!("expected two parameters")
        };
        assert_eq!(
            (&*size.label, &source[size.literal.clone()], &*plain.label),
            ("Size", "-0.2", "a")
        );
        assert_eq!(size.edit("0.3"), Ok(Some("0.3".into())));
        assert_eq!(size.edit("-0.20"), Ok(None));
        for invalid in ["1.1", "-0.6", "0.31", "1 + 0", "NaN", "0.3 // comment", ""] {
            assert!(size.edit(invalid).is_err(), "{invalid}");
        }
        let preview = crate::render_model(&source, None).result.unwrap();
        let max_x = preview.bodies[0]
            .1
            .positions
            .iter()
            .map(|p| p[0])
            .reduce(f32::max)
            .unwrap();
        assert!((max_x - 9.6).abs() < 1e-5);
        assert_eq!(model.features.len(), 1);
    }

    #[test]
    fn steps_respect_fractional_bounds_and_optional_description() {
        let source = format!(
            "{HEADER}\nconst a = parameter(0.2, {{ description: \"A fraction\", min: 0.1, max: 0.3, step: 0.1 }});\nconst b = parameter(2);"
        );
        let model = super::super::read(&source).unwrap();
        let [a, b] = model.exposed_parameters.as_slice() else {
            panic!("expected two parameters")
        };
        assert_eq!(a.description.as_deref(), Some("A fraction"));
        assert_eq!(a.stepped(true).as_deref(), Some("0.3"));
        assert_eq!(a.stepped(false).as_deref(), Some("0.1"));
        assert!(b.stepped(true).is_none());
        let capped =
            super::super::read(&source.replacen("parameter(0.2", "parameter(0.3", 1)).unwrap();
        assert!(capped.exposed_parameters[0].stepped(true).is_none());
    }

    #[test]
    fn rejects_invalid_declarations() {
        for call in [
            "parameter()",
            "parameter(1+2)",
            "parameter(1e999)",
            "parameter(1, { step: 0 })",
            "parameter(1, { min: 2, max: 0 })",
            "parameter(0, { min: 1 })",
            "parameter(3, { max: 2 })",
            "parameter(3, { step: 2 })",
            "parameter(2, { step: 2, min: 1 })",
            "parameter(2, { min: 1+0 })",
            "parameter(1, { label: 1 })",
            "parameter(1, { description: 1 })",
            "parameter(1, { unit: 1 })",
            "parameter(1, { step: 1, step: 2 })",
        ] {
            assert!(
                super::super::read(&format!("{HEADER}\nconst a = {call};")).is_err(),
                "{call}"
            );
        }
    }
}
