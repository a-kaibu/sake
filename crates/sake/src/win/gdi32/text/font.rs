//! フォント: 論理フォントを作る CreateFontIndirectA・CreateFontA と、GetObjectA のフォント (LOGFONTA)。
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

use crate::win::cases::Gdi32Case;
use crate::win::abi::{self, Guest};
use crate::win::gdi32::{Life, Object};
use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::kernel32::codepage::cp932::{self, Invalid};
use crate::win::Reply;
use kome::Resource;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

/// 論理フォントを作る関数。
pub static APIS: [Api; 4] = [
    api!(Gdi32, "CreateFontIndirectA", create_font_indirect_a),
    api!(Gdi32, "CreateFontA", create_font_a),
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
    /// 名前の 31 バイト (後ろを NUL で埋める。LOGFONTA の名前の欄の最後の NUL は含まない)。
    face: [u8; FACE_LEN - 1],
    /// 対応づいたメモリのフォント (Gdi の memfonts の添字 + 1。無ければ 0)。作るときに名前が一致した登録があれば決まる。
    memfont: u32,
}

impl Font {
    /// 標準のオブジェクトの表 (build.rs が guest/stock.golden から作る `OUT_DIR/stock_table.rs`) のフォント。
    /// 名前は build.rs が最初の NUL で切って後ろを 0 で埋める。
    ///
    /// # 契約
    /// - 後: その 7 語と名前で、メモリのフォントに対応づかない @test(sake::guests stock::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win::gdi32) const fn stock_font(header: [u32; 7], face: [u8; FACE_LEN - 1]) -> Font {
        Font { header, face, memfont: 0 }
    }

    /// 対応づいたメモリのフォントの Gdi の memfonts の添字。対応づいていなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 作るときに名前が一致した登録が無ければ `None`
    /// - 後: 作るときに名前が一致した登録の添字 @test(sake::guests gdifont::the_default_host_matches_windows)
    #[must_use]
    pub fn bound_memfont_slot(&self) -> Option<usize> {
        usize::try_from(self.memfont.checked_sub(1)?).ok()
    }

    /// メモリフォントの計測と描画に使う高さ。GetObjectA に返す元の値は変えない。
    ///
    /// # 契約
    /// - 後: 符号付きの lfHeight。0 は em 高さ 18 を指定する -18 として扱う @test(sake::guests gdifont0::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win::gdi32) const fn effective_height(&self) -> i32 {
        match self.header[0].cast_signed() {
            0 => -18,
            height => height,
        }
    }

    /// # 契約
    /// - 後: lfWeight の 32 ビットの値 @test(sake::guests gdifont::the_default_host_matches_windows)
    #[must_use]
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
    pub fn from_logfont(bytes: &[u8; 60]) -> Font {
        let (head, face) = bytes.split_at(HEADER_LEN);
        let mut header = [0u32; 7];
        for (word, slot) in header.iter_mut().zip(head.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*slot);
        }
        let mut kept = [0u8; FACE_LEN - 1];
        for (slot, &byte) in kept.iter_mut().zip(face) {
            if byte == 0 {
                break;
            }
            *slot = byte;
        }
        Font { header, face: kept, memfont: 0 }
    }

    /// 名前の NUL までのバイトの数 (NUL を含む)。
    ///
    /// # 契約
    /// - 後: 名前の最初の 0 の位置に 1 を足した数 (31 バイトの名前は 32) @test(the_fonts_scenario_translated_matches_windows)
    #[must_use]
    pub fn face_len(&self) -> usize {
        let mut len = 0usize;
        for &byte in &self.face {
            if byte == 0 {
                break;
            }
            len = len.saturating_add(1);
        }
        len.saturating_add(1)
    }
}


/// UTF-16 の並びの ASCII を小文字に畳む。
///
/// 篩型で絞らない: 単位は任意の UTF-16 の並び
///
/// # 契約
/// - 後: ASCII の大文字だけ小文字にした並び (最初の NUL まで)
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::sig(fn(&[u16]) -> Vec<u16>)]
fn fold_units(units: &[u16]) -> Vec<u16> {
    let folded: Vec<u16> = units.iter().map(|&u| if (0x41..=0x5A).contains(&u) { u + 0x20 } else { u }).collect();
    let end = folded.iter().position(|&u| u == 0).unwrap_or(folded.len());
    folded[..end].to_vec()
}

