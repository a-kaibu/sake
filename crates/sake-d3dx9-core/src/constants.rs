//! ID3DXConstantTable の定数の表 (`CTAB` の注釈の本体) を読み、定数を名前と番号で引く (guest/d3dxconst.golden)。
//!
//! 本体の中の位置はすべて本体の先頭から数える。配列は要素ごとの、構造体は欄ごとの定数を持ち、レジスタの番号と既定値の位置は
//! 型の占めるレジスタの数だけ後ろへ進む。

use sake_num::{Absent, OrAbsent};

pub mod write;

/// 定数の表の見出しの大きさ。
const HEADER: u32 = 28;
/// 定数一つの情報の大きさ。
const INFO: u32 = 20;
/// 欄一つの情報の大きさ。
const MEMBER: u32 = 8;
/// 読む定数 (要素と欄を含む) の数の上限。
const MOST: usize = 0x1_0000;
/// 入れ子の深さの上限。
const DEEPEST: u32 = 16;
/// D3DXPARAMETER_CLASS の行が先の行列。
const ROW_MATRIX: u32 = 2;
/// D3DXPARAMETER_CLASS の列が先の行列。
const COLUMN_MATRIX: u32 = 3;
/// D3DXPARAMETER_CLASS の構造体。
const STRUCT: u32 = 5;
/// D3DXREGISTER_SET の bool。
const BOOL_SET: u32 = 0;
/// D3DXREGISTER_SET の int4。
const INT_SET: u32 = 1;
/// D3DXREGISTER_SET の float4。
const FLOAT_SET: u32 = 2;
/// D3DXREGISTER_SET のサンプラー。
pub const SAMPLER_SET: u32 = 3;

/// 読めない表。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 表の外を指すか短すぎる (D3DXERR_INVALIDDATA)。
    Broken,
    /// 定数の数か入れ子が上限を超える。
    TooLarge,
}

/// D3DXSHADER_TYPEINFO。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Type {
    /// D3DXPARAMETER_CLASS。
    pub class: u32,
    /// D3DXPARAMETER_TYPE。
    pub kind: u32,
    /// 行の数。
    pub rows: u32,
    /// 列の数。
    pub columns: u32,
    /// 要素の数。
    pub elements: u32,
    /// 欄の数。
    pub members: u32,
}

/// 一つの定数 (表の定数、配列の要素、構造体の欄)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Constant {
    /// 名前の位置。
    pub name: u32,
    /// D3DXREGISTER_SET。
    pub set: u32,
    /// 初めのレジスタ。
    pub index: u32,
    /// レジスタの数。
    pub registers: u32,
    /// 型。
    pub shape: Type,
    /// 値のバイト数。
    pub bytes: u32,
    /// 既定値の位置 (0 は無い)。
    pub default: u32,
    /// 配列の要素 (配列でなければ空)。
    pub items: Vec<usize>,
    /// 構造体の欄。
    pub fields: Vec<usize>,
}

impl Constant {
    /// 本体の写しを番地 `buffer` に置いた表の、この定数の D3DXCONSTANT_DESC の語。
    ///
    /// # 契約
    /// - 後: 名前と既定値は `buffer` からの番地で、既定値の無い定数は NULL @test(descriptions_point_into_the_copy)
    #[must_use]
    pub const fn described(&self, buffer: u32) -> [u32; 12] {
        let default = if self.default == 0 { 0 } else { buffer.wrapping_add(self.default) };
        let Type { class, kind, rows, columns, elements, members } = self.shape;
        [buffer.wrapping_add(self.name), self.set, self.index, self.registers, class, kind, rows, columns, elements, members, self.bytes, default]
    }
}

/// ハンドルにする番地の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handles {
    /// 初めの番地。
    pub first: u32,
    /// 番地の数。
    pub count: u32,
}

impl Handles {
    /// 値 `value` の指すハンドルの番号。
    ///
    /// # 契約
    /// - 後: 範囲の外は `None` @test(handles_number_the_block)
    #[must_use]
    pub fn number(self, value: u32) -> Option<usize> {
        usize::try_from(value.checked_sub(self.first).filter(|&number| number < self.count)?).ok()
    }
}

/// 読んだ定数の表。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    /// 作った道具の名前の位置。
    pub creator: u32,
    /// シェーダーの版。
    pub version: u32,
    /// 定数の一覧。[`Table::top`] と要素と欄は、この中の番号。
    pub constants: Vec<Constant>,
    /// 表の定数。
    pub top: Vec<usize>,
}

fn bytes<const N: usize>(data: &[u8], at: u32) -> Result<[u8; N], Refusal> {
    let at = usize::try_from(at).map_err(|_| Refusal::Broken)?;
    data.get(at..).and_then(|rest| rest.first_chunk::<N>()).copied().ok_or(Refusal::Broken)
}

