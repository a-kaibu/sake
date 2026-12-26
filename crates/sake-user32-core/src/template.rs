//! ダイアログのテンプレート (資源 RT_DIALOG、DialogBoxIndirectParamA の引数) の解釈。
//!
//! 二つの形がある。DLGTEMPLATE (先頭の 2 語が様式) と DLGTEMPLATEEX (先頭の 2 語が版 1 と印 0xFFFF)。
//! どちらも頭・メニュー・クラス・題名・(DS_SETFONT なら) 書体の後に、4 バイトの境に揃えた項目が項目の数だけ並ぶ。
//! 名前の欄 (メニュー・クラス・題名・項目のクラスと文字) は、0 なら無し、0xFFFF なら次の語が番号、他は 0 で終わる
//! UTF-16 の文字列。項目のクラスの番号は 0x80 (Button) から 0x85 (ComboBox) の六つ。項目の後には追加のバイトの数の語と、
//! その数のバイトが続く。
//!
//! 解釈は純粋 (ゲストのメモリにも状態にも触れない)。長さが足りない・文字列が終わらない・知らないクラスの番号は
//! 型の違う誤りで返す。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// DS_SETFONT (頭の後に書体がある)。
pub const DS_SETFONT: u32 = 0x0040;
/// DLGTEMPLATEEX の印 (二つ目の語)。
const EXTENDED_SIGNATURE: u16 = 0xFFFF;
/// DLGTEMPLATEEX の版 (一つ目の語)。
const EXTENDED_VERSION: u16 = 1;
/// 名前の欄の番号の印。
const ORDINAL: u16 = 0xFFFF;

/// ウィンドウの様式と拡張の様式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Styles {
    /// 様式。
    pub style: u32,
    /// 拡張の様式。
    pub ex_style: u32,
}

/// 題名の欄のあるダイアログの、枠の幅を決める様式。
///
/// # 契約
/// - 後: 様式は上の語だけ (下の語は DS_*)、拡張の様式は WS_EX_DLGMODALFRAME と WS_EX_CONTEXTHELP を除いたもの (どちらも題名の欄の
///   ある枠を変えない。guest/dlghelp.golden・guest/sheetpage.golden) @test(only_the_bits_that_shape_the_frame_are_kept)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを落とすだけ)
#[must_use]
pub const fn framing(styles: Styles) -> Styles {
    Styles { style: styles.style & 0xFFFF_0000, ex_style: styles.ex_style & !0x0000_0401 }
}

/// 名前の欄 (番号か UTF-16 の文字列)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Name {
    /// 番号。
    #[save(1)]
    Id(#[save(1)] u16),
    /// 文字列 (終わりの 0 を含まない)。
    #[save(2)]
    Text(#[save(1)] Vec<u16>),
}

/// 項目のクラス。番号の六つはシステムのクラスで、他は名前。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum ItemClass {
    /// 0x80。
    #[save(1)]
    Button,
    /// 0x81。
    #[save(2)]
    Edit,
    /// 0x82。
    #[save(3)]
    Static,
    /// 0x83。
    #[save(4)]
    ListBox,
    /// 0x84。
    #[save(5)]
    ScrollBar,
    /// 0x85。
    #[save(6)]
    ComboBox,
    /// 名前 (終わりの 0 を含まない UTF-16)。
    #[save(7)]
    Named(#[save(1)] Vec<u16>),
}

/// ダイアログの単位の位置と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct DlgRect {
    /// 左。
    #[save(1)]
    pub x: i16,
    /// 上。
    #[save(2)]
    pub y: i16,
    /// 幅。
    #[save(3)]
    pub cx: i16,
    /// 高さ。
    #[save(4)]
    pub cy: i16,
}

/// テンプレートの書体。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Font {
    /// ポイント。
    #[save(1)]
    pub points: u16,
    /// 太さ (DLGTEMPLATE には無く `None`)。
    #[save(2)]
    pub weight: Option<u16>,
    /// 斜体の印 (DLGTEMPLATE には無く `None`)。
    #[save(3)]
    pub italic: Option<u8>,
    /// 文字集合 (DLGTEMPLATE には無く `None`)。
    #[save(4)]
    pub charset: Option<u8>,
    /// 書体の名前 (終わりの 0 を含まない UTF-16)。
    #[save(5)]
    pub face: Vec<u16>,
}