/// cp932 の名前 (最初の NUL まで) を UTF-16 にして ASCII を畳んだもの。
///
/// 篩型で絞らない: 名前は任意のバイト列
///
/// # 契約
/// - 後: 変換できないバイトは置き換えた UTF-16 の並び (ASCII は小文字)
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::sig(fn(&[u8]) -> Vec<u16>)]
fn face_units(face: &[u8]) -> Vec<u16> {
    let bytes: Vec<u8> = face.split(|&b| b == 0).next().unwrap_or_default().to_vec();
    if bytes.is_empty() {
        return Vec::new();
    }
    fold_units(&cp932::decode(&bytes, Invalid::Replace).unwrap_or_default())
}

/// 登録したメモリのフォントの添字 + 1: 名前 (cp932 を UTF-16 に読み、ASCII の範囲で大文字と小文字を区別しない) が一致するもの。
///
/// # 契約
/// - 後: 一致する登録があれば添字 + 1、無ければ 0 @test(sake::guests gdifont::the_default_host_matches_windows)
fn match_memfont(ctx: &Ctx<'_, '_, Gdi>, face: &[u8]) -> u32 {
    let want = face_units(face);
    if want.is_empty() {
        return 0;
    }
    for (index, (_, ttf)) in ctx.dll().memfonts.iter().enumerate() {
        if ttf.families.iter().any(|name| fold_units(name) == want) {
            return u32::try_from(index).unwrap_or(0).saturating_add(1);
        }
    }
    0
}

/// システムのフォントの候補 (Windows に付属するフォントのファイルの名前)。
const SYSTEM_FONT_FILES: [&str; 4] = ["msgothic.ttc", "msmincho.ttc", "meiryo.ttc", "meiryob.ttc"];

/// システムのフォントを名前で探して載せ、登録の添字 + 1 を返す。
///
/// 篩型で絞らない: 名前は任意のバイト列で、返す添字は任意の範囲
///
/// # 契約
/// - 後: 名前 (cp932) に一致するファミリ名を持つ面がシステムのフォントにあれば、memfonts に載せて添字 + 1。無ければ 0。ファイルのバイト列は gdi.system_font_files に覚える (無いファイルも覚えて再び読まない)
/// - 変える: ctx
/// - 失敗: 何も変えない
#[flux_rs::sig(fn(&mut Ctx<Gdi>, &[u8]) -> u32)]
fn load_system_font(ctx: &mut Ctx<'_, '_, Gdi>, face: &[u8]) -> u32 {
    let want = face_units(face);
    if want.is_empty() {
        return 0;
    }
    for name in SYSTEM_FONT_FILES {
        let (gdi, _, env) = ctx.parts();
        if !gdi.system_font_files.contains_key(name) {
            let bytes = env.host.system_font_file(name);
            gdi.system_font_files.insert(name, bytes);
        }
        let gdi = ctx.dll_mut();
        let Some(Some(bytes)) = gdi.system_font_files.get(name) else { continue };
        let Some(faces) = super::ttf::face_families(bytes) else { continue };
        for (index, names) in faces.iter().enumerate() {
            if names.iter().any(|units| fold_units(units) == want) {
                let Some(ttf) = super::ttf::parse_face(bytes, index) else { break };
                let gdi = ctx.dll_mut();
                gdi.memfonts.push((0, ttf));
                return u32::try_from(gdi.memfonts.len()).unwrap_or(0);
            }
        }
    }
    0
}

