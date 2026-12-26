//! `register( )` と `packoffset( )`。

use sake_num::{Absent, OrAbsent as _};
use sake_shader::preprocess::Place;
use crate::declare::{Marks, Offset};
use crate::expression::Start;
use crate::kinds::Type;
use crate::Refusal;
use crate::reader::{Cut, Halt, span};
use crate::tree::Register;
use crate::Compiler;

/// 番号が 32 ビットに収まらない置き場所を断る。
const LARGE: Halt = Halt::Cut(Cut::Refused(Refusal::LargeNumber));

/// 文字と番号に分ける。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 文字と番号に分ける @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&[u8]) -> Option<(u8, Option<u32>)>)]
fn split(name: &[u8]) -> Option<(u8, Option<u32>)> {
    let (letter, digits) = name.split_first()?;
    let letter = letter.to_ascii_lowercase();
    let count = digits.iter().take_while(|byte| byte.is_ascii_digit()).count();
    let number = core::str::from_utf8(digits.get(..count)?).ok()?;
    if number.is_empty() { Some((letter, None)) } else { Some((letter, Some(number.parse().ok()?))) }
}

impl Compiler {
    /// 書かれた置き場所のうち、今の対象に効く最後のもの。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 書かれた置き場所のうち、今の対象に効く最後のもの @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &Marks, &Type) -> Option<Register>)]
    pub(super) fn bound(&self, marks: &Marks, kind: &Type) -> Option<Register> {
        let wanted = kind.innermost().as_object().and_then(|own| own.class.letter());
        let mut last = None;
        for own in marks.registers.iter().rev() {
            if self.applies(own) {
                if Some(own.letter) == wanted {
                    return Some(own.clone());
                }
                last = last.or(Some(own));
            }
        }
        last.cloned()
    }

    /// 置き場所が、今の対象に効くか。
    ///
    /// # 契約
    /// - 後: 置き場所が、今の対象に効くなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &Register) -> bool)]
    pub(super) fn applies(&self, own: &Register) -> bool {
        own.profile.as_deref().is_none_or(|name| name == self.profile.as_bytes() || self.profile.as_bytes().get(..2) == Some(name))
    }

    /// `register ( [対象,] 名前 [番号] [, 空間] )`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 対象に合う置き場所の文字と番号と空間が、指定の並びに加わる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self, marks
    /// - 失敗: 変えうる self, marks — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &mut Marks) -> Result<(), Halt>)]
    pub(super) fn register(&mut self, marks: &mut Marks) -> Result<(), Halt> {
        self.read.read_on()?;
        self.expect(b"(")?;
        let mut token = self.declarator()?;
        let mut parts = Vec::new();
        let mut index = self.offset_index()?;
        while self.read.eat(b",")? {
            parts.push(token);
            token = self.declarator()?;
            index = self.offset_index()?;
        }
        self.expect(b")")?;
        parts.push(token);
        let mut space = 0;
        if let Some(last) = parts.last()
            && let Some(number) = self.read.text(last).strip_prefix(b"space").and_then(|text| core::str::from_utf8(text).ok()?.parse().ok())
        {
            space = number;
            if parts.len() > 1 {
                let place = parts.first().map(|first| span(first.place, last.place)).absent(Absent::Empty, last.place);
                self.wrong(place, "X3721", &[b"space is only supported for shader targets 5.1 and higher"]);
            }
            parts.pop();
        }
        let (Some(own), profile) = (parts.pop(), parts.pop()) else { return Ok(()) };
        let named = profile.map(|own| self.read.text(&own).to_vec());
        if let Some(profile) = profile {
            let name = self.read.text(&profile).to_vec();
            if !known(&name) {
                self.wrong(span(profile.place, own.place), "X3089", &[b"'", &name, b"': invalid shader target/usage"]);
            }
        }
        let name = self.read.text(&own).to_vec();
        let (letter, number) = split(&name).ok_or(LARGE)?;
        let exact = name.first() == Some(&b'c') && (number.is_some() || index.is_some());
        let base = number.absent(Absent::Omitted, 0);
        let number = base.checked_add(index.absent(Absent::Omitted, 0)).ok_or(LARGE)?;
        let whole = span(profile.map(|profile| profile.place).absent(Absent::Omitted, own.place), own.place);
        let made = Register {
            letter,
            written: name.first().copied().absent(Absent::Empty, letter),
            number,
            base,
            exact,
            space,
            profile: named,
            place: own.place,
            whole,
        };
        marks.registers.push(made);
        Ok(())
    }