fn word(data: &[u8], at: u32) -> Result<u32, Refusal> {
    Ok(u32::from_le_bytes(bytes(data, at)?))
}

fn half(data: &[u8], at: u32) -> Result<u32, Refusal> {
    Ok(u32::from(u16::from_le_bytes(bytes(data, at)?)))
}

/// `at` から 0 の前までの名前。表の中で終わらなければ `None`。
///
/// # 契約
/// - 後: 0 を含まない並び @test(names_stop_at_the_zero)
#[must_use]
pub fn name(data: &[u8], at: u32) -> Option<&[u8]> {
    let rest = data.get(usize::try_from(at).ok()?..)?;
    let end = rest.iter().position(|&byte| byte == 0)?;
    rest.get(..end)
}

fn offset(base: u32, count: u32, size: u32) -> Result<u32, Refusal> {
    count.checked_mul(size).and_then(|past| base.checked_add(past)).ok_or(Refusal::Broken)
}

fn type_at(data: &[u8], at: u32) -> Result<Type, Refusal> {
    let field = |number: u32| half(data, offset(at, number, 2)?);
    Ok(Type { class: field(0)?, kind: field(1)?, rows: field(2)?, columns: field(3)?, elements: field(4)?, members: field(5)? })
}

/// 型と、値のレジスタの数とバイト数。
#[derive(Clone, Copy)]
struct Measure {
    /// 要素一つのレジスタの数。
    registers: u32,
    /// 要素一つのバイト数。
    bytes: u32,
}

/// 読んでいる定数の置き場。
#[derive(Clone, Copy)]
struct Place {
    name: u32,
    set: u32,
    index: u32,
    /// この定数の属する表の定数の、レジスタの終わり。
    end: u32,
    default: u32,
}

struct Reading<'a> {
    data: &'a [u8],
    constants: Vec<Constant>,
    measured: usize,
}

impl Reading<'_> {
    /// 型の位置 `at` の要素一つの大きさ。
    fn measure(&mut self, at: u32, set: u32, depth: u32) -> Result<Measure, Refusal> {
        self.measured = self.measured.checked_add(1).filter(|&count| count <= MOST).ok_or(Refusal::TooLarge)?;
        let shape = type_at(self.data, at)?;
        if shape.class == STRUCT {
            let below = depth.checked_add(1).filter(|&depth| depth <= DEEPEST).ok_or(Refusal::TooLarge)?;
            let members = word(self.data, offset(at, 1, 12)?)?;
            let mut sum = Measure { registers: 0, bytes: 0 };
            for number in 0..shape.members {
                let info = word(self.data, offset(offset(members, number, MEMBER)?, 1, 4)?)?;
                let one = self.measure(info, set, below)?;
                let elements = type_at(self.data, info)?.elements;
                sum.registers = offset(sum.registers, one.registers, elements)?;
                sum.bytes = offset(sum.bytes, one.bytes, elements)?;
            }
            return Ok(sum);
        }
        let cells = shape.rows.checked_mul(shape.columns).ok_or(Refusal::Broken)?;
        let registers = match set {
            BOOL_SET => cells,
            INT_SET | FLOAT_SET if shape.class == ROW_MATRIX => shape.rows,
            INT_SET | FLOAT_SET if shape.class == COLUMN_MATRIX => shape.columns,
            _ => 1,
        };
        Ok(Measure { registers, bytes: cells.checked_mul(4).ok_or(Refusal::Broken)? })
    }

    /// 型の位置 `at` の定数を `place` に読み、その番号を返す。`elements` が 1 より多ければ配列。
    fn constant(&mut self, at: u32, place: Place, elements: u32, depth: u32) -> Result<usize, Refusal> {
        let below = depth.checked_add(1).filter(|&depth| depth <= DEEPEST).ok_or(Refusal::TooLarge)?;
        if self.constants.len() >= MOST {
            return Err(Refusal::TooLarge);
        }
        let shape = Type { elements, ..type_at(self.data, at)? };
        let one = self.measure(at, place.set, depth)?;
        let registers = one.registers.checked_mul(elements).ok_or(Refusal::Broken)?;
        let number = self.constants.len();
        self.constants.push(Constant {
            name: place.name,
            set: place.set,
            index: place.index,
            registers: registers.min(place.end.saturating_sub(place.index)),
            shape,
            bytes: one.bytes.checked_mul(elements).ok_or(Refusal::Broken)?,
            default: place.default,
            items: Vec::new(),
            fields: Vec::new(),
        });
        // 既定値の位置は、レジスタ一つあたり bool は 4 バイト、他は 16 バイト進む。
        let stride = if place.set == BOOL_SET { 4 } else { 16 };
        let mut items = Vec::new();
        if elements > 1 {
            for element in 0..elements {
                let past = one.registers.checked_mul(element).ok_or(Refusal::Broken)?;
                let default = if place.default == 0 { 0 } else { offset(place.default, past, stride)? };
                let index = place.index.checked_add(past).ok_or(Refusal::Broken)?;
                items.push(self.constant(at, Place { index, default, ..place }, 1, below)?);
            }
        }
        let mut fields = Vec::new();
        if shape.class == STRUCT {
            let members = word(self.data, offset(at, 1, 12)?)?;
            let mut past = 0u32;
            for member in 0..shape.members {
                let info = offset(members, member, MEMBER)?;
                let of = word(self.data, offset(info, 1, 4)?)?;
                let inner = type_at(self.data, of)?.elements;
                let index = place.index.checked_add(past).ok_or(Refusal::Broken)?;
                // 欄の既定値は、外の定数に既定値が無くても先頭からの位置で数える。
                let default = offset(place.default, past, stride)?;
                let field = Place { name: word(self.data, info)?, index, default, ..place };
                fields.push(self.constant(of, field, inner, below)?);
                past = offset(past, self.measure(of, place.set, below)?.registers, inner)?;
            }
        }
        if let Some(made) = self.constants.get_mut(number) {
            made.items = items;
            made.fields = fields;
        }
        Ok(number)
    }
}

