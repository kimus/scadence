//! Numeric expressions in the Scadence source language (no geometry evaluator).
use super::{SpannedToken, Token, lex};

pub(crate) fn evaluate(text: &str, resolve: impl Fn(&str) -> Option<f64>) -> Option<f64> {
    parse(&lex(text).ok()?, resolve).filter(|number| number.is_finite())
}

pub(super) fn parse(tokens: &[SpannedToken], resolve: impl Fn(&str) -> Option<f64>) -> Option<f64> {
    type Input<'a> = std::iter::Peekable<std::slice::Iter<'a, SpannedToken>>;
    fn expr(
        input: &mut Input<'_>,
        resolve: &impl Fn(&str) -> Option<f64>,
        min: u8,
        depth: u8,
    ) -> Option<f64> {
        if depth == 64 {
            return None;
        }
        let recurse = |input: &mut Input<'_>, min| expr(input, resolve, min, depth + 1);
        let mut lhs = match &input.next()?.token {
            Token::Number(n) => *n,
            Token::Ident(name) => resolve(name)?,
            Token::Plus => recurse(input, 3)?,
            Token::Minus => -recurse(input, 3)?,
            Token::LParen => {
                let value = recurse(input, 1)?;
                if !matches!(input.next()?.token, Token::RParen) {
                    return None;
                }
                value
            }
            _ => return None,
        };
        while let Some(next) = input.peek() {
            let precedence = match next.token {
                Token::Plus | Token::Minus => 1,
                Token::Star | Token::Slash | Token::Percent => 2,
                _ => break,
            };
            if precedence < min {
                break;
            }
            let op = &input.next()?.token;
            let rhs = recurse(input, precedence + 1)?;
            lhs = match op {
                Token::Plus => lhs + rhs,
                Token::Minus => lhs - rhs,
                Token::Star => lhs * rhs,
                Token::Slash => lhs / rhs,
                Token::Percent => lhs % rhs,
                _ => unreachable!(),
            };
        }
        Some(lhs)
    }
    let mut input = tokens.iter().peekable();
    let result = expr(&mut input, &resolve, 1, 0)?;
    input.next().is_none().then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_operators_and_refuses_incomplete_or_nonfinite_results() {
        let evaluate = |text| evaluate(text, |name| (name == "width").then_some(20.));
        assert_eq!(evaluate("(width - 4) / 2 + -3 * (5 % 2)"), Some(5.));
        assert_eq!(evaluate("12 / 3 / 2"), Some(2.));
        for invalid in ["1 / 0", "1 2", "(1 + 2", "other + 2", "1 +"] {
            assert_eq!(evaluate(invalid), None, "{invalid}");
        }
    }
}
