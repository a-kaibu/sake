//! Win32 の関数の引数と構造体の、32 ビットと 64 ビットでの形。
//!
//! 表 (`types/win32.tsv`) は、Microsoft が配る型情報 (win32metadata) から checks/win32-types が作る。64 ビットの引数と構造体を、
//! 32 ビットの関数が受け取る形へ、その答えを 64 ビットの形へ写す。写すと値が変わるもの (32 ビットに収まらない番地など) は
//! [`Lost`] で断り、切り詰めた値は渡さない。

use sake_num::{Absent, OrAbsent as _};
use sake_save::{Input, LoadError, Save, Writer};
use sake_save::shape::{Shape, Shapes};
use core::str::Split;

/// 表。関数の行は「DLL、名前」の順、その後ろに構造体の行が名前の順に並ぶ。
const TABLE: &str = include_str!("types/win32.tsv");
/// 手で書く同じ形の表: sake の x64 の kernelbase.dll だけが呼ぶ互換層の口 (guest/crt/kernelbase.c) と、win32metadata に無い、user32 がウィンドウの手続きへ渡す構造体。
const SAKE: &str = include_str!("types/sake.tsv");

/// 番地の先を、関数がどう使うか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Direction {
    /// 読むだけ。
    #[save(1)]
    Read,
    /// 書くだけ。
    #[save(2)]
    Write,
    /// 読んで書くか、分からない。
    #[save(3)]
    Both,
}

/// 番地の先に並ぶ数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    /// 一つ。
    One,
    /// 引数の番号が持つ数。
    Param(usize),
    /// 引数の番号が持つバイト数。
    Bytes(usize),
}

/// 幅で形の変わる値を指す番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pointed {
    /// 使い方。
    pub direction: Direction,
    /// 指す値。
    pub to: Kind,
    /// 数。
    pub count: Count,
}

/// 値の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// どちらの幅でも同じバイト列 (数はバイト)。
    Same(usize),
    /// 構造体の大きさを入れる 4 バイトの欄。
    OwnSize,
    /// ハンドル。64 ビットでも下の 32 ビットだけが意味を持ち、上は符号を広げたもの。
    Handle,
    /// どちらの幅でも同じ形の値を指す番地。
    Pointer,
    /// 形の決まらない所を指す番地 (`void*`)。
    Opaque,
    /// 関数の番地。
    Function,
    /// COM のインターフェースの番地。
    Interface,
    /// 番地の幅の符号つきの整数。
    Signed,
    /// 番地の幅の符号なしの整数。
    Unsigned,
    /// 重なった欄。どの欄が入っているかは型から決まらない。
    Union,
    /// 幅で形の変わる構造体そのもの。
    Struct(&'static str),
    /// 幅で形の変わる値を指す番地。中は種類の字句。
    To(&'static str),
}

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

/// 構造体の一つの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    /// 32 ビットの位置。
    pub narrow: usize,
    /// 64 ビットの位置。
    pub wide: usize,
    /// 種類。
    pub kind: Kind,
}

/// 構造体の形。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Structure {
    /// 32 ビットの大きさ。
    pub narrow: usize,
    /// 64 ビットの大きさ。
    pub wide: usize,
    /// 欄。
    pub fields: Vec<Field>,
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
///
/// 篩型で絞らない: 名前はどの長さでも (表と比べるだけ)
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

/// 種類の字句で書く。名前は、読む側の表の中の同じ字句を指す。
impl Save for Kind {
    fn save(&self, out: &mut Writer) {
        self.code().save(out);
    }

    fn load(input: Input<'_>) -> Result<Kind, LoadError> {
        let code = String::load(input)?;
        let kind = if let Some(to) = code.strip_prefix('*') {
            in_table(to).map(Kind::To)
        } else if let Some(name) = code.strip_prefix('=') {
            in_table(name).map(Kind::Struct)
        } else if let Some(bytes) = code.strip_prefix('b') {
            bytes.parse().ok().map(Kind::Same)
        } else {
            in_table(&code).and_then(Kind::parse)
        };
        kind.ok_or(LoadError::Newer)
    }

