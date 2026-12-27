//! 本体を読んで定数の表にする。

use super::{BOOL_SET, COLUMN_MATRIX, Constant, FLOAT_SET, INT_SET, ROW_MATRIX, Refusal, STRUCT, Table, Type};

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
