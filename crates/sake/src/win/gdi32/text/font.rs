//! フォント: 論理フォントを作る CreateFontIndirectA・CreateFontIndirectW・CreateFontA と、GetObjectA のフォント (LOGFONTA)。
//!
//! 全て Windows 実機 (guest/fonts.golden と guest/stock.golden、1252 の CI の画面) で測った:
//! - CreateFontIndirectA は LOGFONTA の名前の前の 28 バイトを値を確かめずにそのまま覚え (高さ 0・負の幅・太さ 1001・
//!   -1、印のバイト 2・0x80・0xFF、精度と品質の 0xFF も)、名前は最初の NUL まで、多くても 31 バイト (32 バイトの名前は
//!   31 バイトに切る) を覚える。同じ LOGFONTA からでも別のハンドルを作る。NULL は最後のエラーを変えずに NULL。
//! - GetObjectA は大きさ 60 (LOGFONTA) と 92 (LOGFONTW の大きさ) なら名前の前の 28 バイトと、名前を NUL まで書いて
//!   60 を返す (NUL の後ろは書かない)。他の 27 から 124 の大きさは LOGFONTA をその大きさまで書いて、大きさをそのまま
//!   返す。名前の NUL の後ろと 60 バイトより後ろは、Windows では前に使ったスタックの残り (実行ごとに違う値) を
//!   書く。sake はそこを 0 で埋める (スタックの残りの一つの値)。大きさ 0 は何も書かずに 0、出力先が NULL なら
//!   大きさ 0 と 60 で 60。最後のエラーは変えない。
//! - CreateFontA (guest/createfont.golden) は引数の LOGFONTA を作るのと同じ: 高さ・幅・傾き 2 つ・太さはそのまま、
//!   BYTE の欄 (斜体・下線・取り消し線・文字集合・精度 2 つ・品質・形) は引数の下位のバイトだけ (0x1FF は 0xFF、
//!   0x1234 は 0x34)、名前は最初の NUL まで、多くても 31 バイト (40 バイトの名前も 31 バイトに切る)。NULL の名前は空の
//!   名前。CP932 の名前のバイトもそのまま覚える (1252 の画面で測った。932 の画面では CP932 として正しい名前だけを扱う)。
//!   同じ引数からでも別のハンドルを作り、最後のエラーは変えない。
//! - CreateFontIndirectW (日本語版 Windows 実機 guest/fontw.ja-golden): LOGFONTW の名前の前の 28 バイトは A と同じく
//!   そのまま覚え、名前 (最初の NUL まで、多くても 32 単位) は既定の ANSI コードページのバイトにして覚える。GetObjectA は
//!   そのバイトを書き、32 バイトちょうどなら NUL を書かない (32 単位の ASCII、16 文字の全角)。NULL は最後のエラーを
//!   変えずに NULL。

use crate::win::cases::Gdi32Case;
use crate::win::abi::{self, Guest};
use crate::win::gdi32::{Life, Object};
use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use super::system::Choice;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::kernel32::codepage::cp932::{self, Invalid};
use crate::win::Reply;
use kome::Resource;
use crate::win::ctx::Ctx;
use crate::win::gdi32::{Gdi, Hgdi};
use crate::win::division::floor_div;

/// 論理フォントを作る関数。
pub static APIS: [Api; 7] = [
    api!(Gdi32, "CreateFontIndirectA", create_font_indirect_a),
    api!(Gdi32, "CreateFontIndirectExW", create_font_indirect_ex_w),
    api!(Gdi32, "CreateFontIndirectW", create_font_indirect_w),
    api!(Gdi32, "CreateFontA", create_font_a),
    api!(Gdi32, "CreateFontW", create_font_w),
    api!(Gdi32, "AddFontMemResourceEx", add_font_mem_resource_ex),
    api!(Gdi32, "RemoveFontMemResourceEx", remove_font_mem_resource_ex),
];

/// LOGFONTA の大きさ。
pub const LOGFONT_LEN: u32 = 60;
/// LOGFONTA の名前の前の部分の大きさ (高さから lfPitchAndFamily まで)。
const HEADER_LEN: usize = 28;
/// GetObjectA で測った最も小さい大きさと最も大きい大きさ (0 の他)。
const MEASURED_MIN: u32 = 27;
const MEASURED_MAX: u32 = 124;
/// GetObjectA が名前を NUL まで書いて 60 を返す大きさ (LOGFONTA と LOGFONTW の大きさ)。
const WHOLE_SIZES: [u32; 2] = [LOGFONT_LEN, 92];
/// LOGFONTA の名前の欄の大きさ。
pub const FACE_LEN: usize = 32;

/// 論理フォント (LOGFONTA の形)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Font {
    /// 名前の前の 7 語 (高さ、幅、傾き 2 つ、太さ、4 つの印のバイト、4 つの精度と形のバイト)。
    header: [u32; 7],
    /// 名前の欄の 32 バイト (後ろを NUL で埋める)。A の関数で作れば多くても 31 バイト、CreateFontIndirectW で作れば
    /// ANSI にした名前が欄を埋めて NUL の無いこともある (guest/fontw.ja-golden の ascii32・wide16)。
    face: [u8; FACE_LEN],
    /// 対応づいたフォント。作るときに名前が一致したメモリのフォントか機械のフォントの面があれば決まる。
    pub(in crate::win::gdi32) bound: Bound,
}