    fn shape(shapes: &Shapes) -> Shape {
        String::shape(shapes)
    }
}

/// 表の中の、`text` と同じ字句。
fn in_table(text: &str) -> Option<&'static str> {
    [TABLE, SAKE].into_iter().find_map(|table| table.get(table.find(text)?..)?.get(..text.len()))
}

impl Kind {
    /// [`Kind::parse`] が読む字句。
    ///
    /// # 契約
    /// - 後: 読むと同じ種類になる字句 @test(sake-win64::types tests::every_kind_comes_back_from_a_save)
    fn code(self) -> String {
        match self {
            Self::Same(bytes) => format!("b{bytes}"),
            Self::OwnSize => "s".to_owned(),
            Self::Handle => "H".to_owned(),
            Self::Pointer => "p".to_owned(),
            Self::Opaque => "v".to_owned(),
            Self::Function => "c".to_owned(),
            Self::Interface => "I".to_owned(),
            Self::Signed => "z".to_owned(),
            Self::Unsigned => "Z".to_owned(),
            Self::Union => "u".to_owned(),
            Self::Struct(name) => format!("={name}"),
            Self::To(to) => format!("*{to}"),
        }
    }

    /// 種類の字句 `code`。
    ///
    /// # 契約
    /// - 拒む: 種類の字句でなければ `None` @test(sake-win64::types tests::every_row_is_read)
    /// - 後: その種類 @test(sake-win64::types tests::every_row_is_read)
    ///
    /// 篩型で絞らない: 字句はどの長さでも (比べるだけ)
    fn parse(code: &'static str) -> Option<Self> {
        Some(match code {
            "s" => Self::OwnSize,
            "H" => Self::Handle,
            "p" => Self::Pointer,
            "v" => Self::Opaque,
            "c" => Self::Function,
            "I" => Self::Interface,
            "z" => Self::Signed,
            "Z" => Self::Unsigned,
            "u" => Self::Union,
            _ => {
                if let Some(to) = code.strip_prefix('*') {
                    return Some(Self::To(to));
                }
                if let Some(name) = code.strip_prefix('=') {
                    return Some(Self::Struct(name));
                }
                Self::Same(code.strip_prefix('b')?.parse().ok()?)
            }
        })
    }

    /// 番地が指す値の字句 `code` (種類の字句か、構造体の名前)。
    ///
    /// # 契約
    /// - 後: 種類の字句ならその種類、他は構造体 @test(sake-win64::types tests::known_functions_are_read)
    ///
    /// 篩型で絞らない: 字句はどの長さでも (比べるだけ)
    #[must_use]
    pub fn pointed(code: &'static str) -> Self {
        Self::parse(code).absent(Absent::NotFound, Self::Struct(code))
    }

    /// 32 ビットと 64 ビットの大きさ。
    ///
    /// # 契約
    /// - 拒む: 表に無い構造体なら `None` @test(sake-win64::types tests::sizes_follow_the_width)
    /// - 後: 両方の大きさ @test(sake-win64::types tests::sizes_follow_the_width)
    ///
    /// 篩型で絞らない: 大きさは表の値のまま
    #[must_use]
    pub fn sizes(self) -> Option<(usize, usize)> {
        Some(match self {
            Self::Same(bytes) => (bytes, bytes),
            Self::OwnSize => (4, 4),
            Self::Struct(name) => {
                let found = structure(name)?;
                (found.narrow, found.wide)
            }
            Self::Handle | Self::Pointer | Self::Opaque | Self::Function | Self::Interface | Self::Signed | Self::Unsigned | Self::Union | Self::To(_) => (4, 8),
        })
    }

