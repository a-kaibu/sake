//! Win32 の関数の引数と構造体の、32 ビットと 64 ビットでの形。
//!
//! 表 (`types/win32.tsv`) は、Microsoft が配る型情報 (win32metadata) から checks/win32-types が作る。64 ビットの引数と構造体を、
//! 32 ビットの関数が受け取る形へ、その答えを 64 ビットの形へ写す。写すと値が変わるもの (32 ビットに収まらない番地など) は
//! [`Lost`] で断り、切り詰めた値は渡さない。

use sake_num::{Absent, OrAbsent as _};
use sake_save::{Input, LoadError, Save, Writer};
use core::str::Split;
mod structure;
pub use structure::{Field, Structure, structure};
use structure::{word, long, put};
mod kind;
pub use kind::{Kind, Direction, Count, Pointed};

/// 表。関数の行は「DLL、名前」の順、その後ろに構造体の行が名前の順に並ぶ。
const TABLE: &str = include_str!("types/win32.tsv");
/// 手で書く同じ形の表: sake の x64 の kernelbase.dll だけが呼ぶ互換層の口 (guest/crt/kernelbase.c) と、win32metadata に無い関数と、user32 がウィンドウの手続きへ渡す構造体。
const SAKE: &str = include_str!("types/sake.tsv");

/// 引数か答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// 4 バイトまでの整数。
    Word,
    /// 単精度の小数。
    Single,
    /// 倍精度の小数。
    Double,
    /// 種類の通りの値。
    Plain(Kind),
    /// 幅で形の変わる値を指す番地。
    Pointed(Pointed),
}

/// 関数の形。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    /// 答え (無ければ `None`)。
    pub answer: Option<Value>,
    /// 引数。
    pub params: Vec<Value>,
}

/// 写すと値が変わるので写せない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    /// 値が 32 ビットに収まらない。
    Large(u64),
    /// 中の番地の先も形が変わる。
    Nested(&'static str),
    /// 関数の番地は、呼ぶ形が違う。
    Function,
    /// インターフェースの番地は、仮想関数の表の形が違う。
    Interface,
    /// 重なった欄のどれが入っているか分からない。
    Union,
    /// 並びの長さが構造体の大きさで割り切れないか、長すぎる。
    Length,
}