/// 論理フォントが名前で対応づいた実体。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    /// 対応づくフォントが無い。
    Nothing,
    /// 登録したフォント (AddFontMemResourceEx・AddFontResourceEx、Gdi の memfonts の登録の番号)。
    Memory(u32),
    /// 機械のフォントの面 (Gdi の system の添字)。
    System(super::system::SystemFace),
}

impl Font {
    /// 標準のオブジェクトの表 (build.rs が guest/stock.golden から作る `OUT_DIR/stock_table.rs`) のフォント。
    /// 名前は build.rs が最初の NUL で切って後ろを 0 で埋める。
    ///
    /// # 契約
    /// - 後: その 7 語と名前で、メモリのフォントに対応づかない @test(sake::guests stock::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn([u32; 7], [u8; _]) -> Font)]
    pub(in crate::win::gdi32) const fn stock_font(header: [u32; 7], face: [u8; FACE_LEN]) -> Font {
        Font { header, face, bound: Bound::Nothing }
    }

    /// 名前の前の 7 語。
    ///
    /// # 契約
    /// - 後: 作ったときの 7 語 @test(sake::guests dxfont::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 語はどの値でも (欄を返すだけ)
    #[flux_rs::spec(fn(&Self) -> &[u32; 7])]
    pub(super) const fn header(&self) -> &[u32; 7] {
        &self.header
    }

    /// 対応づいた登録したフォントの登録の番号。対応づいていなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 作るときに名前が一致した登録が無ければ `None`
    /// - 後: 作るときに名前が一致した登録の番号 @test(sake::guests gdifont::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self) -> Option<u32>)]
    pub const fn bound_memfont_id(&self) -> Option<u32> {
        match self.bound {
            Bound::Memory(id) => Some(id),
            Bound::Nothing | Bound::System(_) => None,
        }
    }

    /// メモリフォントの計測と描画に使う高さ。GetObjectA に返す元の値は変えない。
    ///
    /// # 契約
    /// - 後: 符号付きの lfHeight。0 は em 高さ 18 を指定する -18 として扱う @test(sake::guests gdifont0::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self) -> i32)]
    pub(in crate::win::gdi32) const fn effective_height(&self) -> i32 {
        match self.header[0].cast_signed() {
            0 => -18,
            height => height,
        }
    }

    /// # 契約
    /// - 後: lfWeight の 32 ビットの値 @test(sake::guests gdifont::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(in crate::win::gdi32) const fn weight(&self) -> u32 {
        self.header[4]
    }

    /// # 契約
    /// - 後: 太字を合成する太さ (700 以上) なら真 @test(sake::guests gdifont::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win::gdi32) const fn is_bold(&self) -> bool {
        self.weight() >= 700
    }

    /// # 契約
    /// - 後: lfItalic が 0 以外なら真 @test(sake::guests gdifont::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win::gdi32) const fn is_italic(&self) -> bool {
        self.header[5].to_le_bytes()[0] != 0
    }

    /// # 契約
    /// - 後: lfUnderline か lfStrikeOut が 0 以外なら真 @test(sake::guests sysfont::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win::gdi32) const fn is_decorated(&self) -> bool {
        let bytes = self.header[5].to_le_bytes();
        bytes[1] != 0 || bytes[2] != 0
    }

    /// # 契約
    /// - 後: lfCharSet (Windows 実機 guest/sysfont.golden: システムのフォントの tmCharSet は頼んだ値) @test(sake::guests sysfont::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 欄を写すだけ
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> u8)]
    pub(in crate::win::gdi32) const fn charset(&self) -> u8 {
        self.header[5].to_le_bytes()[3]
    }

    /// # 契約
    /// - 後: lfWidth の符号付きの値 @test(sake::guests glyphwidths::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 欄を写すだけ
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> i32)]
    pub(in crate::win::gdi32) const fn width(&self) -> i32 {
        self.header[1].cast_signed()
    }

    /// # 契約
    /// - 後: lfEscapement か lfOrientation が 0 以外なら真
    #[must_use]
    pub(in crate::win::gdi32) const fn is_turned(&self) -> bool {
        self.header[2] != 0 || self.header[3] != 0
    }

    /// 名前の無いときに機械のフォントの面を選ぶ欄。
    ///
    /// # 契約
    /// - 後: lfCharSet と lfPitchAndFamily @test(sake::guests facefall_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 欄を写すだけ
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> super::system::Asked)]
    pub(super) const fn asked(&self) -> super::system::Asked {
        super::system::Asked { charset: self.charset(), pitch_and_family: self.header[6].to_le_bytes()[3] }
    }

    /// # 契約
    /// - 後: lfQuality @test(sake::guests textsys::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 欄を写すだけ
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> u8)]
    pub(in crate::win::gdi32) const fn quality(&self) -> u8 {
        self.header[6].to_le_bytes()[2]
    }

    /// 名前 (lfFaceName の最初の NUL の前のバイト)。
    ///
    /// # 契約
    /// - 後: 名前の最初の 0 の前のバイト @test(sake::guests sysfont::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (切るだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> &[u8])]
    pub(in crate::win::gdi32) fn name(&self) -> &[u8] {
        self.face.split(|&byte| byte == 0).next().unwrap_or_default()
    }

    /// # 契約
    /// - 後: lfCharSet が SHIFTJIS_CHARSET (128) なら真 @test(sake::guests gdifont::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win::gdi32) const fn is_shiftjis(&self) -> bool {
        self.header[5].to_le_bytes()[3] == 0x80
    }

    /// LOGFONTA の 60 バイト (名前の NUL の後ろは 0)。
    ///
    /// # 契約
    /// - 後: 名前の前の 7 語と、NUL で終わり 0 で埋めた名前の 60 バイト @test(the_stock_scenario_translated_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
    #[flux_rs::spec(fn(&Self) -> [u8; 60])]
    pub fn logfont(&self) -> [u8; 60] {
        let mut bytes = [0u8; 60];
        let (head, face) = bytes.split_at_mut(HEADER_LEN);
        for (slot, word) in head.as_chunks_mut::<4>().0.iter_mut().zip(self.header) {
            *slot = word.to_le_bytes();
        }
        for (slot, byte) in face.iter_mut().zip(self.face) {
            *slot = byte;
        }
        bytes
    }

    /// LOGFONTA の 60 バイトから。名前は最初の NUL まで、多くても 31 バイト。
    ///
    /// # 契約
    /// - 後: 名前の前の 7 語と、名前の最初の NUL の前の (多くても 31 の) バイト。後ろは 0 @test(the_fonts_scenario_translated_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&[u8; 60]) -> Font)]
    pub fn from_logfont(bytes: &[u8; 60]) -> Font {
        let (head, face) = bytes.split_at(HEADER_LEN);
        let header = header_words(head);
        let mut kept = [0u8; FACE_LEN];
        for (slot, &byte) in kept.iter_mut().take(FACE_LEN - 1).zip(face) {
            if byte == 0 {
                break;
            }
            *slot = byte;
        }
        Font { header, face: kept, bound: Bound::Nothing }
    }

    /// 名前の NUL までのバイトの数 (NUL を含む)。
    ///
    /// # 契約
    /// - 後: 名前の最初の 0 の位置に 1 を足した数 (31 バイトの名前は 32)。NUL の無い 32 バイトの名前も 32 @test(the_fonts_scenario_translated_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self) -> usize)]
    pub fn face_len(&self) -> usize {
        let mut len = 0usize;
        for &byte in &self.face {
            if byte == 0 {
                break;
            }
            len = len.saturating_add(1);
        }
        len.saturating_add(1).min(FACE_LEN)
    }
}