/// `CTAB` の後ろの本体 `data` を読む。
///
/// # 契約
/// - 拒む: 見出しが 28 バイトより短いと言うか、定数の情報・型・名前が本体の外なら [`Refusal::Broken`]。数か深さが上限を超えれば [`Refusal::TooLarge`]
/// - 後: 表の定数は本体の順で、配列は要素の数の要素を、構造体は欄の数の欄を持つ @test(any_bytes_are_read_or_refused) @test(sake::guests d3dxconst::the_default_host_matches_windows)
pub fn read(data: &[u8]) -> Result<Table, Refusal> {
    if word(data, 0)? < HEADER {
        return Err(Refusal::Broken);
    }
    let [creator, version, count, infos] = [word(data, 4)?, word(data, 8)?, word(data, 12)?, word(data, 16)?];
    let mut reading = Reading { data, constants: Vec::new(), measured: 0 };
    let mut top = Vec::new();
    for number in 0..count {
        let info = offset(infos, number, INFO)?;
        let [at, set, index, registers] = [word(data, info)?, half(data, offset(info, 2, 2)?)?, half(data, offset(info, 3, 2)?)?, half(data, offset(info, 4, 2)?)?];
        let (of, default) = (word(data, offset(info, 3, 4)?)?, word(data, offset(info, 4, 4)?)?);
        name(data, at).ok_or(Refusal::Broken)?;
        let end = index.checked_add(registers).ok_or(Refusal::Broken)?;
        let elements = type_at(data, of)?.elements;
        let made = reading.constant(of, Place { name: at, set, index, end, default }, elements, 0)?;
        // 表の定数のレジスタの数は、型の占める数でなく表の言う数。
        if let Some(constant) = reading.constants.get_mut(made) {
            constant.registers = registers;
        }
        top.push(made);
    }
    Ok(Table { creator, version, constants: reading.constants, top })
}

/// 名前の道筋の一歩。
enum Step<'a> {
    Field(&'a [u8]),
    Item(u32),
}

/// 道筋の初めの名前と、残り。
fn ident(path: &[u8]) -> (&[u8], &[u8]) {
    path.iter().position(|&byte| byte == b'.' || byte == b'[').and_then(|end| path.split_at_checked(end)).absent(Absent::NotFound, (path, &[]))
}

/// 測っていない書き方の名前 (`[` の前と中の他の空白)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unmeasured;

const fn trimmed_end(mut text: &[u8]) -> &[u8] {
    while let Some((b' ', rest)) = text.split_last() {
        text = rest;
    }
    text
}

const fn trimmed(mut text: &[u8]) -> &[u8] {
    while let Some((b' ', rest)) = text.split_first() {
        text = rest;
    }
    trimmed_end(text)
}

/// `[` と `]` の間の番号。前後の空白は読み飛ばし、32 ビットで回る。数字でなければ `None`。
///
/// # 契約
/// - 後: 10 進の数字の列の値 (32 ビットで回る) @test(numbers_wrap)
#[must_use]
pub fn number(text: &[u8]) -> Option<u32> {
    let digits = trimmed(text);
    if digits.is_empty() {
        return None;
    }
    digits.iter().try_fold(0u32, |sum, &digit| digit.is_ascii_digit().then(|| sum.wrapping_mul(10).wrapping_add(u32::from(digit.wrapping_sub(b'0')))))
}

