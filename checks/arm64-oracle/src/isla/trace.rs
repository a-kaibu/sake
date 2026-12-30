//! Isla の経路の事象を、Rust の文にする。

use std::collections::BTreeSet;

use crate::smt::{Node, Scope, bare, native};

/// 式の中の名前。
pub(super) fn names(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
}

/// 公式のモデルの内側の変数で、命令の結果でないか。
pub(super) fn inner(register: &str) -> bool {
    ["SEE", "__isla_vector_gpr", "SPESampleInFlight"].contains(&register)
}

/// 経路の、実行の途中の文と、終わりに書くもの。
#[derive(Default)]
pub(super) struct Trace {
    scope: Scope,
    lines: Vec<String>,
    writes: Vec<String>,
}

impl Trace {
    /// 事象 `event` を足す。
    pub(super) fn take(&mut self, event: &Node) -> Result<(), String> {
        let unknown = || format!("知らない事象 {event:?}");
        let (kind, items) = event.list().split_first().ok_or_else(unknown)?;
        match (kind.atom().ok_or_else(unknown)?, items) {
            ("branch" | "define-enum", _) => {}
            ("declare-const", [name, sort]) => {
                let (name, width) = name.atom().zip(sort.width()).ok_or_else(unknown)?;
                self.scope.declare(name, width);
                self.lines.push(format!("let {name}: u{} = kani::any();", native(width)));
            }
            ("define-const", [name, value]) => {
                let name = name.atom().ok_or_else(unknown)?;
                let value = self.scope.define(name, value)?;
                self.lines.push(format!("let {name} = {};", bare(&value)));
            }
            ("assert", [condition]) => self.lines.push(format!("if !{} {{ break 'path; }}", self.scope.truth(condition)?)),
            ("read-reg", [register, field, value]) => self.read(register.name().ok_or_else(unknown)?, field, value)?,
            ("write-reg", [register, field, value]) => self.write(register.name().ok_or_else(unknown)?, field, value)?,
            _ => return Err(unknown()),
        }
        Ok(())
    }

    /// レジスタを読む。
    fn read(&mut self, register: &str, field: &Node, value: &Node) -> Result<(), String> {
        if inner(register) || register == "_PC" {
            return Ok(());
        }
        match place(register, field)? {
            Place::General(number) => {
                let name = value.atom().ok_or_else(|| format!("読んだ値が名前でない: {value:?}"))?;
                let last = self.lines.last_mut().filter(|last| **last == format!("let {name}: u64 = kani::any();"));
                *last.ok_or_else(|| format!("読んだ値が新しい名前でない: {name}"))? = format!("let {name} = x(cpu, {number});");
            }
            Place::Flag(flag) => {
                let name = inside(value).and_then(Node::atom).ok_or_else(|| format!("読んだ値が名前でない: {value:?}"))?;
                self.scope.declare(name, 1);
                self.lines.push(format!("let {name} = u8::from(cpu.nzcv.{flag});"));
            }
        }
        Ok(())
    }

    /// レジスタへ書く。
    fn write(&mut self, register: &str, field: &Node, value: &Node) -> Result<(), String> {
        if inner(register) {
            return Ok(());
        }
        let place = place(register, field)?;
        let value = if matches!(place, Place::Flag(_)) { inside(value).ok_or_else(|| format!("読めない値 {value:?}"))? } else { value };
        self.writes.push(match (place, self.scope.word(value)?) {
            (Place::General(number), (value, 64)) => format!("set(&mut end, {number}, {});", bare(&value)),
            (Place::Flag(flag), (value, 1)) => format!("end.nzcv.{flag} = {value} == 1;"),
            (_, (_, width)) => return Err(format!("{register} の幅が違う: {width}")),
        });
        Ok(())
    }

    /// 条件が合えば終わりの状態を返すブロック。後で使わない名前の行は書かない。
    pub(super) fn block(self) -> Vec<String> {
        let mut seen: BTreeSet<String> = self.writes.iter().flat_map(|write| names(write)).map(str::to_owned).collect();
        let mut kept = Vec::new();
        for line in self.lines.into_iter().rev() {
            if line.strip_prefix("let ").and_then(|rest| names(rest).next()).is_some_and(|name| !seen.contains(name)) {
                continue;
            }
            seen.extend(names(&line).map(str::to_owned));
            kept.push(line);
        }
        let mut block = vec!["'path: {".to_owned()];
        block.extend(kept.iter().rev().map(|line| format!("    {line}")));
        block.push("    let mut end = *cpu;".to_owned());
        block.extend(self.writes.iter().map(|line| format!("    {line}")));
        block.extend(["    return Some(end);".to_owned(), "}".to_owned()]);
        block
    }
}

/// レジスタの場所。
enum Place {
    General(u32),
    Flag(char),
}

/// 事象の `register` と `field` の指す場所。
fn place(register: &str, field: &Node) -> Result<Place, String> {
    let number = register.strip_prefix('R').and_then(|number| number.parse().ok()).filter(|_| field.atom() == Some("nil"));
    // `((_ field |N|))`
    let flag = match field.list() {
        [one] if register == "PSTATE" => one.list().get(2).and_then(Node::name).filter(|name| ["N", "Z", "C", "V"].contains(name)).and_then(|name| name.chars().next()),
        _ => None,
    };
    number.map(Place::General).or_else(|| flag.map(|flag| Place::Flag(flag.to_ascii_lowercase()))).ok_or_else(|| format!("知らないレジスタ {register} {field:?}"))
}

/// 一つの欄だけの構造体の値 `(_ struct (|欄| 値))` の値。
fn inside(value: &Node) -> Option<&Node> {
    value.list().get(2)?.list().get(1)
}