/// 論理フォント `font` の名前 (既定の ANSI コードページ `code_page` のバイト) の対応づく実体: 名前 (ASCII の範囲で大文字と小文字を
/// 区別しない) の一致する登録したメモリのフォント、無ければ機械のフォントの面 ([`super::system::find`]、機械に無い名前の代わりの面も)。
///
/// # 契約
/// - 後: 一致する登録があればその添字、無ければ一致する機械のフォントの面、どちらも無ければ `Nothing` @test(sake::guests gdifont::the_default_host_matches_windows) @test(the_pgothic_dialog_font_has_measured_base_units)
///
/// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&Gdi, &Font, CodePage) -> Bound)]
fn bind(gdi: &Gdi, font: &Font, code_page: CodePage) -> Bound {
    let want: Vec<u8> = font.face.split(|&b| b == 0).next().unwrap_or_default().iter().map(u8::to_ascii_lowercase).collect();
    for registered in &gdi.memfonts {
        let have: Vec<u8> = registered.ttf.family.iter().map(|&u| u8::try_from(u).unwrap_or(0).to_ascii_lowercase()).take_while(|&b| b != 0).collect();
        if !have.is_empty() && have == want {
            return Bound::Memory(registered.id);
        }
    }
    super::system::find(&gdi.system, &font.face, font.asked(), code_page).map_or(Bound::Nothing, Bound::System)
}

/// # 契約
/// - 拒む: オブジェクトが尽きれば `Limit(Objects)`。kome の失敗なら `End`
/// - 後: NULL なら NULL (最後のエラーは変えない)。他は LOGFONTA を [`Font::from_logfont`] で覚えた新しいフォントのハンドル。読めなければ access violation @test(the_fonts_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。オブジェクトを足す前に止まれば何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn create_font_indirect_a(ctx: &mut Ctx<'_, '_, Gdi>, (logfont,): (u32,)) -> Result<Reply, End> {
    if logfont == 0 {
        return Ok(Reply::Return(0));
    }
    let bytes = match ctx.read_or_raise::<[u8; 60]>(Va::new(logfont))? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    add_font(ctx, Font::from_logfont(&bytes))
}

/// LOGFONTW の大きさ。
const LOGFONTW_LEN: usize = 92;
/// ENUMLOGFONTEXDVW の軸の数の位置 (LOGFONTW、三つの名前、DESIGNVECTOR の印の後)。
const AXES_AT: u32 = 352;
/// DESIGNVECTOR の軸の数の上限。
const MOST_AXES: u32 = 16;

