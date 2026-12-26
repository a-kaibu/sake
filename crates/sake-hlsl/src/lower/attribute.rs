//! 文と関数の前の `[ ]` の指定。

use sake_num::{Absent, OrAbsent as _};

use crate::Refusal;
use crate::kinds::Scalar;
use crate::tree::{Attribute, Expr, Node, Unary, Value};
use crate::lower::signature::Stage;
use crate::lower::{Lower, Stuck};

/// 指定を付ける所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Spot {
    /// `if`
    If,
    /// 繰り返し。
    Loop,
    /// `switch`
    Switch,
    /// 他の文か、呼び出される関数。
    Other,
    /// 入口の関数。
    Entry,
}

/// 効く指定。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Marks {
    /// `branch` か `forcecase` か `call`。
    pub(super) branch: bool,
    /// `flatten`
    pub(super) flatten: bool,
    /// 繰り返しの扱い。
    pub(super) round: Round,
    /// `earlydepthstencil`
    pub(super) early: bool,
}

/// 繰り返しの扱い。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Round {
    /// 指定が無い。
    #[default]
    Free,
    /// `loop`
    Kept,
    /// `fastopt`
    Quick,
    /// `unroll`。回数の上限があれば持つ。
    Open(Option<u32>),
}

/// 書かれた整数の値。引数の型が整数でなければ `Err(true)`、値が決まらないか負なら `Err(false)`。
///
/// # 契約
/// - 拒む: 読めない形なら `Err`
/// - 後: 書かれた整数の値。引数の型が整数でなければ `Err(true)`、値が決まらないか負なら `Err(false)` @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Expr) -> Result<Option<u32>, &str>)]
fn count(own: &Expr) -> Result<Option<u32>, &'static str> {
    match &own.node {
        Node::Literal(Value::Real(_)) | Node::Loose(Value::Real(_)) | Node::Text => Ok(None),
        Node::Literal(Value::Int(value)) | Node::Loose(Value::Int(value)) => {
            u32::try_from(*value).map(Some).map_err(|_| "cannot match attribute unroll, non-uint parameters found")
        }
        Node::Literal(Value::Uint(value)) | Node::Loose(Value::Uint(value)) => Ok(Some(*value)),
        Node::Unary(Unary::Minus, _) => Err("cannot match attribute unroll, non-uint parameters found"),
        _ if own.kind.as_number().is_some_and(|number| !matches!(number.scalar, Scalar::Int | Scalar::Uint | Scalar::Bool)) => Ok(None),
        Node::Literal(_) | Node::Loose(_) | Node::Null | Node::Variable(_) | Node::Member(..) | Node::Index(..) | Node::Mips(_) | Node::Level(..) | Node::Pick(..) | Node::Unary(..) | Node::Step { .. } | Node::Binary(..) | Node::Assign(..) | Node::Modify(..) | Node::Choose(..) | Node::Comma(..) | Node::Convert(_) | Node::Build(_) | Node::Call(..) | Node::Send(..) | Node::Intrinsic(..) | Node::Method(..) => Err("non-literal parameter(s) found for attribute unroll"),
    }
}

