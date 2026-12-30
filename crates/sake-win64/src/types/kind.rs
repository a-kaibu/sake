//! 引数と欄の型の、二つの幅での大きさと直し方。

use super::*;

/// 番地の先を、関数がどう使うか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Direction {
    /// 読むだけ。
    Read,
    /// 書くだけ。
    Write,
    /// 読んで書くか、分からない。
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
        kind.ok_or(LoadError::Malformed)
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
    pub(super) fn parse(code: &'static str) -> Option<Self> {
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
    #[must_use]
    pub fn pointed(code: &'static str) -> Self {
        Self::parse(code).absent(Absent::NotFound, Self::Struct(code))
    }

    /// 32 ビットと 64 ビットの大きさ。
    ///
    /// # 契約
    /// - 拒む: 表に無い構造体なら `None` @test(sake-win64::types tests::sizes_follow_the_width)
    /// - 後: 両方の大きさ @test(sake-win64::types tests::sizes_follow_the_width)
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
    /// - 拒む: 長さが違うか、写せない値なら [`Lost`] @test(sake-win64::types tests::what_cannot_be_converted_is_named)
    /// - 後: [`Structure::to_narrow`] か [`narrow_word`] の値 @test(sake-win64::types tests::values_come_back)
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
    /// - 拒む: 長さが違うか、写せない値なら [`Lost`] @test(sake-win64::types tests::what_cannot_be_converted_is_named)
    /// - 後: [`Structure::to_wide`] か [`widen_word`] の値 @test(sake-win64::types tests::values_come_back)
    /// - 失敗: 変えうる wide — 写せない欄の前の欄は写してある @test(sake-win64::types tests::what_cannot_be_converted_is_named)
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