/// LOGFONTW の名前の欄の UTF-16 の単位 `units` (最初の NUL まで) を既定の ANSI コードページ `code_page` の名前の欄にする。
///
/// # 契約
/// - 拒む: ANSI にできない文字があれば `WideNameNotInAnsi`、ANSI で 32 バイトを超えれば `WideNameOver32AnsiBytes`
/// - 後: ANSI のバイトを前に置き、後ろを 0 で埋めた 32 バイト (32 バイトちょうどなら NUL は無い)
///
/// 篩型で絞らない: 単位はどの値でも (変換するだけ)
#[flux_rs::spec(fn(&[u16], CodePage) -> Result<[u8; _], Gdi32Case>)]
fn wide_face(units: &[u16], code_page: CodePage) -> Result<[u8; FACE_LEN], Gdi32Case> {
    let name = units.split(|&unit| unit == 0).next().unwrap_or_default();
    let bytes = crate::win::kernel32::codepage::ansi(name, code_page).ok_or(Gdi32Case::WideNameNotInAnsi)?;
    padded(&bytes).ok_or(Gdi32Case::WideNameOver32AnsiBytes)
}

/// ANSI の名前 `bytes` を名前の欄 (32 バイト) に置く。
///
/// # 契約
/// - 拒む: 32 バイトを超えれば `None`
/// - 後: `bytes` を前に置き、後ろを 0 で埋めた 32 バイト @kani(gdi_font_padded)
///
/// 篩型で絞らない: 名前はどの長さでも (長さを比べて写すだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<[u8; _]>)]
fn padded(bytes: &[u8]) -> Option<[u8; FACE_LEN]> {
    if bytes.len() > FACE_LEN {
        return None;
    }
    let mut face = [0u8; FACE_LEN];
    for (slot, byte) in face.iter_mut().zip(bytes) {
        *slot = *byte;
    }
    Some(face)
}

/// # 契約
/// - 拒む: [`wide_face`] の拒む名前、オブジェクトが尽きれば `Limit(Objects)`。kome の失敗なら `End`
/// - 後: NULL なら NULL (最後のエラーは変えない)。他は名前の前の 28 バイトと ANSI にした名前を覚えた新しいフォントのハンドル (最後のエラーは変えない)。読めなければ access violation @test(sake::guests fontw_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。オブジェクトを足す前に止まれば何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn create_font_indirect_w(ctx: &mut Ctx<'_, '_, Gdi>, (logfont,): (u32,)) -> Result<Reply, End> {
    const API: &str = "CreateFontIndirectW";
    if logfont == 0 {
        return Ok(Reply::Return(0));
    }
    let bytes = match ctx.read_or_raise::<[u8; LOGFONTW_LEN]>(Va::new(logfont))? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let (head, name) = bytes.split_at(HEADER_LEN);
    let units: Vec<u16> = name.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    let face = wide_face(&units, ctx.core().code_page).map_err(|case| unsupported(API, case))?;
    add_font(ctx, Font { header: header_words(head), face, bound: Bound::Nothing })
}

/// 軸の数 `axes` のフォントを作れるか。
///
/// # 契約
/// - 拒む: 最上位のビットの立つ数 (Windows は構造体の外を写して止まる) は `None`
/// - 後: [`MOST_AXES`] までなら真 @kani(gdi_font_axes) @test(sake::guests fontexw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<bool>)]
const fn axes_fit(axes: u32) -> Option<bool> {
    if axes & 0x8000_0000 != 0 { None } else { Some(axes <= MOST_AXES) }
}

/// ENUMLOGFONTEXDVW から論理フォントを作る。
///
/// Windows (guest/fontexw.golden): 前の LOGFONTW だけが面を決め、全体の名前・形の名前・文字集合の名前・DESIGNVECTOR の印と軸の値は、
/// 可変でない面の結び方を変えない。軸の数が 16 を超えれば作らない。
///
/// # 契約
/// - 拒む: 軸の数の上位のビットが立つもの (Windows は構造体の外を写して止まる) は `NegativeLength`、[`wide_face`] の拒む名前、[`add_font`] の拒むもの
/// - 後: 軸の数が 16 を超えれば NULL、他は前の LOGFONTW の [`create_font_indirect_w`] と同じフォント。最後のエラーは変えない @test(sake::guests fontexw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。オブジェクトを足す前に止まれば何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn create_font_indirect_ex_w(ctx: &mut Ctx<'_, '_, Gdi>, (font,): (u32,)) -> Result<Reply, End> {
    const API: &str = "CreateFontIndirectExW";
    let axes = match ctx.read_or_raise::<[u8; 4]>(Va::new(font.wrapping_add(AXES_AT)))? {
        Ok(axes) => u32::from_le_bytes(axes),
        Err(reply) => return Ok(reply),
    };
    match axes_fit(axes) {
        None => Err(unsupported(API, Gdi32Case::NegativeLength)),
        Some(false) => Ok(Reply::Return(0)),
        Some(true) => create_font_indirect_w(ctx, (font,)),
    }
}

/// LOGFONT の名前の前の 28 バイト `head` を 7 つの語にする (足りない語は 0)。
///
/// # 契約
/// - 後: 4 バイトずつ little endian で読んだ多くても 7 つの語、残りは 0
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> [u32; _])]
fn header_words(head: &[u8]) -> [u32; 7] {
    let mut header = [0u32; 7];
    for (word, slot) in header.iter_mut().zip(head.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*slot);
    }
    header
}

