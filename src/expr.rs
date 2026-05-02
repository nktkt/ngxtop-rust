use crate::log_parser::{FieldValue, Record};
use crate::{boxed_error, NgxResult};

pub fn eval_pre_filter(expr: &str, line: &str) -> NgxResult<bool> {
    eval_expr(expr, &|name| {
        if name == "line" {
            Some(FieldValue::Text(line.to_string()))
        } else {
            None
        }
    })
}

pub fn eval_record_filter(expr: &str, record: &Record) -> NgxResult<bool> {
    eval_expr(expr, &|name| record.get(name).cloned())
}

fn eval_expr(expr: &str, resolve: &dyn Fn(&str) -> Option<FieldValue>) -> NgxResult<bool> {
    let tokens = Lexer::new(expr).lex()?;
    let mut parser = Parser::new(tokens, resolve);
    let value = parser.parse_expression()?;
    parser.expect_end()?;
    Ok(value.truthy())
}

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Number(f64),
    Text(String),
    Bool(bool),
    Null,
}

impl Value {
    fn from_field(value: FieldValue) -> Self {
        match value {
            FieldValue::Int(value) => Value::Number(value as f64),
            FieldValue::Float(value) => Value::Number(value),
            FieldValue::Text(value) => Value::Text(value),
            FieldValue::Null => Value::Null,
        }
    }

    fn truthy(&self) -> bool {
        match self {
            Value::Number(value) => *value != 0.0,
            Value::Text(value) => !value.is_empty() && value != "-" && value != "0",
            Value::Bool(value) => *value,
            Value::Null => false,
        }
    }

    fn as_number(&self) -> Option<f64> {
        match self {
            Value::Number(value) => Some(*value),
            Value::Text(value) => value.parse().ok(),
            Value::Bool(value) => Some(if *value { 1.0 } else { 0.0 }),
            Value::Null => None,
        }
    }

    fn into_text(self) -> String {
        match self {
            Value::Number(value) if value.fract() == 0.0 => format!("{value:.0}"),
            Value::Number(value) => value.to_string(),
            Value::Text(value) => value,
            Value::Bool(value) => value.to_string(),
            Value::Null => String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Ident(String),
    Number(f64),
    String(String),
    LParen,
    RParen,
    Comma,
    Dot,
    Plus,
    Minus,
    Star,
    Slash,
    FloorDiv,
    Percent,
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
    And,
    Or,
    Not,
    In,
    Is,
    True,
    False,
    None,
    End,
}

struct Lexer<'a> {
    input: &'a str,
    pos: usize,
}

impl<'a> Lexer<'a> {
    fn new(input: &'a str) -> Self {
        Self { input, pos: 0 }
    }

    fn lex(mut self) -> NgxResult<Vec<Token>> {
        let mut tokens = Vec::new();
        while let Some(ch) = self.peek() {
            match ch {
                ch if ch.is_whitespace() => {
                    self.bump();
                }
                '(' => {
                    self.bump();
                    tokens.push(Token::LParen);
                }
                ')' => {
                    self.bump();
                    tokens.push(Token::RParen);
                }
                ',' => {
                    self.bump();
                    tokens.push(Token::Comma);
                }
                '.' => {
                    self.bump();
                    tokens.push(Token::Dot);
                }
                '+' => {
                    self.bump();
                    tokens.push(Token::Plus);
                }
                '-' => {
                    self.bump();
                    tokens.push(Token::Minus);
                }
                '*' => {
                    self.bump();
                    tokens.push(Token::Star);
                }
                '/' => {
                    self.bump();
                    if self.consume('/') {
                        tokens.push(Token::FloorDiv);
                    } else {
                        tokens.push(Token::Slash);
                    }
                }
                '%' => {
                    self.bump();
                    tokens.push(Token::Percent);
                }
                '=' => {
                    self.bump();
                    if self.consume('=') {
                        tokens.push(Token::Eq);
                    } else {
                        return Err(boxed_error("use == for equality comparisons"));
                    }
                }
                '!' => {
                    self.bump();
                    if self.consume('=') {
                        tokens.push(Token::Ne);
                    } else {
                        return Err(boxed_error("use != for inequality comparisons"));
                    }
                }
                '>' => {
                    self.bump();
                    if self.consume('=') {
                        tokens.push(Token::Ge);
                    } else {
                        tokens.push(Token::Gt);
                    }
                }
                '<' => {
                    self.bump();
                    if self.consume('=') {
                        tokens.push(Token::Le);
                    } else {
                        tokens.push(Token::Lt);
                    }
                }
                '\'' | '"' => tokens.push(Token::String(self.lex_string()?)),
                ch if ch.is_ascii_digit() => tokens.push(Token::Number(self.lex_number()?)),
                ch if is_ident_start(ch) => tokens.push(self.lex_ident()),
                _ => {
                    return Err(boxed_error(format!(
                        "unexpected character in expression: {ch}"
                    )))
                }
            }
        }
        tokens.push(Token::End);
        Ok(tokens)
    }