impl Lower<'_> {
    /// `spot` に付けられる名前。
    ///
    /// # 契約
    /// - 後: `spot` に付けられる名前 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Spot) -> &[&str])]
    const fn allowed(&self, spot: Spot) -> &'static [&'static str] {
        match spot {
            Spot::If => &["branch", "flatten"],
            Spot::Loop => &["loop", "fastopt", "unroll", "allow_uav_condition"],
            Spot::Switch => &["branch", "flatten", "forcecase", "call"],
            Spot::Other => &[],
            Spot::Entry => match (self.target.major, self.target.stage) {
                (5.., Stage::Pixel) => &["earlydepthstencil", "RootSignature"],
                (_, Stage::Vertex) => &["clipplanes", "RootSignature"],
                _ => &[],
            },
        }
    }

    /// 知らない指定の警告。
    ///
    /// # 契約
    /// - 後: 知らない指定の警告 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Attribute, &[&str]) -> ())]
    fn unknown(&mut self, own: &Attribute, allowed: &[&str]) {
        let list = if allowed.is_empty() { String::new() } else { format!(", valid attributes are: {}", allowed.join(", ")) };
        let text = format!("unknown attribute {}, or attribute invalid for this statement{list}", String::from_utf8_lossy(&own.name));
        self.warn(own.place, "X3554", text);
    }

    /// 指定 `all` を確かめ、効く物を返す。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 指定 `all` を確かめ、効く物を返す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Attribute], Spot) -> Result<Marks, Stuck>)]
    pub(super) fn attributed(&mut self, all: &[Attribute], spot: Spot) -> Result<Marks, Stuck> {
        let allowed = self.allowed(spot);
        let mut kept: Vec<(&str, &Attribute)> = Vec::new();
        let mut limit = None;
        for own in all {
            if spot == Spot::Entry && own.name == b"RootSignature" {
                if self.target.major < 5 {
                    let place = own.arguments.first().map(|one| one.place).absent(Absent::Empty, own.place);
                    return Err(self.wrong(place, "X4615", "RootSignature is allowed only for 5.0+ targets".to_owned()));
                }
                return Err(Stuck::Refused(Refusal::RootSignature));
            }
            if spot == Spot::Other && own.name == b"RootSignature" {
                continue;
            }
            let Some(&name) = allowed.iter().find(|name| name.as_bytes() == own.name) else {
                self.unknown(own, allowed);
                continue;
            };
            let held = own.arguments.len();
            match (name, own.arguments.as_slice()) {
                ("clipplanes", _) => return Err(Stuck::Refused(Refusal::ClipPlanes)),
                ("unroll", [one]) => match count(one) {
                    Ok(Some(own)) => limit = Some(own).filter(|own| *own != 0),
                    Ok(None) => {
                        self.warn(own.place, "X3554", "cannot match attribute unroll, parameter 1 is expected to be of type int".to_owned());
                        self.unknown(own, allowed);
                        continue;
                    }
                    Err(text) => return Err(self.wrong(one.place, "X3084", text.to_owned())),
                },
                (_, []) => {}
                (_, _) => {
                    let wanted = if name == "unroll" { "1 or 0 parameters" } else { "0 parameter(s)" };
                    self.warn(own.place, "X3554", format!("can't match attribute {name}, {wanted} expected, found {held}"));
                    continue;
                }
            }
            kept.push((name, own));
        }
        self.apart(&kept, spot)?;
        let has = |name: &str| kept.iter().any(|own| own.0 == name);
        let round = if has("unroll") {
            Round::Open(limit)
        } else if has("loop") {
            Round::Kept
        } else if has("fastopt") {
            Round::Quick
        } else {
            Round::Free
        };
        Ok(Marks { branch: has("branch") || has("forcecase") || has("call"), flatten: has("flatten"), round, early: has("earlydepthstencil") })
    }

    /// 一緒に付けられない指定を断る。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 一緒に付けられない指定を断る @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[(&str, &Attribute)], Spot) -> Result<(), Stuck>)]
    fn apart(&mut self, kept: &[(&str, &Attribute)], spot: Spot) -> Result<(), Stuck> {
        let Some(&(_, first)) = kept.first() else { return Ok(()) };
        if let Some((_, own)) = kept.iter().enumerate().find(|(at, own)| kept.iter().take(*at).any(|one| one.0 == own.0)) {
            return Err(self.wrong(first.place, "X3524", format!("duplicate attribute {}", own.0)));
        }
        let has = |name: &str| kept.iter().any(|own| own.0 == name);
        if spot == Spot::Switch && kept.len() > 1 {
            self.wrong(first.place, "X3524", "can't use branch, flatten, call  or case attributes together".to_owned());
        }
        for [left, right] in [["loop", "unroll"], ["fastopt", "unroll"], ["branch", "flatten"]] {
            if has(left) && has(right) {
                return Err(self.wrong(first.place, "X3524", format!("can't use {left} and {right} attributes together")));
            }
        }
        if spot == Spot::Switch && kept.len() > 1 { Err(Stuck::Wrong) } else { Ok(()) }
    }
}