/// 論理フォント `font` を名前の実体 ([`bind`]) に結んで新しいハンドルにする。
///
/// # 契約
/// - 拒む: オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 結んだフォントの新しいハンドルを返す (最後のエラーは変えない) @test(the_fonts_scenario_translated_matches_windows) @test(sake::guests fontw_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: フォントはどの値でも (結んで覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Font) -> Result<Reply, End>)]
fn add_font(ctx: &mut Ctx<'_, '_, Gdi>, mut font: Font) -> Result<Reply, End> {
    font.bound = bind(ctx.dll(), &font, ctx.core().code_page);
    let handle = ctx.dll_mut().insert(Object::Font(font, Life::Live)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// CreateFont の引数: 高さ、幅、傾き 2 つ、太さ、斜体、下線、打ち消し線、文字集合、出力と切り取りの精度、品質、形、名前の番地。
type Arguments = (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32);

/// 引数から作る論理フォント。
///
/// # 契約
/// - 拒む: 読めない名前、932 の画面で CP932 として正しくない名前、オブジェクトが尽きれば `Limit(Objects)`。kome の失敗なら `End`
/// - 後: 高さ・幅・傾き 2 つ・太さの語、BYTE の欄の 8 つの引数の下位のバイト、名前の最初の NUL の前の多くても 31 バイト (NULL は空) の新しいフォントのハンドル (最後のエラーは変えない) @test(sake::guests createfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。オブジェクトを足す前に止まれば何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Arguments) -> Result<Reply, End>)]
fn create_font_a(ctx: &mut Ctx<'_, '_, Gdi>, arguments: Arguments) -> Result<Reply, End> {
    const API: &str = "CreateFontA";
    let mut face = [0u8; FACE_LEN];
    let name = arguments.13;
    if name != 0 {
        for (offset, slot) in (0u32..).zip(face.iter_mut().take(FACE_LEN - 1)) {
            let mut byte = [0u8; 1];
            match abi::read_into(ctx.core().process, ctx.env(), Va::new(name.wrapping_add(offset)), &mut byte).or_fault()? {
                Ok(()) => {}
                Err(_) => return Err(unsupported(API, Gdi32Case::UnreadableName)),
            }
            if byte == [0] {
                break;
            }
            *slot = byte[0];
        }
    }
    if ctx.core().code_page == CodePage::Japanese && cp932::decode(face.split(|&byte| byte == 0).next().unwrap_or_default(), Invalid::Fail).is_err() {
        return Err(unsupported(API, Gdi32Case::NameInvalidCp932));
    }
    add_font(ctx, Font { header: header_of(arguments), face, bound: Bound::Nothing })
}

/// CreateFont の引数の LOGFONT の名前の前の 7 語。
///
/// # 契約
/// - 後: 高さ・幅・傾き 2 つ・太さはそのまま、斜体から文字集合までと、精度 2 つ・品質・形は引数の下位のバイトを並べた語 @kani(gdi_font_header) @test(sake::guests createfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (並べるだけ)
#[flux_rs::spec(fn(Arguments) -> [u32; 7])]
fn header_of((height, width, escapement, orientation, weight, italic, underline, strike_out, char_set, out_precision, clip_precision, quality, pitch_and_family, _): Arguments) -> [u32; 7] {
    let bytes = |values: [u32; 4]| u32::from_le_bytes(values.map(|value| value.to_le_bytes()[0]));
    [height, width, escapement, orientation, weight, bytes([italic, underline, strike_out, char_set]), bytes([out_precision, clip_precision, quality, pitch_and_family])]
}

/// CreateFontW: 引数から作る論理フォント (W の名前)。
///
/// # 契約
/// - 拒む: NULL か読めない名前は `UnreadableName`、32 単位までに NUL の無い名前は `NameWithoutNul`、[`wide_face`] の拒む名前、オブジェクトが尽きれば `Limit(Objects)`。kome の失敗なら `End`
/// - 後: [`header_of`] の語と、ANSI にした名前の新しいフォントのハンドル (最後のエラーは変えない) @test(sake::guests widefont_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。オブジェクトを足す前に止まれば何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Arguments) -> Result<Reply, End>)]
fn create_font_w(ctx: &mut Ctx<'_, '_, Gdi>, arguments: Arguments) -> Result<Reply, End> {
    const API: &str = "CreateFontW";
    let name = abi::read_wide(ctx.core().process, ctx.env(), Va::new(arguments.13), FACE_LEN).or_unsupported(API, Gdi32Case::UnreadableName)?;
    let name = name.ok_or(unsupported(API, Gdi32Case::NameWithoutNul))?;
    let face = wide_face(name.units(), ctx.core().code_page).map_err(|case| unsupported(API, case))?;
    add_font(ctx, Font { header: header_of(arguments), face, bound: Bound::Nothing })
}

/// GetObjectA のフォント: LOGFONTA を大きさの分まで書く。
///
/// # 契約
/// - 拒む: 出力先が NULL で 0 と 60 でない大きさ、1 から 26 か 124 より大きい大きさ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら 60。大きさ 0 は何も書かずに 0。60 と 92 は名前の前の 28 バイトと名前を NUL まで書いて 60。他は LOGFONTA (60 バイトより後ろは 0) を大きさの分まで書いて大きさを返す (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows) @test(the_fonts_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Font, u32, u32) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn font_object(ctx: &mut Ctx<'_, '_, Gdi>, font: &Font, size: u32, out: u32) -> Result<Reply, End> {
    const API: &str = "GetObjectA";
    if out == 0 {
        if size != 0 && size != LOGFONT_LEN {
            return Err(unsupported(API, Gdi32Case::FontNullOutOtherSize));
        }
        return Ok(Reply::Return(LOGFONT_LEN));
    }
    if size == 0 {
        return Ok(Reply::Return(0));
    }
    if !(MEASURED_MIN..=MEASURED_MAX).contains(&size) {
        return Err(unsupported(API, Gdi32Case::FontSizeOneTo26OrAbove124));
    }
    let logfont = font.logfont();
    let (shown, answer): (Vec<u8>, u32) = if WHOLE_SIZES.contains(&size) {
        (logfont.get(..HEADER_LEN.saturating_add(font.face_len())).unwrap_or(&logfont).to_vec(), LOGFONT_LEN)
    } else {
        (logfont.iter().copied().chain(core::iter::repeat(0)).zip(0..size).map(|(byte, _)| byte).collect(), size)
    };
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &shown).or_unsupported(API, Gdi32Case::UnwritableOut)?;
    Ok(Reply::Return(answer))
}

