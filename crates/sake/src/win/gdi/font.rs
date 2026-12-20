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

use sake_cpu::integer::low_u8;

use super::api::{read_guest, write_guest};
use super::{Life, Object};
use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::win::api::{Api, At, FALSE, TRUE, api, read_bytes, unsupported};
use crate::win::codepage::cp932::{self, Invalid};
use crate::win::{Env, Reply, Windows};
use kome::Resource;

/// 論理フォントを作る関数。
pub static APIS: [Api; 4] = [
    api!("gdi32", "CreateFontIndirectA", create_font_indirect_a, 1),
    api!("gdi32", "CreateFontA", create_font_a, 14),
    api!("gdi32", "AddFontMemResourceEx", add_font_mem_resource_ex, 4),
    api!("gdi32", "RemoveFontMemResourceEx", remove_font_mem_resource_ex, 1),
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
    pub header: [u32; 7],
    /// 名前の 31 バイト (後ろを NUL で埋める。LOGFONTA の名前の欄の最後の NUL は含まない)。
    pub face: [u8; FACE_LEN - 1],
    /// 対応づいたメモリのフォント (Gdi の memfonts の添字 + 1。無ければ 0)。作るときに名前が一致した登録があれば決まる。
    pub memfont: u32,
}

impl Font {
    /// メモリフォントの計測と描画に使う高さ。GetObjectA に返す元の値は変えない。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 符号付きの lfHeight。0 は em 高さ 18 を指定する -18 として扱う @test(sake::gdifont0 gdifont0::the_gdifont0_scenario_matches_windows)
    #[must_use]
    pub(super) const fn effective_height(&self) -> i32 {
        match self.header[0].cast_signed() {
            0 => -18,
            height => height,
        }
    }

    /// # 契約
    /// - 前: なし
    /// - 後: lfWeight の 32 ビットの値 @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
    #[must_use]
    pub(super) const fn weight(&self) -> u32 {
        self.header[4]
    }

    /// # 契約
    /// - 前: なし
    /// - 後: 太字を合成する太さ (700 以上) なら真 @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
    #[must_use]
    pub(super) const fn is_bold(&self) -> bool {
        self.weight() >= 700
    }

    /// # 契約
    /// - 前: なし
    /// - 後: lfItalic が 0 以外なら真 @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
    #[must_use]
    pub(super) const fn is_italic(&self) -> bool {
        self.header[5].to_le_bytes()[0] != 0
    }

    /// # 契約
    /// - 前: なし
    /// - 後: lfCharSet が SHIFTJIS_CHARSET (128) なら真 @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
    #[must_use]
    pub(super) const fn is_shiftjis(&self) -> bool {
        self.header[5].to_le_bytes()[3] == 0x80
    }