    fn lex_string(&mut self) -> NgxResult<String> {
        let quote = self.bump().expect("quote");
        let mut value = String::new();
        let mut escaped = false;

        while let Some(ch) = self.bump() {
            if escaped {
                value.push(match ch {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    other => other,
                });
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == quote {
                return Ok(value);
            } else {
                value.push(ch);
            }
        }

        Err(boxed_error("unterminated string literal in expression"))
    }

    fn lex_number(&mut self) -> NgxResult<f64> {
        let start = self.pos;
        while self.peek().is_some_and(|ch| ch.is_ascii_digit()) {
            self.bump();
        }
        if self.peek() == Some('.') {
            self.bump();
            while self.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                self.bump();
            }
        }
        self.input[start..self.pos]
            .parse()
            .map_err(|error| boxed_error(format!("invalid number literal: {error}")))
    }

    fn lex_ident(&mut self) -> Token {
        let start = self.pos;
        self.bump();
        while self.peek().is_some_and(is_ident_continue) {
            self.bump();
        }

        match &self.input[start..self.pos] {
            "and" => Token::And,
            "or" => Token::Or,
            "not" => Token::Not,
            "in" => Token::In,
            "is" => Token::Is,
            "True" | "true" => Token::True,
            "False" | "false" => Token::False,
            "None" | "none" | "null" => Token::None,
            ident => Token::Ident(ident.to_string()),
        }
    }

    fn peek(&self) -> Option<char> {
        self.input[self.pos..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn consume(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.bump();
            true
        } else {
            false
        }
    }
}

struct Parser<'a, 'b> {
    tokens: Vec<Token>,
    pos: usize,
    resolve: &'a dyn Fn(&str) -> Option<FieldValue>,
    _marker: std::marker::PhantomData<&'b ()>,
}

impl<'a, 'b> Parser<'a, 'b> {
    fn new(tokens: Vec<Token>, resolve: &'a dyn Fn(&str) -> Option<FieldValue>) -> Self {
        Self {
            tokens,
            pos: 0,
            resolve,
            _marker: std::marker::PhantomData,
        }
    }

    fn parse_expression(&mut self) -> NgxResult<Value> {
        self.parse_or()
    }

    fn expect_end(&self) -> NgxResult<()> {
        if matches!(self.peek(), Token::End) {
            Ok(())
        } else {
            Err(boxed_error(format!(
                "unexpected token after expression: {:?}",
                self.peek()
            )))
        }
    }

    fn parse_or(&mut self) -> NgxResult<Value> {
        let mut value = self.parse_and()?;
        while self.consume(&Token::Or) {
            let right = self.parse_and()?;
            value = Value::Bool(value.truthy() || right.truthy());
        }
        Ok(value)
    }

    fn parse_and(&mut self) -> NgxResult<Value> {
        let mut value = self.parse_not()?;
        while self.consume(&Token::And) {
            let right = self.parse_not()?;
            value = Value::Bool(value.truthy() && right.truthy());
        }
        Ok(value)
    }

    fn parse_not(&mut self) -> NgxResult<Value> {
        if self.consume(&Token::Not) {
            Ok(Value::Bool(!self.parse_not()?.truthy()))
        } else {
            self.parse_comparison()
        }
    }