/// テンプレートの一つの項目。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Item {
    /// ヘルプの番号 (DLGTEMPLATE には無く 0)。
    #[save(1)]
    pub help_id: u32,
    /// WS_* と項目のクラスの様式。
    #[save(2)]
    pub style: u32,
    /// WS_EX_* の様式。
    #[save(3)]
    pub ex_style: u32,
    /// 位置と大きさ。
    #[save(4)]
    pub units: DlgRect,
    /// 項目の番号 (DLGTEMPLATE は 16 ビットのまま、DLGTEMPLATEEX は 32 ビット)。
    #[save(5)]
    pub id: u32,
    /// クラス。
    #[save(6)]
    pub class: ItemClass,
    /// 文字 (番号なら資源の番号)。無ければ空の文字列。
    #[save(7)]
    pub text: Name,
    /// 追加のバイト。
    #[save(8)]
    pub data: Vec<u8>,
}

/// テンプレートの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Form {
    /// DLGTEMPLATE。
    #[save(1)]
    Plain,
    /// DLGTEMPLATEEX。
    #[save(2)]
    Extended,
}

/// 解釈したテンプレート。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Template {
    /// 形。
    #[save(1)]
    pub form: Form,
    /// ヘルプの番号 (DLGTEMPLATE には無く 0)。
    #[save(2)]
    pub help_id: u32,
    /// WS_* と DS_* の様式。
    #[save(3)]
    pub style: u32,
    /// WS_EX_* の様式。
    #[save(4)]
    pub ex_style: u32,
    /// 位置と大きさ。
    #[save(5)]
    pub units: DlgRect,
    /// メニュー (無ければ `None`)。
    #[save(6)]
    pub menu: Option<Name>,
    /// ウィンドウのクラス (無ければ `None` で、ダイアログのクラス #32770)。
    #[save(7)]
    pub class: Option<Name>,
    /// 題名 (終わりの 0 を含まない UTF-16)。
    #[save(8)]
    pub title: Vec<u16>,
    /// 書体 (DS_SETFONT が無ければ `None`)。
    #[save(9)]
    pub font: Option<Font>,
    /// 項目 (並んだ順)。
    #[save(10)]
    pub items: Vec<Item>,
}

/// テンプレートを解釈できない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemplateError {
    /// バイトが足りない (`at` バイト目から読めない)。
    Truncated {
        /// 読もうとした位置。
        at: usize,
    },
    /// 版が 1 でない DLGTEMPLATEEX。
    Version(u16),
    /// 項目のクラスの番号が 0x80..=0x85 でない。
    ClassOrdinal(u16),
    /// 名前の欄の文字列に番号を書いた (題名は文字列だけ)。
    TitleOrdinal,
}