/// # 契約
/// - 拒む: オブジェクトが尽きれば `Limit(Objects)`。kome の失敗なら `End`
/// - 後: NULL なら NULL (最後のエラーは変えない)。他は LOGFONTA を [`Font::from_logfont`] で覚えた新しいフォントのハンドル。読めなければ access violation @test(the_fonts_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。オブジェクトを足す前に止まれば何も変えない
fn create_font_indirect_a(ctx: &mut Ctx<'_, '_, Gdi>, (logfont,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    if logfont == 0 {
        return Ok(Reply::Return(0));
    }
    let bytes = match abi::read_value::<[u8; 60]>(ctx.core().process, ctx.env(), Va::new(logfont)).or_raise(at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let mut font = Font::from_logfont(&bytes);
    font.memfont = match_memfont(ctx, &font.face);
    if font.memfont == 0 {
        font.memfont = load_system_font(ctx, &font.face);
    }
    let handle = ctx.dll_mut().insert(Object::Font(font, Life::Live)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// 引数から作る論理フォント。
///
/// # 契約
/// - 拒む: 読めない名前、932 の画面で CP932 として正しくない名前、オブジェクトが尽きれば `Limit(Objects)`。kome の失敗なら `End`
/// - 後: 高さ・幅・傾き 2 つ・太さの語、BYTE の欄の 8 つの引数の下位のバイト、名前の最初の NUL の前の多くても 31 バイト (NULL は空) の新しいフォントのハンドル (最後のエラーは変えない) @test(sake::guests createfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。オブジェクトを足す前に止まれば何も変えない
fn create_font_a(ctx: &mut Ctx<'_, '_, Gdi>, (height, width, escapement, orientation, weight, italic, underline, strike_out, char_set, out_precision, clip_precision, quality, pitch_and_family, name): (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateFontA";
    let low = |value: u32| value.to_le_bytes()[0];
    let marks = u32::from_le_bytes([low(italic), low(underline), low(strike_out), low(char_set)]);
    let shape = u32::from_le_bytes([low(out_precision), low(clip_precision), low(quality), low(pitch_and_family)]);
    let mut face = [0u8; FACE_LEN - 1];
    if name != 0 {
        for (offset, slot) in (0u32..).zip(face.iter_mut()) {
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
    let mut font = Font { header: [height, width, escapement, orientation, weight, marks, shape], face, memfont: 0 };
    font.memfont = match_memfont(ctx, &font.face);
    if font.memfont == 0 {
        font.memfont = load_system_font(ctx, &font.face);
    }
    if ctx.core().code_page == CodePage::Japanese && cp932::decode(font.face.split(|&byte| byte == 0).next().unwrap_or_default(), Invalid::Fail).is_err() {
        return Err(unsupported(API, Gdi32Case::NameInvalidCp932));
    }
    let handle = ctx.dll_mut().insert(Object::Font(font, Life::Live)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// GetObjectA のフォント: LOGFONTA を大きさの分まで書く。
///
/// # 契約
/// - 拒む: 出力先が NULL で 0 と 60 でない大きさ、1 から 26 か 124 より大きい大きさ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら 60。大きさ 0 は何も書かずに 0。60 と 92 は名前の前の 28 バイトと名前を NUL まで書いて 60。他は LOGFONTA (60 バイトより後ろは 0) を大きさの分まで書いて大きさを返す (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows) @test(the_fonts_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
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
    let handle = ctx.dll().next_memfont;
    ctx.dll_mut().next_memfont = ctx.dll_mut().next_memfont.wrapping_add(1);
    // 実機では cp932 のカバレッジを持つこのフォントで、登録数が 2 になる
    // (charset つきの face が別に数えられる。guest/gdifont.golden)。
    let count_value: u32 = if parsed.os2.is_some_and(|os2| os2.cp932) { 2 } else { 1 };
    ctx.dll_mut().memfonts.push((handle, parsed));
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
fn remove_font_mem_resource_ex(ctx: &mut Ctx<'_, '_, Gdi>, (handle,): (u32,)) -> Result<Reply, End> {
    if let Some(at) = ctx.dll().memfonts.iter().position(|(h, _)| *h == handle) {
        ctx.dll_mut().memfonts.remove(at);
        return Ok(Reply::Return(TRUE));
    }
    Ok(Reply::Return(FALSE))
}