/// GDI の AddFontMemResourceEx: メモリにあるフォントを登録する。
///
/// 実機で測った規則 (guest/gdifont.golden): NULL か大きさ 0 なら NULL。登録できればハンドルと、
/// 数の出力先にフォントの数 (cp932 のカバレッジがなければ 1、あれば charset つきの face を数えて 2)。同じフォントを重ねて登録できる (外すのは登録の数だけ要る)。
///
/// # 契約
/// - 前: `font` に大きさの分だけゲストのメモリがある
/// - 拒む: 読めないフォントのバイト列、TrueType でないか読めない表、複合のグリフのあるフォント、NULL の数の出力先、書けない出力先なら `End`
/// - 後: NULL か大きさ 0 なら NULL。他は登録してハンドルを返し、数にフォントの数 (cp932 のカバレッジがなければ 1、あれば 2) を書く。最後のエラーは変えない @test(sake::guests gdifont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn add_font_mem_resource_ex(ctx: &mut Ctx<'_, '_, Gdi>, (font, size, _reserved, count): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "AddFontMemResourceEx";
    if font == 0 || size == 0 {
        return Ok(Reply::Return(0));
    }
    let len = crate::guest::host_len(size);
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(font), len).or_unsupported(API, Gdi32Case::UnreadableFontBytes)?;
    let parsed = crate::win::gdi32::text::ttf::parse(&bytes).ok_or(unsupported(API, Gdi32Case::UnreadableTrueTypeFont))?;
    if count == 0 {
        return Err(unsupported(API, Gdi32Case::NullCountOut));
    }
    let count_value = face_count(&parsed);
    let handle = ctx.dll_mut().register(Source::Memory, parsed, &bytes);
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(count), &count_value.to_le_bytes()).or_unsupported(API, Gdi32Case::UnwritableOut)?;
    Ok(Reply::Return(handle))
}

/// GDI の RemoveFontMemResourceEx: 登録したフォントを外す。重ねた登録はその数だけ外すまで残る。
///
/// # 契約
/// - 拒む: なし
/// - 後: 登録のあるハンドルなら外して TRUE。無ければ FALSE。最後のエラーは変えない @test(sake::guests gdifont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — なし
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn remove_font_mem_resource_ex(ctx: &mut Ctx<'_, '_, Gdi>, (handle,): (u32,)) -> Result<Reply, End> {
    if let Some(at) = ctx.dll().memfonts.iter().position(|registered| registered.id == handle && registered.source == Source::Memory) {
        ctx.dll_mut().memfonts.remove(at);
        return Ok(Reply::Return(TRUE));
    }
    Ok(Reply::Return(FALSE))
}

/// ダイアログの基準の単位を決める英字 (GetTextExtentPoint の幅を 26 で割って半分上に丸める)。
const LETTERS: &[u8; 52] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// 書体の基準の単位を決められない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BaseUnitsError {
    /// 生きたフォントのハンドルでない。
    NotFont,
    /// メモリのフォント (AddFontMemResourceEx) にも機械のフォントの面にも名前で結びつかない書体。
    Unbound,
    /// 機械のフォントの面の寸法を引けない ([`super::system::SystemError`])。
    System(super::system::SystemError),
    /// 大きさか幅が決まらない。
    Unsized,
}

