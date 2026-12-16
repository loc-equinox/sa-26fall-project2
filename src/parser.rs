use std::collections::HashMap;

use crate::ast::{Block, LockId, Program, Stmt};

pub fn parse(source: &str) -> Result<Program, String> {
    let mut parser = Parser {
        source,
        rest: source.trim_start(),
        ids: HashMap::new(),
        locks: Vec::new(),
    };
    parser.expect("main")?;
    let main = parser.block()?;
    if !parser.rest.is_empty() {
        return Err(parser.error("end of program"));
    }
    Ok(Program {
        main,
        locks: parser.locks,
    })
}

struct Parser<'a> {
    source: &'a str,
    rest: &'a str,
    ids: HashMap<&'a str, LockId>,
    locks: Vec<String>,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> &'a str {
        let word_len = self
            .rest
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        let len = if word_len == 0 {
            self.rest.chars().next().map_or(0, char::len_utf8)
        } else {
            word_len
        };
        &self.rest[..len]
    }

    fn bump(&mut self) -> &'a str {
        let token = self.peek();
        self.rest = self.rest[token.len()..].trim_start();
        token
    }

    fn eat(&mut self, token: &str) -> bool {
        if self.peek() == token {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, token: &str) -> Result<(), String> {
        if self.eat(token) {
            Ok(())
        } else {
            Err(self.error(token))
        }
    }

    fn error(&self, expected: &str) -> String {
        let prefix = &self.source[..self.source.len() - self.rest.len()];
        let line = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
        let col = prefix.rsplit('\n').next().unwrap_or("").chars().count() + 1;
        let found = self.peek();
        let found = if found.is_empty() {
            "end of input"
        } else {
            found
        };
        format!("{line}:{col}: expected {expected}, found {found}")
    }

    fn block(&mut self) -> Result<Block, String> {
        self.expect("{")?;
        let mut statements = Vec::new();
        while !self.eat("}") {
            if self.rest.is_empty() {
                return Err(self.error("}"));
            }
            statements.push(self.statement()?);
        }
        Ok(statements)
    }

    fn statement(&mut self) -> Result<Stmt, String> {
        match self.peek() {
            "acquire" | "release" => {
                let operation = self.bump();
                self.expect("(")?;
                let name = self.peek();
                if !name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
                    return Err(self.error("lock name"));
                }
                self.bump();
                self.expect(")")?;
                let id = *self.ids.entry(name).or_insert_with(|| {
                    let id = LockId(self.locks.len());
                    self.locks.push(name.to_owned());
                    id
                });
                Ok(if operation == "acquire" {
                    Stmt::Acquire(id)
                } else {
                    Stmt::Release(id)
                })
            }
            "fork" => {
                self.bump();
                Ok(Stmt::Fork(self.block()?))
            }
            "if" => {
                self.bump();
                self.expect("*")?;
                let then_block = self.block()?;
                let else_block = if self.eat("else") {
                    self.block()?
                } else {
                    Vec::new()
                };
                Ok(Stmt::If {
                    then_block,
                    else_block,
                })
            }
            _ => Err(self.error("acquire, release, fork, or if")),
        }
    }
}