    /// 64 ビットの形の値 `wide` を、32 ビットの形にする。
    ///
    /// # 契約
    /// - 拒む: 長さが違うか、写せない値なら [`Lost`] @test(sake-win64::call tests::what_cannot_be_lowered_is_named)
    /// - 後: [`Structure::to_narrow`] か [`narrow_word`] の値 @test(sake-win64::call tests::copies_come_back)
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ断る)
    pub fn narrowed(self, wide: &[u8]) -> Result<Vec<u8>, Lost> {
        match self {
            Self::Struct(name) => structure(name).ok_or(Lost::Length)?.to_narrow(wide),
            Self::Same(_) | Self::OwnSize => Ok(wide.to_vec()),
            Self::Handle | Self::Pointer | Self::Opaque | Self::Function | Self::Interface | Self::Signed | Self::Unsigned | Self::Union | Self::To(_) => Ok(narrow_word(self, long(wide, 0)?)?.to_le_bytes().to_vec()),
        }
    }

    /// 32 ビットの形の値 `narrow` を、64 ビットの形の場所 `wide` へ写す。
    ///
    /// # 契約
    /// - 拒む: 長さが違うか、写せない値なら [`Lost`] @test(sake-win64::call tests::what_cannot_be_lowered_is_named)
    /// - 後: [`Structure::to_wide`] か [`widen_word`] の値 @test(sake-win64::call tests::copies_come_back)
    /// - 変える: wide
    /// - 失敗: 変えうる wide — 写せない欄の前の欄は写してある @test(sake-win64::call tests::what_cannot_be_lowered_is_named)
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ断る)
    #[flux_rs::spec(fn(Kind, &[u8], &mut [u8]) -> Result<(), Lost>)]
    pub fn widened(self, narrow: &[u8], wide: &mut [u8]) -> Result<(), Lost> {
        match self {
            Self::Struct(name) => structure(name).ok_or(Lost::Length)?.to_wide(narrow, wide),
            Self::Same(_) | Self::OwnSize => put(wide, 0, narrow),
            Self::Handle | Self::Pointer | Self::Opaque | Self::Function | Self::Interface | Self::Signed | Self::Unsigned | Self::Union | Self::To(_) => {
                let value = widen_word(self, word(narrow, 0)?);
                narrow_word(self, value)?;
                put(wide, 0, &value.to_le_bytes())
            }
        }
    }
}