/// `.名前` か `[番号]` の一歩と、残り。
fn step(path: &[u8]) -> Option<(Step<'_>, &[u8])> {
    match path.split_first()? {
        (b'.', rest) => {
            let (field, rest) = ident(rest);
            (!field.is_empty()).then_some((Step::Field(field), rest))
        }
        (b'[', rest) => {
            let end = rest.iter().position(|&byte| byte == b']')?;
            let (inside, rest) = rest.split_at_checked(end)?;
            Some((Step::Item(number(inside)?), rest.split_first()?.1))
        }
        _ => None,
    }
}

/// 名前の中の空白を、測った所 (`[` の前と中) でだけ読み飛ばす。
fn spaced(name: &[u8], next: &[u8]) -> Result<bool, Unmeasured> {
    let kept = trimmed(name);
    if kept.len() != name.len() && (trimmed_end(name).len() != kept.len() || next.first() != Some(&b'[')) {
        return Err(Unmeasured);
    }
    Ok(kept.len() != name.len())
}

impl Table {
    /// `parent` (`None` は表) の `number` 番目の定数。表の定数か構造体の欄。
    ///
    /// # 契約
    /// - 後: 範囲の外は `None` @test(sorted_names_are_found)
    #[must_use]
    pub fn child(&self, parent: Option<usize>, number: u32) -> Option<usize> {
        let list = match parent {
            None => &self.top,
            Some(at) => &self.constants.get(at)?.fields,
        };
        list.get(usize::try_from(number).ok()?).copied()
    }

    /// `at` の `number` 番目の要素。配列でない定数の 0 番目はそれ自身。
    ///
    /// # 契約
    /// - 後: 範囲の外は `None` @test(sorted_names_are_found)
    #[must_use]
    pub fn item(&self, at: usize, number: u32) -> Option<usize> {
        let constant = self.constants.get(at)?;
        if constant.items.is_empty() {
            return (number == 0).then_some(at);
        }
        constant.items.get(usize::try_from(number).ok()?).copied()
    }

    fn named<'a>(&self, data: &'a [u8], at: usize) -> &'a [u8] {
        self.constants.get(at).and_then(|constant| name(data, constant.name)).absent(Absent::NotFound, &[])
    }

    /// 表の定数を名前の二分探索で引く。名前の順でない表では、在る名前も見つからないことがある。
    fn searched(&self, data: &[u8], wanted: &[u8]) -> Option<usize> {
        let (mut low, mut high) = (0, self.top.len());
        while low < high {
            let middle = low.midpoint(high);
            let at = *self.top.get(middle)?;
            match wanted.cmp(self.named(data, at)) {
                core::cmp::Ordering::Less => high = middle,
                core::cmp::Ordering::Equal => return Some(at),
                core::cmp::Ordering::Greater => low = middle.checked_add(1)?,
            }
        }
        None
    }

    fn field(&self, data: &[u8], at: usize, wanted: &[u8]) -> Option<usize> {
        self.constants.get(at)?.fields.iter().copied().find(|&field| self.named(data, field) == wanted)
    }

    /// `parent` (`None` は表) から、名前の道筋 `path` (`a.b[1].c` の形) の定数を引く。
    ///
    /// # 契約
    /// - 拒む: `[` の前と中の他に空白があれば [`Unmeasured`]
    /// - 後: 道筋の通りに無ければ `None` @test(sorted_names_are_found) @test(spaces_before_brackets_are_skipped)
    pub fn find(&self, data: &[u8], parent: Option<usize>, path: &[u8]) -> Result<Option<usize>, Unmeasured> {
        let (mut at, mut rest) = match parent {
            Some(at) if path.first() == Some(&b'[') => (at, path),
            parent @ (Some(_) | None) => {
                let (first, rest) = ident(path);
                spaced(first, rest)?;
                let first = trimmed_end(first);
                let found = match parent {
                    Some(at) => self.field(data, at, first),
                    None => self.searched(data, first),
                };
                match found {
                    Some(at) => (at, rest),
                    None => return Ok(None),
                }
            }
        };
        while !rest.is_empty() {
            let Some((next, after)) = step(rest) else { return Ok(None) };
            let found = match next {
                Step::Field(wanted) => {
                    spaced(wanted, after)?;
                    self.field(data, at, trimmed_end(wanted))
                }
                Step::Item(number) => self.item(at, number),
            };
            match found {
                Some(found) => at = found,
                None => return Ok(None),
            }
            rest = after;
        }
        Ok(Some(at))
    }
}

#[cfg(test)]
mod tests;