/// 読む位置を持つ切れ端。
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    /// 16 ビットの語を読んで進む。
    ///
    /// # 契約
    /// - 拒む: 2 バイトが残っていなければ `Truncated` で、位置は変えない
    /// - 後: 小さい端の 16 ビットの語。位置を 2 進める @test(templates_round_trip_through_the_encoder)
    /// - 変える: self.at
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 位置はどの値でも (切れ端の長さと比べるだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<u16, TemplateError>)]
    fn word(&mut self) -> Result<u16, TemplateError> {
        let value = self.peek()?;
        self.at = self.at.checked_add(2).ok_or(TemplateError::Truncated { at: self.at })?;
        Ok(value)
    }

    /// 32 ビットの語を読んで進む。
    ///
    /// # 契約
    /// - 拒む: 4 バイトが残っていなければ `Truncated` で、位置は変えない
    /// - 後: 小さい端の 32 ビットの語。位置を 4 進める @test(templates_round_trip_through_the_encoder)
    /// - 変える: self.at
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 位置はどの値でも (切れ端の長さと比べるだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<u32, TemplateError>)]
    fn dword(&mut self) -> Result<u32, TemplateError> {
        let quad = self.ahead::<4>()?;
        self.at = self.at.saturating_add(4);
        Ok(u32::from_le_bytes(quad))
    }

    /// 符号付きの 16 ビットの語を読んで進む。
    ///
    /// # 契約
    /// - 拒む: [`Reader::word`] と同じ
    /// - 後: 小さい端の符号付き 16 ビットの語 @test(templates_round_trip_through_the_encoder)
    /// - 変える: self.at
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 位置はどの値でも (切れ端の長さと比べるだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<i16, TemplateError>)]
    fn short(&mut self) -> Result<i16, TemplateError> {
        self.word().map(u16::cast_signed)
    }

    /// 1 バイトを読んで進む。
    ///
    /// # 契約
    /// - 拒む: 1 バイトが残っていなければ `Truncated` で、位置は変えない
    /// - 後: そのバイト。位置を 1 進める @test(templates_round_trip_through_the_encoder)
    /// - 変える: self.at
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 位置はどの値でも (切れ端の長さと比べるだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<u8, TemplateError>)]
    fn byte(&mut self) -> Result<u8, TemplateError> {
        let value = *self.bytes.get(self.at).ok_or(TemplateError::Truncated { at: self.at })?;
        self.at = self.at.checked_add(1).ok_or(TemplateError::Truncated { at: self.at })?;
        Ok(value)
    }

    /// 0 で終わる UTF-16 の文字列を読んで、終わりの 0 の後へ進む。
    ///
    /// # 契約
    /// - 拒む: 0 の語の前に切れ端が終われば `Truncated`
    /// - 後: 0 の前までの語 (0 を含まない)。位置は 0 の語の後 @test(templates_round_trip_through_the_encoder)
    /// - 変える: self.at
    /// - 失敗: 変えうる self.at — 読んだ語の分だけ進んだ所で止まる
    ///
    /// 篩型で絞らない: 位置はどの値でも (切れ端の長さと比べるだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<Vec<u16>, TemplateError>)]
    fn text(&mut self) -> Result<Vec<u16>, TemplateError> {
        let mut text = Vec::new();
        loop {
            let unit = self.word()?;
            if unit == 0 {
                return Ok(text);
            }
            text.push(unit);
        }
    }

    /// 名前の欄 (0 は無し、0xFFFF は次の語が番号、他は文字列の初めの語)。
    ///
    /// # 契約
    /// - 拒む: 読めなければ `Truncated`
    /// - 後: 0 なら `None`、0xFFFF なら次の語の番号、他はその語からの 0 で終わる文字列 @test(templates_round_trip_through_the_encoder) @kani(user_dialog_template_names)
    /// - 変える: self.at
    /// - 失敗: 変えうる self.at — 読んだ所まで進む
    ///
    /// 篩型で絞らない: 位置はどの値でも (切れ端の長さと比べるだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<Option<Name>, TemplateError>)]
    fn name(&mut self) -> Result<Option<Name>, TemplateError> {
        let first = self.peek()?;
        if first == 0 {
            self.word()?;
            return Ok(None);
        }
        if first == ORDINAL {
            self.word()?;
            return self.word().map(|id| Some(Name::Id(id)));
        }
        self.text().map(|text| Some(Name::Text(text)))
    }

    /// 次の 16 ビットの語を、進まずに読む。
    ///
    /// # 契約
    /// - 拒む: 2 バイトが残っていなければ `Truncated`
    /// - 後: 次の小さい端の 16 ビットの語 @test(templates_round_trip_through_the_encoder)
    ///
    /// 篩型で絞らない: 位置はどの値でも (切れ端の長さと比べるだけ)
    fn peek(&self) -> Result<u16, TemplateError> {
        Ok(u16::from_le_bytes(self.ahead::<2>()?))
    }

    /// 次の `N` バイトを、進まずに読む。
    ///
    /// # 契約
    /// - 拒む: `N` バイトが残っていなければ `Truncated`
    /// - 後: 位置からの `N` バイト @test(templates_round_trip_through_the_encoder)
    ///
    /// 篩型で絞らない: 位置はどの値でも (切れ端の長さと比べるだけ)
    fn ahead<const N: usize>(&self) -> Result<[u8; N], TemplateError> {
        let truncated = TemplateError::Truncated { at: self.at };
        let end = self.at.checked_add(N).ok_or(truncated)?;
        self.bytes.get(self.at..end).and_then(|bytes| <[u8; N]>::try_from(bytes).ok()).ok_or(truncated)
    }

    /// 位置を 4 バイトの境へ進める (テンプレートの初めから数える)。
    ///
    /// # 契約
    /// - 拒む: 境が切れ端の外でも拒まない (次の読みが `Truncated` を返す)。位置が尽きれば `Truncated`
    /// - 後: 位置を 4 の倍数へ切り上げた @test(templates_round_trip_through_the_encoder)
    /// - 変える: self.at
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 位置はどの値でも (切れ端の長さと比べるだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), TemplateError>)]
    fn align(&mut self) -> Result<(), TemplateError> {
        self.at = self.at.checked_add(3).ok_or(TemplateError::Truncated { at: self.at })? & !3;
        Ok(())
    }

    /// `len` バイトを写して進む。
    ///
    /// # 契約
    /// - 拒む: `len` バイトが残っていなければ `Truncated` で、位置は変えない
    /// - 後: そのバイトの写し。位置を `len` 進める @test(templates_round_trip_through_the_encoder)
    /// - 変える: self.at
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 位置と長さはどの値でも (切れ端の長さと比べるだけ)
    #[flux_rs::spec(fn(&mut Self, usize) -> Result<Vec<u8>, TemplateError>)]
    fn take(&mut self, len: usize) -> Result<Vec<u8>, TemplateError> {
        let end = self.at.checked_add(len).ok_or(TemplateError::Truncated { at: self.at })?;
        let taken = self.bytes.get(self.at..end).ok_or(TemplateError::Truncated { at: self.at })?.to_vec();
        self.at = end;
        Ok(taken)
    }

    /// 項目のクラスの欄。
    ///
    /// # 契約
    /// - 拒む: 読めなければ `Truncated`、番号が 0x80..=0x85 でなければ `ClassOrdinal`
    /// - 後: 番号ならその六つのシステムのクラス、文字列なら名前 (0 の欄は空の名前) @test(templates_round_trip_through_the_encoder) @test(unknown_class_ordinals_are_refused)
    /// - 変える: self.at
    /// - 失敗: 変えうる self.at — 読んだ所まで進む
    ///
    /// 篩型で絞らない: 位置はどの値でも (切れ端の長さと比べるだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<ItemClass, TemplateError>)]
    fn class(&mut self) -> Result<ItemClass, TemplateError> {
        Ok(match self.name()? {
            None => ItemClass::Named(Vec::new()),
            Some(Name::Text(text)) => ItemClass::Named(text),
            Some(Name::Id(0x80)) => ItemClass::Button,
            Some(Name::Id(0x81)) => ItemClass::Edit,
            Some(Name::Id(0x82)) => ItemClass::Static,
            Some(Name::Id(0x83)) => ItemClass::ListBox,
            Some(Name::Id(0x84)) => ItemClass::ScrollBar,
            Some(Name::Id(0x85)) => ItemClass::ComboBox,
            Some(Name::Id(other)) => return Err(TemplateError::ClassOrdinal(other)),
        })
    }

    /// 位置と大きさの四つの語。
    ///
    /// # 契約
    /// - 拒む: 読めなければ `Truncated`
    /// - 後: x・y・cx・cy の順の符号付き 16 ビットの語 @test(templates_round_trip_through_the_encoder)
    /// - 変える: self.at
    /// - 失敗: 変えうる self.at — 読んだ所まで進む
    ///
    /// 篩型で絞らない: 位置はどの値でも (切れ端の長さと比べるだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<DlgRect, TemplateError>)]
    fn units(&mut self) -> Result<DlgRect, TemplateError> {
        Ok(DlgRect { x: self.short()?, y: self.short()?, cx: self.short()?, cy: self.short()? })
    }

    /// 一つの項目 (4 バイトの境から)。
    ///
    /// # 契約
    /// - 拒む: 読めなければ `Truncated`、クラスの番号が六つの外なら `ClassOrdinal`
    /// - 後: 形 `form` の項目の頭・クラス・文字・追加のバイト @test(templates_round_trip_through_the_encoder)
    /// - 変える: self.at
    /// - 失敗: 変えうる self.at — 読んだ所まで進む
    ///
    /// 篩型で絞らない: 位置はどの値でも (切れ端の長さと比べるだけ)
    #[flux_rs::spec(fn(&mut Self, Form) -> Result<Item, TemplateError>)]
    fn item(&mut self, form: Form) -> Result<Item, TemplateError> {
        self.align()?;
        let (help_id, style, ex_style, units, id) = match form {
            Form::Plain => {
                let style = self.dword()?;
                let ex_style = self.dword()?;
                let units = self.units()?;
                (0, style, ex_style, units, u32::from(self.word()?))
            }
            Form::Extended => {
                let help_id = self.dword()?;
                let ex_style = self.dword()?;
                let style = self.dword()?;
                let units = self.units()?;
                (help_id, style, ex_style, units, self.dword()?)
            }
        };
        let class = self.class()?;
        let text = self.name()?.absent(Absent::Omitted, Name::Text(Vec::new()));
        let len = self.word()?;
        let data = self.take(usize::from(len))?;
        Ok(Item { help_id, style, ex_style, units, id, class, text, data })
    }
}