impl Gdi {
    /// ダイアログのテンプレートの書体 (DS_SETFONT) のフォントを作る: CreateFontA (高さ `height`、太さ `weight` (古い DLGTEMPLATE は太さを持たず `None` で、400)、
    /// 文字集合 [`super::system::dialog_charset`]、他の欄は 0、名前 `face`) と同じ。Windows 実機 (guest/dialog.golden の font.*・guest/fontsubst.ja-golden の dialog.*)。
    ///
    /// # 契約
    /// - 拒む: オブジェクトが尽きれば `None`
    /// - 後: 高さ `height`・太さ `weight`・名前 `face` (31 バイトまで、既定の ANSI コードページ `code_page`) の新しいフォントのハンドル。同じ名前のメモリのフォントか機械のフォントの面があればそれに結び、lfPitchAndFamily は [`super::system::dialog_pitch`]。無ければ結ばない @test(sake::guests dialog::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 高さと太さはどの値でも (LOGFONTA の欄に写すだけ)
    #[flux_rs::spec(fn(&mut Self, i32, Option<u16>, &[u8], CodePage) -> Option<Hgdi>)]
    pub(in crate::win) fn dialog_font(&mut self, height: i32, weight: Option<u16>, face: &[u8], code_page: CodePage) -> Option<Hgdi> {
        let mut kept = [0u8; FACE_LEN];
        for (slot, &byte) in kept.iter_mut().take(FACE_LEN - 1).zip(face) {
            *slot = byte;
        }
        let mut font = Font { header: [height.cast_unsigned(), 0, 0, 0, u32::from(weight.unwrap_or(400)), u32::from_le_bytes([0, 0, 0, super::system::dialog_charset(code_page)]), 0], face: kept, bound: Bound::Nothing };
        font.bound = match bind(self, &font, code_page) {
            // 名前の無い書体のダイアログは、選んだ面ではなく System を使う (Windows 実機 guest/fontsubst.c の無い書体のダイアログ)。
            Bound::System(face) if face.choice == Choice::Mapped => Bound::Nothing,
            bound @ (Bound::System(_) | Bound::Memory(_) | Bound::Nothing) => bound,
        };
        if let Bound::System(face) = font.bound {
            let fixed = self.system.get(face.file)?.faces.get(face.face)?.fixed_pitch;
            font.header[6] = u32::from_le_bytes([0, 0, 0, super::system::dialog_pitch(face.choice, code_page, weight.is_some(), fixed)]);
        }
        self.insert(Object::Font(font, Life::Live))
    }

    /// 論理フォント `font` (0 なら DC を作ったときのフォント SYSTEM_FONT) の LOGFONTA。
    ///
    /// # 契約
    /// - 拒む: 生きたフォントでなければ `None`
    /// - 後: [`Font::logfont`] のバイト @test(sake::guests sfxpress::the_default_host_matches_windows) @test(sake::guests sfxrich_matches_japanese_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self, Hgdi) -> Option<[u8; 60]>)]
    pub(in crate::win) fn logfont_of(&self, font: Hgdi) -> Option<[u8; 60]> {
        let font = if font.0 == 0 { self.stock(crate::win::gdi32::SYSTEM_FONT)? } else { font };
        match self.get(font) {
            Some(Object::Font(logical, Life::Live)) => Some(logical.logfont()),
            _ => None,
        }
    }

    /// フォント `font` の基準の単位 (平均の幅, 高さ): 幅は 52 の英字の幅を 26 で割って 1 を足し 2 で割った数、高さは
    /// tmHeight (Windows 実機 guest/dialog.golden: 英字の幅 303・tmHeight 12 の書体で 6 と 12)。
    ///
    /// # 契約
    /// - 拒む: 生きたフォントでなければ `NotFont`、メモリのフォントにも機械のフォントの面にも結びつかなければ `Unbound`、機械のフォントの寸法を引けなければ `System`、大きさか幅が決まらないか 32 ビットに収まらなければ `Unsized`
    /// - 後: (英字の幅 / 26 + 1) / 2 と tmHeight (機械のフォントは輪郭の送り幅を大きさにした値の和と em の画素の数) @test(sake::guests dialog::the_default_host_matches_windows) @test(the_pgothic_dialog_font_has_measured_base_units)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, Hgdi) -> Result<(i32, i32), BaseUnitsError>)]
    pub(in crate::win) fn base_units(&self, font: Hgdi) -> Result<(i32, i32), BaseUnitsError> {
        let Some(Object::Font(logical, Life::Live)) = self.get(font) else { return Err(BaseUnitsError::NotFont) };
        let (width, height) = match logical.bound {
            Bound::Nothing => return Err(BaseUnitsError::Unbound),
            Bound::Memory(id) => {
                let ttf = self.registered(id).ok_or(BaseUnitsError::Unbound)?;
                let height = super::truetype::metrics(ttf, logical).and_then(|metrics| metrics.first().copied()).ok_or(BaseUnitsError::Unsized)?;
                (super::metrics::measure_memfont(ttf, logical, LETTERS, 0, false).map_err(|_| BaseUnitsError::Unsized)?.width, height)
            }
            Bound::System(face) => {
                let height = super::system::height(&self.system, face, logical).map_err(BaseUnitsError::System)?;
                let mut width = 0i64;
                for &letter in LETTERS {
                    let advance = super::system::advance(&self.system, face, logical, u32::from(letter)).map_err(BaseUnitsError::System)?;
                    width = width.saturating_add(i64::from(advance));
                }
                (width, i64::from(height))
            }
        };
        let across = floor_div(floor_div(width, 26).saturating_add(1), 2);
        Ok((i32::try_from(across).map_err(|_| BaseUnitsError::Unsized)?, i32::try_from(height).map_err(|_| BaseUnitsError::Unsized)?))
    }

