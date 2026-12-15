//! Safe recursive-descent math and percentage calculator.

use thiserror::Error;

/// Calculator evaluation errors.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum CalcError {
    #[error("empty expression")]
    Empty,
    #[error("unexpected token: {0}")]
    UnexpectedToken(String),
    #[error("unbalanced parentheses")]
    UnbalancedParens,
    #[error("division by zero")]
    DivisionByZero,
    #[error("invalid numeric literal: {0}")]
    InvalidNumber(String),
    #[error("non-finite result")]
    NonFinite,
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Percent,
    Of,
    LParen,
    RParen,
}

fn tokenize(input: &str) -> Result<Vec<Token>, CalcError> {
    let bytes = input.as_bytes();
    let mut i = 0;
    let mut tokens = Vec::new();

    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch.is_ascii_whitespace() {
            i += 1;
            continue;
        }

        match ch {
            '+' => {
                tokens.push(Token::Plus);
                i += 1;
            }
            '-' => {
                tokens.push(Token::Minus);
                i += 1;
            }
            '*' => {
                tokens.push(Token::Star);
                i += 1;
            }
            '/' => {
                tokens.push(Token::Slash);
                i += 1;
            }
            '^' => {
                tokens.push(Token::Caret);
                i += 1;
            }
            '%' => {
                tokens.push(Token::Percent);
                i += 1;
            }
            '(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            ')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            '0'..='9' | '.' => {
                let start = i;
                if ch == '0'
                    && i + 1 < bytes.len()
                    && (bytes[i + 1] == b'x' || bytes[i + 1] == b'X')
                {
                    i += 2;
                    let hex_start = i;
                    while i < bytes.len() && (bytes[i].is_ascii_hexdigit() || bytes[i] == b'_') {
                        i += 1;
                    }
                    let raw: String = input[hex_start..i].chars().filter(|&c| c != '_').collect();
                    let val = u64::from_str_radix(&raw, 16)
                        .map_err(|_| CalcError::InvalidNumber(input[start..i].to_string()))?;
                    tokens.push(Token::Number(val as f64));
                } else if ch == '0'
                    && i + 1 < bytes.len()
                    && (bytes[i + 1] == b'b' || bytes[i + 1] == b'B')
                {
                    i += 2;
                    let bin_start = i;
                    while i < bytes.len()
                        && (bytes[i] == b'0' || bytes[i] == b'1' || bytes[i] == b'_')
                    {
                        i += 1;
                    }
                    let raw: String = input[bin_start..i].chars().filter(|&c| c != '_').collect();
                    let val = u64::from_str_radix(&raw, 2)
                        .map_err(|_| CalcError::InvalidNumber(input[start..i].to_string()))?;
                    tokens.push(Token::Number(val as f64));
                } else {
                    while i < bytes.len()
                        && (bytes[i].is_ascii_digit() || bytes[i] == b'.' || bytes[i] == b'_')
                    {
                        i += 1;
                    }
                    let raw: String = input[start..i].chars().filter(|&c| c != '_').collect();
                    let val: f64 = raw
                        .parse()
                        .map_err(|_| CalcError::InvalidNumber(raw.clone()))?;
                    tokens.push(Token::Number(val));
                }
            }
            'a'..='z' | 'A'..='Z' => {
                let start = i;
                while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                    i += 1;
                }
                let word = &input[start..i];
                if word.eq_ignore_ascii_case("of") {
                    tokens.push(Token::Of);
                } else {
                    return Err(CalcError::UnexpectedToken(word.to_string()));
                }
            }
            _ => {
                return Err(CalcError::UnexpectedToken(ch.to_string()));
            }
        }
    }

    Ok(tokens)
}

#[derive(Debug, Clone, Copy)]
struct EvalValue {
    val: f64,
    is_percent: bool,
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(tokens: &'a [Token]) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn bump(&mut self) -> Option<&Token> {
        let tok = self.tokens.get(self.pos)?;
        self.pos += 1;
        Some(tok)
    }