    fn parse_comparison(&mut self) -> NgxResult<Value> {
        let mut left = self.parse_additive()?;
        let mut compared = false;
        let mut result = true;

        loop {
            let op = if self.consume(&Token::Eq) {
                Some(CompareOp::Eq)
            } else if self.consume(&Token::Ne) {
                Some(CompareOp::Ne)
            } else if self.consume(&Token::Ge) {
                Some(CompareOp::Ge)
            } else if self.consume(&Token::Le) {
                Some(CompareOp::Le)
            } else if self.consume(&Token::Gt) {
                Some(CompareOp::Gt)
            } else if self.consume(&Token::Lt) {
                Some(CompareOp::Lt)
            } else if self.consume(&Token::In) {
                Some(CompareOp::In)
            } else if self.consume(&Token::Not) {
                if self.consume(&Token::In) {
                    Some(CompareOp::NotIn)
                } else {
                    self.pos -= 1;
                    None
                }
            } else if self.consume(&Token::Is) {
                if self.consume(&Token::Not) {
                    Some(CompareOp::IsNot)
                } else {
                    Some(CompareOp::Is)
                }
            } else {
                None
            };

            let Some(op) = op else {
                break;
            };

            let right = self.parse_additive()?;
            result = result && compare(&left, &right, op);
            compared = true;
            left = right;
        }

        if compared {
            Ok(Value::Bool(result))
        } else {
            Ok(left)
        }
    }

    fn parse_additive(&mut self) -> NgxResult<Value> {
        let mut value = self.parse_multiplicative()?;
        loop {
            if self.consume(&Token::Plus) {
                let right = self.parse_multiplicative()?;
                value = add_values(value, right);
            } else if self.consume(&Token::Minus) {
                let right = self.parse_multiplicative()?;
                value = Value::Number(number(&value)? - number(&right)?);
            } else {
                return Ok(value);
            }
        }
    }

    fn parse_multiplicative(&mut self) -> NgxResult<Value> {
        let mut value = self.parse_unary()?;
        loop {
            if self.consume(&Token::Star) {
                let right = self.parse_unary()?;
                value = Value::Number(number(&value)? * number(&right)?);
            } else if self.consume(&Token::Slash) {
                let right = self.parse_unary()?;
                value = Value::Number(number(&value)? / number(&right)?);
            } else if self.consume(&Token::FloorDiv) {
                let right = self.parse_unary()?;
                value = Value::Number((number(&value)? / number(&right)?).floor());
            } else if self.consume(&Token::Percent) {
                let right = self.parse_unary()?;
                value = Value::Number(number(&value)? % number(&right)?);
            } else {
                return Ok(value);
            }
        }
    }

    fn parse_unary(&mut self) -> NgxResult<Value> {
        if self.consume(&Token::Plus) {
            Ok(Value::Number(number(&self.parse_unary()?)?))
        } else if self.consume(&Token::Minus) {
            Ok(Value::Number(-number(&self.parse_unary()?)?))
        } else {
            self.parse_postfix()
        }
    }

    fn parse_postfix(&mut self) -> NgxResult<Value> {
        let mut value = self.parse_primary()?;
        while self.consume(&Token::Dot) {
            let method = self.expect_ident()?;
            self.expect(&Token::LParen)?;
            let args = self.parse_arguments()?;
            self.expect(&Token::RParen)?;
            value = call_method(value, &method, args)?;
        }
        Ok(value)
    }

    fn parse_primary(&mut self) -> NgxResult<Value> {
        match self.next().clone() {
            Token::Number(value) => Ok(Value::Number(value)),
            Token::String(value) => Ok(Value::Text(value)),
            Token::True => Ok(Value::Bool(true)),
            Token::False => Ok(Value::Bool(false)),
            Token::None => Ok(Value::Null),
            Token::Ident(name) if self.consume(&Token::LParen) => {
                let args = self.parse_arguments()?;
                self.expect(&Token::RParen)?;
                call_function(&name, args)
            }
            Token::Ident(name) => Ok((self.resolve)(&name)
                .map(Value::from_field)
                .unwrap_or(Value::Null)),
            Token::LParen => {
                let value = self.parse_expression()?;
                self.expect(&Token::RParen)?;
                Ok(value)
            }
            token => Err(boxed_error(format!(
                "unexpected token in expression: {token:?}"
            ))),
        }
    }