impl Value {
    /// 引数か答えの字句 `code`。
    ///
    /// # 契約
    /// - 拒む: 決まった字句でなければ `None` @test(sake-win64::types tests::every_row_is_read)
    /// - 後: その種類 @test(sake-win64::types tests::known_functions_are_read)
    ///
    /// 篩型で絞らない: 字句はどの長さでも (比べるだけ)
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
///
/// 篩型で絞らない: 名前はどの長さでも (表と比べるだけ)
#[must_use]
pub fn function(module: &str, name: &str) -> Option<Function> {
    let table = if module == "sake" { SAKE } else { TABLE };
    let mut columns = row(table, "fn", &format!("{module}\t{name}"))?;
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

/// 構造体 `name` の形。
///
/// # 契約
/// - 拒む: 表に無いか、片方の幅にだけある欄を持てば `None` @test(sake-win64::types tests::a_missing_name_is_not_found)
/// - 後: 両方の大きさと欄 @test(sake-win64::types tests::a_window_class_changes_width)
///
/// 篩型で絞らない: 名前はどの長さでも (表と比べるだけ)
#[must_use]
pub fn structure(name: &str) -> Option<Structure> {
    let mut columns = row(TABLE, "struct", name).or_else(|| row(SAKE, "struct", name))?;
    let narrow = columns.next()?.parse().ok()?;
    let wide = columns.next()?.parse().ok()?;
    let mut fields = Vec::new();
    for field in columns.next()?.split(',') {
        let mut parts = field.split(':');
        let narrow = parts.next()?.parse().ok()?;
        let wide = parts.next()?.parse().ok()?;
        fields.push(Field { narrow, wide, kind: Kind::parse(parts.next()?)? });
    }
    Some(Structure { narrow, wide, fields })
}

/// 64 ビットの語 `value` を、32 ビットの関数へ渡す語にする。
///
/// # 契約
/// - 拒む: 32 ビットに収まらない番地 と整数、形の変わる先を指す番地 (0 は通す) なら [`Lost`] @test(sake-win64::types tests::what_does_not_fit_is_named)
/// - 後: ハンドルは下の 32 ビット、他は同じ値 @test(sake-win64::types tests::narrowing_and_widening_give_back_the_value)
///
/// 篩型で絞らない: 値はどれでも (収まらなければ断る)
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
///
/// 篩型で絞らない: 値はどれでも (幅を広げるだけ)
#[must_use]
pub fn widen_word(kind: Kind, value: u32) -> u64 {
    match kind {
        Kind::Handle | Kind::Signed => i64::from(value.cast_signed()).cast_unsigned(),
        Kind::Same(_) | Kind::OwnSize | Kind::Pointer | Kind::Opaque | Kind::Function | Kind::Interface | Kind::Unsigned | Kind::Union | Kind::Struct(_) | Kind::To(_) => u64::from(value),
    }
}

impl Structure {
    /// 64 ビットの構造体のバイト列 `wide` を、32 ビットの構造体にする。欄の間のすき間は 0。
    ///
    /// # 契約
    /// - 拒む: 長さが違うか、[`narrow_word`] の拒む欄があれば [`Lost`] @test(sake-win64::types tests::what_does_not_fit_is_named)
    /// - 後: 32 ビットの大きさのバイト列。自分の大きさの欄は、64 ビットの大きさなら 32 ビットの大きさに変わる @test(sake-win64::types tests::a_window_class_changes_width)
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ断る)
    pub fn to_narrow(&self, wide: &[u8]) -> Result<Vec<u8>, Lost> {
        if wide.len() != self.wide {
            return Err(Lost::Length);
        }
        let mut narrow = vec![0; self.narrow];
        for field in &self.fields {
            match field.kind {
                Kind::Same(bytes) => copy(wide, field.wide, &mut narrow, field.narrow, bytes)?,
                Kind::OwnSize => put(&mut narrow, field.narrow, &resized(word(wide, field.wide)?, self.wide, self.narrow).to_le_bytes())?,
                // 構造体の欄の関数 (WNDCLASS の手続き) は、user32 が呼ぶときに番地から幅を見分けるので、番地として渡す。引数の関数は [`narrow_word`] が断る。
                Kind::Function => put(&mut narrow, field.narrow, &narrow_word(Kind::Pointer, long(wide, field.wide)?)?.to_le_bytes())?,
                kind @ (Kind::Handle | Kind::Pointer | Kind::Opaque | Kind::Interface | Kind::Signed | Kind::Unsigned | Kind::Union | Kind::Struct(_) | Kind::To(_)) => put(&mut narrow, field.narrow, &narrow_word(kind, long(wide, field.wide)?)?.to_le_bytes())?,
            }
        }
        Ok(narrow)
    }

    /// 32 ビットの構造体のバイト列 `narrow` を、64 ビットの構造体 `wide` へ写す。欄の間のすき間は変えない。
    ///
    /// # 契約
    /// - 拒む: 長さが違うか、番地の先の形も変わる欄が 0 でなければ [`Lost`] @test(sake-win64::types tests::what_does_not_fit_is_named)
    /// - 後: 欄は [`widen_word`] の値。自分の大きさの欄は、32 ビットの大きさなら 64 ビットの大きさに変わる @test(sake-win64::types tests::narrowing_and_widening_give_back_the_structure)
    /// - 変える: wide
    /// - 失敗: 変えうる wide — 写せない欄の前の欄は写してある @test(sake-win64::types tests::what_does_not_fit_is_named)
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ断る)
    #[flux_rs::spec(fn(&Self, &[u8], &mut [u8]) -> Result<(), Lost>)]
    pub fn to_wide(&self, narrow: &[u8], wide: &mut [u8]) -> Result<(), Lost> {
        if narrow.len() != self.narrow || wide.len() != self.wide {
            return Err(Lost::Length);
        }
        for field in &self.fields {
            match field.kind {
                Kind::Same(bytes) => copy(narrow, field.narrow, wide, field.wide, bytes)?,
                Kind::OwnSize => put(wide, field.wide, &resized(word(narrow, field.narrow)?, self.narrow, self.wide).to_le_bytes())?,
                kind @ (Kind::Handle | Kind::Pointer | Kind::Opaque | Kind::Function | Kind::Interface | Kind::Signed | Kind::Unsigned | Kind::Union | Kind::Struct(_) | Kind::To(_)) => {
                    let value = word(narrow, field.narrow)?;
                    // 形の変わる先を指す番地は、語としては写せても先が 32 ビットの形なので、0 でなければ断る。
                    narrow_word(kind, widen_word(kind, value))?;
                    put(wide, field.wide, &widen_word(kind, value).to_le_bytes())?;
                }
            }
        }
        Ok(())
    }
}