    fn parse_expr(&mut self) -> Result<EvalValue, CalcError> {
        let mut lhs = self.parse_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Plus => {
                    self.bump();
                    let rhs = self.parse_term()?;
                    let rhs_val = if rhs.is_percent {
                        lhs.val * rhs.val
                    } else {
                        rhs.val
                    };
                    lhs = EvalValue {
                        val: lhs.val + rhs_val,
                        is_percent: false,
                    };
                }
                Token::Minus => {
                    self.bump();
                    let rhs = self.parse_term()?;
                    let rhs_val = if rhs.is_percent {
                        lhs.val * rhs.val
                    } else {
                        rhs.val
                    };
                    lhs = EvalValue {
                        val: lhs.val - rhs_val,
                        is_percent: false,
                    };
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_term(&mut self) -> Result<EvalValue, CalcError> {
        let mut lhs = self.parse_power()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Star | Token::Of => {
                    self.bump();
                    let rhs = self.parse_power()?;
                    lhs = EvalValue {
                        val: lhs.val * rhs.val,
                        is_percent: false,
                    };
                }
                Token::Slash => {
                    self.bump();
                    let rhs = self.parse_power()?;
                    if rhs.val == 0.0 {
                        return Err(CalcError::DivisionByZero);
                    }
                    lhs = EvalValue {
                        val: lhs.val / rhs.val,
                        is_percent: false,
                    };
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_power(&mut self) -> Result<EvalValue, CalcError> {
        let base = self.parse_unary()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.bump();
            let exp = self.parse_power()?;
            Ok(EvalValue {
                val: base.val.powf(exp.val),
                is_percent: false,
            })
        } else {
            Ok(base)
        }
    }

    fn parse_unary(&mut self) -> Result<EvalValue, CalcError> {
        match self.peek() {
            Some(Token::Plus) => {
                self.bump();
                self.parse_unary()
            }
            Some(Token::Minus) => {
                self.bump();
                let inner = self.parse_unary()?;
                Ok(EvalValue {
                    val: -inner.val,
                    is_percent: inner.is_percent,
                })
            }
            _ => self.parse_postfix(),
        }
    }

    fn parse_postfix(&mut self) -> Result<EvalValue, CalcError> {
        let mut val = self.parse_primary()?;
        while matches!(self.peek(), Some(Token::Percent)) {
            self.bump();
            val = EvalValue {
                val: val.val / 100.0,
                is_percent: true,
            };
        }
        Ok(val)
    }

    fn parse_primary(&mut self) -> Result<EvalValue, CalcError> {
        match self.bump() {
            Some(Token::Number(n)) => Ok(EvalValue {
                val: *n,
                is_percent: false,
            }),
            Some(Token::LParen) => {
                let inner = self.parse_expr()?;
                match self.bump() {
                    Some(Token::RParen) => Ok(EvalValue {
                        val: inner.val,
                        is_percent: false,
                    }),
                    _ => Err(CalcError::UnbalancedParens),
                }
            }
            Some(other) => Err(CalcError::UnexpectedToken(format!("{other:?}"))),
            None => Err(CalcError::UnexpectedToken("end of input".to_string())),
        }
    }
}

/// Evaluates a math expression (optionally prefixed with `=`) and returns the numeric value.
pub fn evaluate(input: &str) -> Result<f64, CalcError> {
    let expr = input
        .trim()
        .strip_prefix('=')
        .unwrap_or(input.trim())
        .trim();
    if expr.is_empty() {
        return Err(CalcError::Empty);
    }
    let tokens = tokenize(expr)?;
    if tokens.is_empty() {
        return Err(CalcError::Empty);
    }
    let mut parser = Parser::new(&tokens);
    let result = parser.parse_expr()?;
    if parser.pos < tokens.len() {
        let remaining = &tokens[parser.pos];
        if matches!(remaining, Token::RParen) {
            return Err(CalcError::UnbalancedParens);
        }
        return Err(CalcError::UnexpectedToken(format!("{remaining:?}")));
    }
    if !result.val.is_finite() {
        return Err(CalcError::NonFinite);
    }
    Ok(result.val)
}

/// Formats a floating-point result cleanly without trailing `.0` or IEEE-754 noise.
#[must_use]
pub fn format_result(value: f64) -> String {
    if !value.is_finite() {
        return "NaN".to_string();
    }
    // Round to 10 significant fractional digits to clean up `0.1 + 0.2` -> `0.3`.
    let rounded = (value * 1e10).round() / 1e10;
    let normalized = if rounded == 0.0 { 0.0 } else { rounded };
    if normalized.fract() == 0.0 && normalized.abs() < 1e15 {
        format!("{normalized:.0}")
    } else {
        let s = format!("{normalized:.10}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// Evaluates `input` if it is an explicit `=` query or a pure arithmetic expression.
#[must_use]
pub fn try_eval_query(input: &str) -> Option<(String, String)> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    let explicit = trimmed.starts_with('=');
    let expr = trimmed.strip_prefix('=').unwrap_or(trimmed).trim();

    if !explicit {
        // Without leading `=`, require at least one operator/paren/prefix so plain numbers
        // like "2024" don't trigger the calculator.
        let has_op = expr.contains(['+', '-', '*', '/', '^', '%', '('])
            || expr.starts_with("0x")
            || expr.starts_with("0X")
            || expr.starts_with("0b")
            || expr.starts_with("0B");
        if !has_op {
            return None;
        }
    }

    let val = evaluate(trimmed).ok()?;
    Some((expr.to_string(), format_result(val)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_basic_and_precedence() {
        assert_eq!(format_result(evaluate("= (2 + 3) * 4").unwrap()), "20");
        assert_eq!(format_result(evaluate("2^3^2").unwrap()), "512");
        assert_eq!(format_result(evaluate("-5 + 12 / 3").unwrap()), "-1");
        assert_eq!(format_result(evaluate("0.1 + 0.2").unwrap()), "0.3");
    }

    #[test]
    fn evaluates_percentages() {
        assert_eq!(format_result(evaluate("=18% of 240").unwrap()), "43.2");
        assert_eq!(format_result(evaluate("=200 + 15%").unwrap()), "230");
        assert_eq!(format_result(evaluate("=200 - 15%").unwrap()), "170");
    }

    #[test]
    fn evaluates_hex_and_bin_literals() {
        assert_eq!(format_result(evaluate("=0xFF + 1").unwrap()), "256");
        assert_eq!(format_result(evaluate("=0b1010 * 3").unwrap()), "30");
    }

    #[test]
    fn handles_errors_safely() {
        assert_eq!(evaluate("=10 / 0"), Err(CalcError::DivisionByZero));
        assert_eq!(evaluate("=(2 + 3"), Err(CalcError::UnbalancedParens));
        assert_eq!(evaluate("="), Err(CalcError::Empty));
        assert!(try_eval_query("2024").is_none());
        assert_eq!(
            try_eval_query("18% of 240"),
            Some(("18% of 240".to_string(), "43.2".to_string()))
        );
    }
}