    fn parse_arguments(&mut self) -> NgxResult<Vec<Value>> {
        let mut args = Vec::new();
        if matches!(self.peek(), Token::RParen) {
            return Ok(args);
        }

        loop {
            args.push(self.parse_expression()?);
            if !self.consume(&Token::Comma) {
                return Ok(args);
            }
        }
    }

    fn expect_ident(&mut self) -> NgxResult<String> {
        match self.next().clone() {
            Token::Ident(name) => Ok(name),
            token => Err(boxed_error(format!("expected identifier, got {token:?}"))),
        }
    }

    fn expect(&mut self, expected: &Token) -> NgxResult<()> {
        if self.consume(expected) {
            Ok(())
        } else {
            Err(boxed_error(format!(
                "expected {expected:?}, got {:?}",
                self.peek()
            )))
        }
    }

    fn consume(&mut self, expected: &Token) -> bool {
        if self.peek() == expected {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn peek(&self) -> &Token {
        self.tokens.get(self.pos).unwrap_or(&Token::End)
    }

    fn next(&mut self) -> &Token {
        let token = self.tokens.get(self.pos).unwrap_or(&Token::End);
        self.pos += 1;
        token
    }
}

#[derive(Clone, Copy)]
enum CompareOp {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
    In,
    NotIn,
    Is,
    IsNot,
}

fn compare(left: &Value, right: &Value, op: CompareOp) -> bool {
    match op {
        CompareOp::Eq => values_equal(left, right),
        CompareOp::Ne => !values_equal(left, right),
        CompareOp::Gt | CompareOp::Ge | CompareOp::Lt | CompareOp::Le => {
            if let (Some(left), Some(right)) = (left.as_number(), right.as_number()) {
                match op {
                    CompareOp::Gt => left > right,
                    CompareOp::Ge => left >= right,
                    CompareOp::Lt => left < right,
                    CompareOp::Le => left <= right,
                    _ => unreachable!(),
                }
            } else {
                let left = left.clone().into_text();
                let right = right.clone().into_text();
                match op {
                    CompareOp::Gt => left > right,
                    CompareOp::Ge => left >= right,
                    CompareOp::Lt => left < right,
                    CompareOp::Le => left <= right,
                    _ => unreachable!(),
                }
            }
        }
        CompareOp::In => right
            .clone()
            .into_text()
            .contains(&left.clone().into_text()),
        CompareOp::NotIn => !right
            .clone()
            .into_text()
            .contains(&left.clone().into_text()),
        CompareOp::Is => matches!((left, right), (Value::Null, Value::Null)),
        CompareOp::IsNot => !matches!((left, right), (Value::Null, Value::Null)),
    }
}

fn values_equal(left: &Value, right: &Value) -> bool {
    if let (Some(left), Some(right)) = (left.as_number(), right.as_number()) {
        (left - right).abs() < f64::EPSILON
    } else {
        left.clone().into_text() == right.clone().into_text()
    }
}

fn add_values(left: Value, right: Value) -> Value {
    match (&left, &right) {
        (Value::Text(_), _) | (_, Value::Text(_)) => {
            Value::Text(left.into_text() + &right.into_text())
        }
        _ => Value::Number(left.as_number().unwrap_or(0.0) + right.as_number().unwrap_or(0.0)),
    }
}

fn number(value: &Value) -> NgxResult<f64> {
    value
        .as_number()
        .ok_or_else(|| boxed_error(format!("expected numeric value, got {value:?}")))
}

fn call_function(name: &str, args: Vec<Value>) -> NgxResult<Value> {
    match name {
        "len" => {
            expect_arg_count(name, &args, 1)?;
            Ok(Value::Number(
                args[0].clone().into_text().chars().count() as f64
            ))
        }
        "int" => {
            expect_arg_count(name, &args, 1)?;
            Ok(Value::Number(args[0].as_number().unwrap_or(0.0).trunc()))
        }
        "float" => {
            expect_arg_count(name, &args, 1)?;
            Ok(Value::Number(args[0].as_number().unwrap_or(0.0)))
        }
        "str" => {
            expect_arg_count(name, &args, 1)?;
            Ok(Value::Text(args[0].clone().into_text()))
        }
        "bool" => {
            expect_arg_count(name, &args, 1)?;
            Ok(Value::Bool(args[0].truthy()))
        }
        _ => Err(boxed_error(format!(
            "unknown function in expression: {name}"
        ))),
    }
}

fn call_method(receiver: Value, name: &str, args: Vec<Value>) -> NgxResult<Value> {
    match name {
        "startswith" | "starts_with" => {
            expect_arg_count(name, &args, 1)?;
            Ok(Value::Bool(
                receiver
                    .into_text()
                    .starts_with(&args[0].clone().into_text()),
            ))
        }
        "endswith" | "ends_with" => {
            expect_arg_count(name, &args, 1)?;
            Ok(Value::Bool(
                receiver.into_text().ends_with(&args[0].clone().into_text()),
            ))
        }
        "contains" => {
            expect_arg_count(name, &args, 1)?;
            Ok(Value::Bool(
                receiver.into_text().contains(&args[0].clone().into_text()),
            ))
        }
        "find" => {
            expect_arg_count(name, &args, 1)?;
            let haystack = receiver.into_text();
            let needle = args[0].clone().into_text();
            Ok(Value::Number(
                haystack.find(&needle).map(|idx| idx as f64).unwrap_or(-1.0),
            ))
        }
        "lower" => {
            expect_arg_count(name, &args, 0)?;
            Ok(Value::Text(receiver.into_text().to_lowercase()))
        }
        "upper" => {
            expect_arg_count(name, &args, 0)?;
            Ok(Value::Text(receiver.into_text().to_uppercase()))
        }
        "strip" => {
            expect_arg_count(name, &args, 0)?;
            Ok(Value::Text(receiver.into_text().trim().to_string()))
        }
        "lstrip" => {
            expect_arg_count(name, &args, 0)?;
            Ok(Value::Text(receiver.into_text().trim_start().to_string()))
        }
        "rstrip" => {
            expect_arg_count(name, &args, 0)?;
            Ok(Value::Text(receiver.into_text().trim_end().to_string()))
        }
        _ => Err(boxed_error(format!("unknown method in expression: {name}"))),
    }
}

fn expect_arg_count(name: &str, args: &[Value], expected: usize) -> NgxResult<()> {
    if args.len() == expected {
        Ok(())
    } else {
        Err(boxed_error(format!(
            "{name} expects {expected} argument(s), got {}",
            args.len()
        )))
    }
}

fn is_ident_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_'
}

fn is_ident_continue(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> Record {
        [
            ("status".to_string(), FieldValue::Int(404)),
            (
                "request_path".to_string(),
                FieldValue::Text("/foo/bar".to_string()),
            ),
            ("bytes_sent".to_string(), FieldValue::Int(1200)),
        ]
        .into_iter()
        .collect()
    }

    #[test]
    fn evaluates_documented_filter_shape() {
        assert!(eval_record_filter(
            "status == 404 and request_path.startswith(\"/foo\")",
            &record()
        )
        .unwrap());
    }

    #[test]
    fn evaluates_arithmetic_and_membership() {
        assert!(eval_record_filter("bytes_sent / 100 >= 12", &record()).unwrap());
        assert!(eval_record_filter("'bar' in request_path", &record()).unwrap());
        assert!(eval_record_filter("'baz' not in request_path", &record()).unwrap());
    }

    #[test]
    fn evaluates_functions_and_string_methods() {
        assert!(eval_record_filter("len(request_path) == 8", &record()).unwrap());
        assert!(eval_record_filter("request_path.upper().endswith('BAR')", &record()).unwrap());
        assert!(eval_record_filter("request_path.find('bar') >= 0", &record()).unwrap());
    }

    #[test]
    fn evaluates_pre_filter_line() {
        assert!(eval_pre_filter("line.startswith('abc') and len(line) == 6", "abcdef").unwrap());
    }
}