/// 名前の順に並ぶ表 `table` の、頭が `kind` の行を、続く欄 `key` で探す。
///
/// # 契約
/// - 拒む: その行が無ければ `None` @test(sake-win64::types tests::a_missing_name_is_not_found)
/// - 後: `key` の後ろの欄 @test(sake-win64::types tests::known_functions_are_read)
fn row(table: &'static str, kind: &str, key: &str) -> Option<Split<'static, char>> {
    let wanted = format!("{kind}\t{key}\t");
    // 行は種類と名前の順に並ぶので、行の始まりを二分して探す。
    let (mut low, mut high) = (0, table.len());
    while low < high {
        let middle = table.floor_char_boundary(low.midpoint(high));
        let start = table.get(..middle)?.rfind('\n').map(|at| at.saturating_add(1)).absent(Absent::NotFound, 0);
        let line = table.get(start..)?.split('\n').next()?;
        if let Some(rest) = line.strip_prefix(wanted.as_str()) {
            return Some(rest.split('\t'));
        }
        if *line < *wanted {
            low = start.saturating_add(line.len()).saturating_add(1);
        } else {
            high = start;
        }
    }
    None
}

impl Value {
    /// 引数か答えの字句 `code`。
    ///
    /// # 契約
    /// - 拒む: 決まった字句でなければ `None` @test(sake-win64::types tests::every_row_is_read)
    /// - 後: その種類 @test(sake-win64::types tests::known_functions_are_read)
    fn parse(code: &'static str) -> Option<Self> {
        let direction = match code.as_bytes().first()? {
            b'<' => Direction::Read,
            b'>' => Direction::Write,
            b'*' => Direction::Both,
            _ => {
                return Some(match code {
                    "w" => Self::Word,
                    "f" => Self::Single,
                    "d" => Self::Double,
                    _ => Self::Plain(Kind::parse(code)?),
                });
            }
        };
        let rest = code.get(1..)?;
        let Some(at) = rest.find(['#', '%']) else { return Some(Self::Pointed(Pointed { direction, to: Kind::pointed(rest), count: Count::One })) };
        let (to, count) = rest.split_at_checked(at)?;
        let count = match count.strip_prefix('#') {
            Some(at) => Count::Param(at.parse().ok()?),
            None => Count::Bytes(count.get(1..)?.parse().ok()?),
        };
        Some(Self::Pointed(Pointed { direction, to: Kind::pointed(to), count }))
    }
}

/// DLL `module` (小文字、拡張子なし) の関数 `name` の形。
///
/// # 契約
/// - 拒む: 表に無ければ `None` @test(sake-win64::types tests::a_missing_name_is_not_found)
/// - 後: 答えと引数の種類 @test(sake-win64::types tests::known_functions_are_read)
#[must_use]
pub fn function(module: &str, name: &str) -> Option<Function> {
    let key = format!("{module}\t{name}");
    let mut columns = row(TABLE, "fn", &key).or_else(|| row(SAKE, "fn", &key))?;
    let answer = columns.next()?;
    let params = columns.next()?;
    let answer = if answer == "-" { None } else { Some(Value::parse(answer)?) };
    let mut listed = Vec::new();
    if !params.is_empty() {
        for code in params.split(',') {
            listed.push(Value::parse(code)?);
        }
    }
    Some(Function { answer, params: listed })
}

/// 64 ビットの語 `value` を、32 ビットの関数へ渡す語にする。
///
/// # 契約
/// - 拒む: 32 ビットに収まらない番地 と整数、形の変わる先を指す番地 (0 は通す) なら [`Lost`] @test(sake-win64::types tests::what_does_not_fit_is_named)
/// - 後: ハンドルは下の 32 ビット、他は同じ値 @test(sake-win64::types tests::narrowing_and_widening_give_back_the_value)
pub fn narrow_word(kind: Kind, value: u64) -> Result<u32, Lost> {
    let [a, b, c, d, e, f, g, h] = value.to_le_bytes();
    let low = u32::from_le_bytes([a, b, c, d]);
    let high = u32::from_le_bytes([e, f, g, h]);
    let none = value == 0;
    match kind {
        Kind::Handle => Ok(low),
        Kind::Signed if u64::from_ne_bytes(i64::from(low.cast_signed()).to_ne_bytes()) == value => Ok(low),
        Kind::Pointer | Kind::Opaque | Kind::Unsigned | Kind::Same(_) | Kind::OwnSize if high == 0 => Ok(low),
        Kind::Function | Kind::Interface | Kind::To(_) | Kind::Union | Kind::Struct(_) if none => Ok(0),
        Kind::Signed | Kind::Pointer | Kind::Opaque | Kind::Unsigned | Kind::Same(_) | Kind::OwnSize => Err(Lost::Large(value)),
        Kind::Function => Err(Lost::Function),
        Kind::Interface => Err(Lost::Interface),
        Kind::Union => Err(Lost::Union),
        Kind::To(name) | Kind::Struct(name) => Err(Lost::Nested(name)),
    }
}

/// 32 ビットの関数の答えの語 `value` を、64 ビットの語にする。
///
/// # 契約
/// - 後: ハンドルと符号つきの整数は符号を広げ、他は上を 0 にする @test(sake-win64::types tests::narrowing_and_widening_give_back_the_value)
#[must_use]
pub fn widen_word(kind: Kind, value: u32) -> u64 {
    match kind {
        Kind::Handle | Kind::Signed => i64::from(value.cast_signed()).cast_unsigned(),
        Kind::Same(_) | Kind::OwnSize | Kind::Pointer | Kind::Opaque | Kind::Function | Kind::Interface | Kind::Unsigned | Kind::Union | Kind::Struct(_) | Kind::To(_) => u64::from(value),
    }
}