/// 自分の大きさの欄 `value`。`from` なら `to` にし、他の値 (古い版の大きさか誤り) はそのまま渡して、関数に確かめさせる。
///
/// # 契約
/// - 後: `from` は `to`、他はそのまま @test(sake-win64::types tests::a_window_class_changes_width)
///
/// 篩型で絞らない: 値はどれでも (比べるだけ)
fn resized(value: u32, from: usize, to: usize) -> u32 {
    match u32::try_from(to) {
        Ok(to) if usize::try_from(value) == Ok(from) => to,
        _ => value,
    }
}

/// `bytes` の `at` の 4 バイトの語。
///
/// # 契約
/// - 拒む: 範囲の外なら [`Lost::Length`]
/// - 後: その位置の語 @test(sake-win64::types tests::a_window_class_changes_width)
///
/// 篩型で絞らない: 位置はどの値でも (外なら断る)
fn word(bytes: &[u8], at: usize) -> Result<u32, Lost> {
    bytes.get(at..).and_then(<[u8]>::first_chunk).copied().map(u32::from_le_bytes).ok_or(Lost::Length)
}

/// `bytes` の `at` の 8 バイトの語。
///
/// # 契約
/// - 拒む: 範囲の外なら [`Lost::Length`]
/// - 後: その位置の語 @test(sake-win64::types tests::a_window_class_changes_width)
///
/// 篩型で絞らない: 位置はどの値でも (外なら断る)
fn long(bytes: &[u8], at: usize) -> Result<u64, Lost> {
    bytes.get(at..).and_then(<[u8]>::first_chunk).copied().map(u64::from_le_bytes).ok_or(Lost::Length)
}

/// `bytes` の `at` に `value` を書く。
///
/// # 契約
/// - 拒む: 範囲の外なら [`Lost::Length`]
/// - 後: その位置だけが `value` @test(sake-win64::types tests::a_window_class_changes_width)
/// - 変える: bytes
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 位置はどの値でも (外なら断る)
#[flux_rs::spec(fn(&mut [u8], usize, &[u8]) -> Result<(), Lost>)]
fn put(bytes: &mut [u8], at: usize, value: &[u8]) -> Result<(), Lost> {
    copy(value, 0, bytes, at, value.len())
}

/// `from` の `start` から `len` バイトを、`to` の `at` へ写す。
///
/// # 契約
/// - 拒む: どちらかの範囲の外なら [`Lost::Length`]
/// - 後: `to` のその範囲だけが変わる @test(sake-win64::types tests::a_window_class_changes_width)
/// - 変える: to
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 位置はどの値でも (外なら断る)
#[flux_rs::spec(fn(&[u8], usize, &mut [u8], usize, usize) -> Result<(), Lost>)]
fn copy(from: &[u8], start: usize, to: &mut [u8], at: usize, len: usize) -> Result<(), Lost> {
    let from = from.get(start..).and_then(|from| from.get(..len)).ok_or(Lost::Length)?;
    let to = to.get_mut(at..).and_then(|to| to.get_mut(..len)).ok_or(Lost::Length)?;
    to.copy_from_slice(from);
    Ok(())
}