    /// LOGFONTA の 60 バイト (名前の NUL の後ろは 0)。
    ///
    /// # 契約
    /// - 前: なし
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
    /// - 前: なし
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
    /// - 前: なし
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

/// 登録したメモリのフォントの添字 + 1: 名前 (ASCII の範囲で大文字と小文字を区別しない) が一致するもの。
///
/// # 契約
/// - 前: なし
/// - 後: 一致する登録があれば添字 + 1、無ければ 0 @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
fn match_memfont(win: &Windows, face: &[u8]) -> u32 {
    let want = face_units(face);
    if want.is_empty() {
        return 0;
    }
    for (index, (_, ttf)) in win.gdi.memfonts.iter().enumerate() {
        if ttf.families.iter().any(|name| fold_units(name) == want) {
            return crate::guest::len32_saturating(index).saturating_add(1);
        }
    }
    0
}

/// UTF-16 の並びの ASCII を小文字に畳む。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: ASCII の大文字だけ小文字にした並び
/// - 変える: なし
/// - 失敗: 何も変えない
fn fold_units(units: &[u16]) -> Vec<u16> {
    let folded: Vec<u16> = units.iter().map(|&u| if u < 0x80 { u16::from(low_u8(u32::from(u)).to_ascii_lowercase()) } else { u }).collect();
    let end = folded.iter().position(|&u| u == 0).unwrap_or(folded.len());
    folded.get(..end).unwrap_or(&[]).to_vec()
}

/// cp932 の名前 (最初の NUL まで) を UTF-16 にして ASCII を畳んだもの。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 変換できないバイトは置き換えた UTF-16 の並び (ASCII は小文字)
/// - 変える: なし
/// - 失敗: 何も変えない
fn face_units(face: &[u8]) -> Vec<u16> {
    let bytes: Vec<u8> = face.split(|&b| b == 0).next().unwrap_or_default().to_vec();
    if bytes.is_empty() {
        return Vec::new();
    }
    fold_units(&cp932::decode(&bytes, Invalid::Replace).unwrap_or_default())
}

/// システムのフォントの候補 (Windows に付属するフォントのファイルの名前)。
const SYSTEM_FONT_FILES: [&str; 4] = ["msgothic.ttc", "msmincho.ttc", "meiryo.ttc", "meiryob.ttc"];

/// システムのフォントを名前で探して載せ、登録の添字 + 1 を返す。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 名前 (cp932) に一致するファミリ名を持つ面がシステムのフォントにあれば、memfonts に載せて添字 + 1。無ければ 0。ファイルのバイト列は win.gdi.system_font_files に覚える (無いファイルも覚えて再び読まない)
/// - 変える: env, win.gdi
/// - 失敗: 何も変えない
fn load_system_font(win: &mut Windows, env: &mut Env<'_>, face: &[u8]) -> u32 {
    let want = face_units(face);
    if want.is_empty() {
        return 0;
    }
    for name in SYSTEM_FONT_FILES {
        if !win.gdi.system_font_files.contains_key(name) {
            let bytes = env.host.system_font_file(name);
            win.gdi.system_font_files.insert(name, bytes);
        }
        let Some(Some(bytes)) = win.gdi.system_font_files.get(name) else { continue };
        let Some(faces) = super::ttf::face_families(bytes) else { continue };
        for (index, names) in faces.iter().enumerate() {
            if names.iter().any(|units| fold_units(units) == want) {
                let Some(ttf) = super::ttf::parse_face(bytes, index) else { break };
                win.gdi.memfonts.push((0, ttf));
                return crate::guest::len32_saturating(win.gdi.memfonts.len());
            }
        }
    }
    0
}

/// # 契約
/// - 前: なし
/// - 拒む: オブジェクトが尽きれば `Limit(Objects)`。kome の失敗なら `End`
/// - 後: NULL なら NULL (最後のエラーは変えない)。他は LOGFONTA を [`Font::from_logfont`] で覚えた新しいフォントのハンドル。読めなければ access violation @test(the_fonts_scenario_translated_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 読むために借りる。オブジェクトを足す前に止まれば何も変えない
fn create_font_indirect_a(win: &mut Windows, env: &mut Env<'_>, at: At, [logfont]: [u32; 1]) -> Result<Reply, End> {
    if logfont == 0 {
        return Ok(Reply::Return(0));
    }
    let bytes = match read_bytes::<60>(win, env, at, logfont)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let mut font = Font::from_logfont(&bytes);
    font.memfont = match_memfont(win, &font.face);
    if font.memfont == 0 {
        font.memfont = load_system_font(win, env, &font.face);
    }
    let handle = win.gdi.insert(Object::Font(font, Life::Live)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// 引数から作る論理フォント。
///
/// # 契約
/// - 前: なし
/// - 拒む: 932 の画面で CP932 として正しくない名前、オブジェクトが尽きれば `Limit(Objects)`。kome の失敗なら `End`
/// - 後: 高さ・幅・傾き 2 つ・太さの語、BYTE の欄の 8 つの引数の下位のバイト、名前の最初の NUL の前の多くても 31 バイト (NULL は空) の新しいフォントのハンドル (最後のエラーは変えない) @test(sake::createfont createfont::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 読むために借りる。オブジェクトを足す前に止まれば何も変えない
fn create_font_a(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 14]) -> Result<Reply, End> {
    const API: &str = "CreateFontA";
    let [height, width, escapement, orientation, weight, italic, underline, strike_out, char_set, out_precision, clip_precision, quality, pitch_and_family, name] = args;
    let low = |value: u32| value.to_le_bytes()[0];
    let marks = u32::from_le_bytes([low(italic), low(underline), low(strike_out), low(char_set)]);
    let shape = u32::from_le_bytes([low(out_precision), low(clip_precision), low(quality), low(pitch_and_family)]);
    let mut face = [0u8; FACE_LEN - 1];
    if name != 0 {
        for (offset, slot) in (0u32..).zip(face.iter_mut()) {
            let mut byte = [0u8; 1];
            match env.mem(win.process, |mem| mem.read(Va::new(name.wrapping_add(offset)), &mut byte))? {
                Ok(()) => {}
                // 実機は野性の名前を検証しない — access violation (membad プローブの fontname.wild)。
                Err(fault) => return Ok(Reply::Raise(crate::win::access_violation(at.eip, fault))),
            }
            if byte == [0] {
                break;
            }
            *slot = byte[0];
        }
    }
    let mut font = Font { header: [height, width, escapement, orientation, weight, marks, shape], face, memfont: 0 };
    font.memfont = match_memfont(win, &font.face);
    if font.memfont == 0 {
        font.memfont = load_system_font(win, env, &font.face);
    }
    if win.code_page == CodePage::Japanese && cp932::decode(font.face.split(|&byte| byte == 0).next().unwrap_or_default(), Invalid::Fail).is_err() {
        return Err(unsupported(API, "932 の画面で CP932 として正しくない名前"));
    }
    let handle = win.gdi.insert(Object::Font(font, Life::Live)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// GetObjectA のフォント: LOGFONTA を大きさの分まで書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: 出力先が NULL で 0 と 60 でない大きさ、1 から 26 か 124 より大きい大きさ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら 60。大きさ 0 は何も書かずに 0。60 と 92 は名前の前の 28 バイトと名前を NUL まで書いて 60。他は LOGFONTA (60 バイトより後ろは 0) を大きさの分まで書いて大きさを返す (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows) @test(the_fonts_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn font_object(win: &Windows, env: &mut Env<'_>, at: crate::win::api::At, font: &Font, size: u32, out: u32) -> Result<Reply, End> {
    const API: &str = "GetObjectA";
    if out == 0 {
        if size != 0 && size != LOGFONT_LEN {
            return Err(unsupported(API, "フォントの出力先が NULL で 0 と 60 でない大きさ"));
        }
        return Ok(Reply::Return(LOGFONT_LEN));
    }
    if size == 0 {
        return Ok(Reply::Return(0));
    }
    if !(MEASURED_MIN..=MEASURED_MAX).contains(&size) {
        return Err(unsupported(API, "フォントに 1 から 26 か 124 より大きい大きさ"));
    }
    let logfont = font.logfont();
    let (shown, answer): (Vec<u8>, u32) = if WHOLE_SIZES.contains(&size) {
        (logfont.get(..HEADER_LEN.saturating_add(font.face_len())).unwrap_or(&logfont).to_vec(), LOGFONT_LEN)
    } else {
        (logfont.iter().copied().chain(core::iter::repeat(0)).zip(0..size).map(|(byte, _)| byte).collect(), size)
    };
    if !write_guest(win, env, out, &shown)? {
        return win.fail(env, at.thread, crate::win::WinError::NOACCESS, 0);
    }
    Ok(Reply::Return(answer))
}

/// GDI の AddFontMemResourceEx: メモリにあるフォントを登録する。
///
/// 実機で測った規則 (guest/gdifont.golden): NULL か大きさ 0 なら NULL。登録できればハンドルと、
/// 数の出力先にフォントの数 (cp932 のカバレッジがなければ 1、あれば charset つきの face を数えて 2)。同じフォントを重ねて登録できる (外すのは登録の数だけ要る)。
///
/// # 契約
/// - 前: `font` に大きさの分だけゲストのメモリがある
/// - 拒む: 書けない出力先なら `End`
/// - 後: 大きさ 0 なら NULL。NULL や読めない入力と NULL の数の出力先は ERROR_INVALID_PARAMETER で 0。
///   TrueType として読めない入力はエラーを変えずに 0。他は登録してハンドルを返し、数にフォントの数 (cp932 のカバレッジがなければ 1、あれば 2) を書く @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 読むために借りる
fn add_font_mem_resource_ex(win: &mut Windows, env: &mut Env<'_>, at: At, [font, size, _reserved, count]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "AddFontMemResourceEx";
    if size == 0 {
        return Ok(Reply::Return(0));
    }
    // 実機は NULL や読めない入力を中で捕まえて ERROR_INVALID_PARAMETER で 0 とする — 例外は外へ出ない
    // (membad プローブの addfont.innull/inwild)。
    if font == 0 {
        return win.fail(env, at.thread, crate::win::WinError::INVALID_PARAMETER, 0);
    }
    let len = crate::guest::host_len(size);
    let Some(bytes) = read_guest(win, env, font, len)? else {
        return win.fail(env, at.thread, crate::win::WinError::INVALID_PARAMETER, 0);
    };
    // 実機は NULL の数の出力先を ERROR_INVALID_PARAMETER で 0 とする (membad プローブの addfont.outnull)。
    if count == 0 {
        return win.fail(env, at.thread, crate::win::WinError::INVALID_PARAMETER, 0);
    }
    // 実機は TrueType として読めない入力をエラーを変えずに 0 とする (membad プローブの addfont.outro —
    // 0 だけの入力は読み取り専用の出力先でもエラーが変わらない)。
    let Some(parsed) = super::ttf::parse(&bytes) else {
        return Ok(Reply::Return(0));
    };
    let handle = win.gdi.next_memfont;
    win.gdi.next_memfont = win.gdi.next_memfont.wrapping_add(1);
    // 実機では cp932 のカバレッジを持つこのフォントで、登録数が 2 になる
    // (charset つきの face が別に数えられる。guest/gdifont.golden)。
    let count_value: u32 = if parsed.os2.map(|os2| os2.cp932).unwrap_or(false) { 2 } else { 1 };
    win.gdi.memfonts.push((handle, parsed));
    if !write_guest(win, env, count, &count_value.to_le_bytes())? {
        return Err(unsupported(API, "書けない出力先"));
    }
    Ok(Reply::Return(handle))
}

/// GDI の RemoveFontMemResourceEx: 登録したフォントを外す。重ねた登録はその数だけ外すまで残る。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 登録のあるハンドルなら外して TRUE。無ければ FALSE。最後のエラーは変えない @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
/// - 変える: win
/// - 失敗: 変えうる win — なし
fn remove_font_mem_resource_ex(win: &mut Windows, _env: &mut Env<'_>, _at: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    if let Some(at) = win.gdi.memfonts.iter().position(|(h, _)| *h == handle) {
        win.gdi.memfonts.remove(at);
        return Ok(Reply::Return(TRUE));
    }
    Ok(Reply::Return(FALSE))
}