    /// 名前の後ろの `[番号]`。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 名前の後ろの `[番号]` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<Option<u32>, Halt>)]
    fn offset_index(&mut self) -> Result<Option<u32>, Halt> {
        let from = self.read.last;
        if !self.read.eat(b"[")? {
            return Ok(None);
        }
        let value = self.expression(Start::Tight)?;
        self.expect(b"]")?;
        let place: Place = span(from, self.read.last);
        let Some(count) = value.and_then(|value| self.constant(&value)) else {
            self.wrong(place, "X3058", &[b"register offset must be a literal scalar expression"]);
            return Ok(None);
        };
        u32::try_from(count).map(Some).map_err(|_| LARGE)
    }

    /// `packoffset ( c番号 [.成分] )`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: `cbuffer` の中のレジスタと成分が、指定に置かれる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self, marks
    /// - 失敗: 変えうる self, marks — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Place, &mut Marks) -> Result<(), Halt>)]
    pub(super) fn offset(&mut self, start: Place, marks: &mut Marks) -> Result<(), Halt> {
        self.read.read_on()?;
        self.expect(b"(")?;
        let token = self.declarator()?;
        let name = self.read.text(&token).to_vec();
        let mut text = name.clone();
        let index = self.offset_index()?.absent(Absent::Omitted, 0);
        let mut part = Some(0);
        if self.read.eat(b".")? {
            let after = self.declarator()?;
            let written = self.read.text(&after);
            part = match written {
                b"x" | b"r" => Some(0),
                b"y" | b"g" => Some(1),
                b"z" | b"b" => Some(2),
                b"w" | b"a" => Some(3),
                _ => None,
            };
            text = [name.as_slice(), b".", written].concat();
        }
        self.expect(b")")?;
        if self.block.is_none() {
            self.wrong(span(start, self.read.last), "X3091", &[b"packoffset is only allowed in a constant buffer"]);
        }
        let found = split(&name);
        let shown = String::from_utf8_lossy(&name).into_owned();
        if !matches!(found, Some((b'c', number)) if number.is_none_or(|number| number < 4096)) {
            self.homeless(token.place, "X3541", format!("invalid packoffset location '{shown}'"));
        }
        if found.is_none() {
            self.homeless(token.place, "X3530", format!("register {shown} not valid"));
        }
        marks.offset = Some(Offset { number: found.and_then(|own| own.1).absent(Absent::Omitted, 0).saturating_add(index), part, text, place: token.place });
        Ok(())
    }
}

/// 対象の名前か。
///
/// # 契約
/// - 後: 対象の名前なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&[u8]) -> bool)]
fn known(name: &[u8]) -> bool {
    matches!(name, b"vs" | b"ps" | b"gs" | b"hs" | b"ds" | b"cs")
        || [
            "vs_1_1", "vs_2_0", "vs_2_a", "vs_3_0", "ps_2_0", "ps_2_a", "ps_2_b", "ps_3_0", "vs_4_0", "vs_4_1", "vs_5_0", "vs_5_1",
            "ps_4_0", "ps_4_1", "ps_5_0", "ps_5_1", "gs_4_0", "gs_4_1", "gs_5_0", "gs_5_1", "hs_5_0", "hs_5_1", "ds_5_0", "ds_5_1",
            "cs_4_0", "cs_4_1", "cs_5_0", "cs_5_1",
        ]
        .iter()
        .any(|own| own.as_bytes() == name)
}