    /// フォント `font` を選んだ Edit の、文字の左の余白 (画素)。
    ///
    /// Windows (guest/dxmenu.golden と guest/dxmenuja.golden の pixels): 文字の枠の左へはみ出す字の無い面 (hhea の minLeftSideBearing が
    /// 0 以上) は 0、はみ出す面は基準の単位の幅の半分。
    ///
    /// # 契約
    /// - 拒む: [`Gdi::base_units`] の拒むもの、はみ出しが基準の単位の幅の半分より小さいか、hhea の無い面 (測っていない) なら `Unsized`
    /// - 後: 上の余白 @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests dxmenuja::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 余白はフォントで決まる (狭い面は負にもなりうる)
    #[flux_rs::spec(fn(&Self, Hgdi) -> Result<i32, BaseUnitsError>)]
    pub(in crate::win) fn edit_margin(&self, font: Hgdi) -> Result<i32, BaseUnitsError> {
        let Some(Object::Font(logical, Life::Live)) = self.get(font) else { return Err(BaseUnitsError::NotFont) };
        let (bearing, upm) = match logical.bound {
            Bound::Nothing => return Err(BaseUnitsError::Unbound),
            Bound::Memory(id) => {
                let ttf = self.registered(id).ok_or(BaseUnitsError::Unbound)?;
                (ttf.left_bearing.ok_or(BaseUnitsError::Unsized)?, ttf.upm)
            }
            Bound::System(at) => {
                let face = self.system.get(at.file).and_then(|file| file.faces.get(at.face)).ok_or(BaseUnitsError::Unbound)?;
                (face.left_bearing, face.upm)
            }
        };
        if bearing >= 0 {
            return Ok(0);
        }
        let half = self.base_units(font)?.0.wrapping_div(2);
        let ppem = logical.effective_height().unsigned_abs();
        let over = super::system::scaled(u32::from(bearing.unsigned_abs()), ppem, upm).ok_or(BaseUnitsError::Unsized)?;
        if over < half { Err(BaseUnitsError::Unsized) } else { Ok(half) }
    }

}

/// 登録したフォントの出どころ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// AddFontMemResourceEx (ハンドルで外す)。
    Memory,
    /// AddFontResourceEx のファイル (道筋で外す)。
    File(crate::host::FoldedPath),
}

/// 登録したフォント。
#[derive(Debug)]
pub struct Registered {
    /// 登録の番号 (メモリのフォントのハンドル)。
    pub id: u32,
    /// 出どころ。
    pub source: Source,
    /// 読んだフォント。
    pub ttf: super::ttf::Ttf,
    /// 中身 (GetFontData が表のまま答える)。
    pub(super) bytes: std::rc::Rc<[u8]>,
}

/// 登録の数え方: OS/2 に cp932 のカバレッジのあるフォントは文字集合つきの面が別に数えられて 2、他は 1
/// (Windows 実機 guest/gdifont.golden の mf.count、guest/fontfilew.ja-golden の add)。
///
/// # 契約
/// - 後: cp932 のカバレッジがあれば 2、なければ 1 @test(sake::guests gdifont::the_default_host_matches_windows) @test(sake::guests fontfilew_matches_japanese_windows)
///
/// 篩型で絞らない: フォントはどの値でも (印を見るだけ)
#[flux_rs::spec(fn(&super::ttf::Ttf) -> u32)]
pub(in crate::win::gdi32) fn face_count(ttf: &super::ttf::Ttf) -> u32 {
    if ttf.os2.is_some_and(|os2| os2.cp932) { 2 } else { 1 }
}

impl Gdi {
    /// 中身が `bytes` のフォント `ttf` を出どころ `source` で登録し、登録の番号を返す。
    ///
    /// # 契約
    /// - 後: 次の番号で最後に足して、その番号を返す (番号は 1 始まりで減らない) @test(sake::guests gdifont::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: フォントはどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, Source, super::ttf::Ttf, &[u8]) -> u32)]
    pub(in crate::win::gdi32) fn register(&mut self, source: Source, ttf: super::ttf::Ttf, bytes: &[u8]) -> u32 {
        let id = self.next_memfont;
        self.next_memfont = self.next_memfont.wrapping_add(1);
        self.memfonts.push(Registered { id, source, ttf, bytes: bytes.into() });
        id
    }

    /// 登録の番号 `id` のフォント。
    ///
    /// # 契約
    /// - 拒む: 外したか無い番号なら `None`
    /// - 後: 外していない登録ならそのフォント、なければ `None` @test(sake::guests gdifont::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Option<&super::ttf::Ttf>)]
    pub(in crate::win::gdi32) fn registered(&self, id: u32) -> Option<&super::ttf::Ttf> {
        self.registration(id).map(|registered| &registered.ttf)
    }

    /// 登録の番号 `id` の登録。
    ///
    /// # 契約
    /// - 拒む: 外したか無い番号なら `None`
    /// - 後: 外していない登録ならその登録 @test(sake::guests texttable::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Option<&Registered>)]
    pub(super) fn registration(&self, id: u32) -> Option<&Registered> {
        self.memfonts.iter().find(|registered| registered.id == id)
    }
}

#[cfg(kani)]
mod proofs;