/// テンプレートを解釈する。
///
/// # 契約
/// - 拒む: バイトが足りなければ `Truncated`、版が 1 でない DLGTEMPLATEEX は `Version`、題名が番号なら `TitleOrdinal`、項目のクラスの番号が六つの外なら `ClassOrdinal`
/// - 後: 先頭の 2 語が 1 と 0xFFFF なら DLGTEMPLATEEX、他は DLGTEMPLATE として、頭・メニュー・クラス・題名・(DS_SETFONT なら) 書体・項目の数だけの項目 @test(templates_round_trip_through_the_encoder) @test(the_trial_startdlg_template_parses)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
pub fn parse(bytes: &[u8]) -> Result<Template, TemplateError> {
    let mut reader = Reader { bytes, at: 0 };
    let first = reader.word()?;
    let second = reader.word()?;
    let (form, help_id, style, ex_style) = if second == EXTENDED_SIGNATURE {
        if first != EXTENDED_VERSION {
            return Err(TemplateError::Version(first));
        }
        let help_id = reader.dword()?;
        let ex_style = reader.dword()?;
        let style = reader.dword()?;
        (Form::Extended, help_id, style, ex_style)
    } else {
        let style = u32::from(first) | u32::from(second) << 16;
        let ex_style = reader.dword()?;
        (Form::Plain, 0, style, ex_style)
    };
    let count = reader.word()?;
    let units = reader.units()?;
    let menu = reader.name()?;
    let class = reader.name()?;
    let title = match reader.name()? {
        None => Vec::new(),
        Some(Name::Text(text)) => text,
        Some(Name::Id(_)) => return Err(TemplateError::TitleOrdinal),
    };
    let font = if style & DS_SETFONT == 0 {
        None
    } else {
        let points = reader.word()?;
        let (weight, italic, charset) = match form {
            Form::Plain => (None, None, None),
            Form::Extended => (Some(reader.word()?), Some(reader.byte()?), Some(reader.byte()?)),
        };
        Some(Font { points, weight, italic, charset, face: reader.text()? })
    };
    let mut items = Vec::new();
    for _ in 0..count {
        items.push(reader.item(form)?);
    }
    Ok(Template { form, help_id, style, ex_style, units, menu, class, title, font, items })
}
