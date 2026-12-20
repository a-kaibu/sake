//! 書体の列挙 (gdi32 の `EnumFontFamiliesExA`)。
//!
//! Windows 実機 (guest/fontenum.golden、1252 の CI の Windows Server) で測った規則:
//! - LOGFONTA の文字集合と名前の組ごとに、決まった順に書体を呼び戻しへ渡す。DEFAULT_CHARSET と空の名前は書体と文字集合の
//!   組の全て、文字集合と空の名前はその文字集合を扱う書体 (SHIFTJIS_CHARSET では、全ての組の列挙に無い、代わりの
//!   書体で日本語を扱う組も来る)、名前があればその書体の形と文字集合の組。名前の大文字と小文字は区別しない。
//! - 呼び戻しは (ENUMLOGFONTEXA、NEWTEXTMETRICEXA (TrueType でなければ TEXTMETRICA)、FontType、lParam)。0 を返すと
//!   止めて 0、全て呼べば最後の呼び戻しの答え (書体が無ければ呼ばずに 1)。最後のエラーは変えない。
//! - DC の種類 (メモリ DC と画面の DC)、dwFlags、LOGFONTA の文字集合と名前の他の欄は答えを変えない。
//!
//! 表はビルドで作る (build/fontlist.rs): 1252 の設定は CI の Windows の guest/fontenum.golden、932 の設定は日本語の
//! Windows 11 の PC (ビルド 26300) で同じゲストを動かした guest/fontenum.932.txt (日本語の書体の名前と文字集合の名前は
//! CP932 のバイト。縦書きの @ の付いたビットマップの書体の形の名前は、実機が書き残した 1 バイトのまま)。測った組の他は
//! (書体があるかを sake が知らないので) `Unsupported`。

use crate::win::cases::Gdi32Case;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use kome::ThreadId;

use crate::win::gdi32::api::dc_ref_of;
use crate::end::End;
use crate::run::CodePage;
use crate::win::api::{Api, api, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::{Reply, state};
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

include!(concat!(env!("OUT_DIR"), "/fontlist_table.rs"));

/// 書体の列挙の関数。
pub static APIS: [Api; 1] = [
    api!(Gdi32, "EnumFontFamiliesExA", enum_font_families_ex_a),
];

const API: &str = "EnumFontFamiliesExA";
/// LOGFONTA の大きさ。
const LOGFONT_LEN: usize = 60;
/// LOGFONTA の文字集合の位置。
const CHARSET_AT: usize = 23;
/// LOGFONTA の名前の位置と大きさ。
const FACE_AT: usize = 28;
/// ENUMLOGFONTEXA の各々の名前の欄の大きさ (名前、全体の名前、形の名前、文字集合の名前)。
const NAME_ROOMS: [usize; 4] = [32, 64, 32, 32];
/// NEWTEXTMETRICEXA の大きさ (TEXTMETRICA の 56 バイト、NEWTEXTMETRICA の残りの 16 バイト、FONTSIGNATURE の 24 バイト)。
const METRIC_LEN: usize = 96;
/// 書体が無い列挙の答え。
const NOTHING: u32 = 1;

/// 測った列挙の一つの書体 (guest/fontenum.golden の一行)。
#[derive(Debug)]
pub(crate) struct Listed {
    /// FontType。
    kind: u32,
    /// LOGFONTA の名前。
    face: &'static [u8],
    /// 全体の名前 (elfFullName)。
    full: &'static [u8],
    /// 形の名前 (elfStyle)。
    style: &'static [u8],
    /// 文字集合の名前 (elfScript)。
    script: &'static [u8],
    /// LOGFONTA の名前の前の 7 語。
    font: [u32; 7],
    /// TEXTMETRICA の 14 語 (最後の語は文字集合のバイトと 0 の詰め物)。
    metric: [u32; 14],
    /// TrueType なら NEWTEXTMETRICA の残りの 4 語と FONTSIGNATURE の 6 語。
    truetype: Option<[u32; 10]>,
}

/// 途中の列挙: 呼び戻し、lParam、まだ渡していない書体の `FONT_ROWS` の番号 (次に渡すものが最後)。
#[derive(Debug)]
pub struct Walk {
    proc_addr: u32,
    data: u32,
    rest: Vec<u16>,
}

/// 名前を欄の大きさまで 0 で埋めたバイト列にして足す。
///
/// # 契約
/// - 後: `bytes` の後ろに `text` と、`room` バイトまでの 0 を足す (`text` が `room` 以上なら `room` バイトに切る。表は
///   ビルドで欄に収まると確かめてある) @test(sake::guests fontenum::the_default_host_matches_windows)
/// - 変える: bytes
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&mut Vec<u8>, &[u8], usize))]
fn push_name(bytes: &mut Vec<u8>, text: &[u8], room: usize) {
    let start = bytes.len();
    bytes.extend_from_slice(text);
    bytes.resize(start.saturating_add(room), 0);
}

impl Listed {
    /// 呼び戻しの 1 つ目の引数 (ENUMLOGFONTEXA の 188 バイト)。
    ///
    /// # 契約
    /// - 後: LOGFONTA の名前の前の 7 語、名前、全体の名前、形の名前、文字集合の名前 (各々 NUL の後ろは 0) @test(sake::guests fontenum::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<u8>)]
    fn enum_log_font(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(188);
        for word in self.font {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        for (text, room) in [self.face, self.full, self.style, self.script].into_iter().zip(NAME_ROOMS) {
            push_name(&mut bytes, text, room);
        }
        bytes
    }

    /// 呼び戻しの 2 つ目の引数 (NEWTEXTMETRICEXA の 96 バイト)。
    ///
    /// # 契約
    /// - 後: TEXTMETRICA の 14 語と、TrueType なら NEWTEXTMETRICA の残りと FONTSIGNATURE、他は 0 @test(sake::guests fontenum::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<u8>)]
    fn metrics(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(METRIC_LEN);
        for word in self.metric.into_iter().chain(self.truetype.into_iter().flatten()) {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes.resize(METRIC_LEN, 0);
        bytes
    }
}

/// 次の書体の呼び戻し、無ければ `last` を返す。
///
/// # 契約
/// - 拒む: 表に無い番号なら `End`
/// - 後: 残りが在れば次の書体で呼び戻しを呼び (列挙を `thread` の列に戻す)、無ければ `last` @test(sake::guests fontenum::the_default_host_matches_windows)
/// - 変える: gdi
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Gdi, CodePage, ThreadId, Walk, u32) -> Result<Reply, End>)]
fn next(gdi: &mut Gdi, page: CodePage, thread: ThreadId, mut walk: Walk, last: u32) -> Result<Reply, End> {
    let Some(index) = walk.rest.pop() else {
        return Ok(Reply::Return(last));
    };
    let listed = rows_of(page).get(usize::from(index)).ok_or(state("書体の表に無い番号"))?;
    let args = vec![Arg::Block(listed.enum_log_font()), Arg::Block(listed.metrics()), Arg::Value(listed.kind), Arg::Value(walk.data)];
    let target = walk.proc_addr;
    gdi.fonts_walking.entry(thread).or_default().push(walk);
    Ok(Reply::Call(Callback { target, args, then: Then::Fonts }))
}

/// 呼び戻しが戻った後。
///
/// # 契約
/// - 拒む: `thread` に途中の列挙が無ければ `End`。`next` の拒むもの
/// - 後: 呼び戻しが 0 なら列挙を終えて 0、他は次の書体へ (最後なら呼び戻しの答え) @test(sake::guests fontenum::the_default_host_matches_windows)
/// - 変える: gdi
/// - 失敗: 変えうる gdi — 列挙を外した後で止まる
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Gdi, CodePage, ThreadId, u32) -> Result<Reply, End>)]
pub(crate) fn returned(gdi: &mut Gdi, page: CodePage, thread: ThreadId, result: u32) -> Result<Reply, End> {
    let walk = gdi.fonts_walking.get_mut(&thread).and_then(Vec::pop).ok_or(state("途中の書体の列挙が無い"))?;
    if result == 0 {
        return Ok(Reply::Return(0));
    }
    next(gdi, page, thread, walk, result)
}

/// ANSI のコードページの Windows で測った書体の表。
///
/// # 契約
/// - 後: 932 なら日本語の Windows の PC で測った表、1252 なら CI の Windows で測った表 @test(sake::guests fontenum::the_default_host_matches_windows) @test(sake::translated_api translated_api::the_fontenum_scenario_on_japanese_windows_matches)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(CodePage) -> &[Listed])]
fn rows_of(page: CodePage) -> &'static [Listed] {
    match page {
        CodePage::Japanese => &FONT_ROWS_932,
        CodePage::Western => &FONT_ROWS,
    }
}

/// 測った列挙の書体の番号の列 (渡す順)。
///
/// # 契約
/// - 拒む: 測っていない文字集合と名前の組なら `None`
/// - 後: そのコードページの表で、文字集合が同じで、名前が大文字と小文字 (ASCII) を除いて同じ列挙の番号の列 @test(sake::guests fontenum::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(CodePage, u8, &[u8]) -> Option<&[u16]>)]
fn measured(page: CodePage, charset: u8, face: &[u8]) -> Option<&'static [u16]> {
    let lists = match page {
        CodePage::Japanese => &FONT_LISTS_932,
        CodePage::Western => &FONT_LISTS,
    };
    for (known_charset, known_face, rows) in lists {
        if *known_charset == charset && known_face.as_bytes().eq_ignore_ascii_case(face) {
            return Some(rows);
        }
    }
    None
}

/// # 契約
/// - 拒む: DC でないハンドル、読めない LOGFONTA、NUL の無い名前、測っていない文字集合と名前の組なら `End`
/// - 後: 測った組の書体を順に呼び戻しへ渡す (呼び戻しが 0 なら 0、全て渡せば最後の答え、書体が無ければ呼ばずに 1)。最後のエラーは変えない @test(sake::guests fontenum::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列挙を積んだ後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn enum_font_families_ex_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, font, proc_addr, data, _flags): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    dc_ref_of(ctx.dll(), API, dc)?;
    let Ok(bytes) = abi::read_value::<[u8; LOGFONT_LEN]>(ctx.core().process, ctx.env(), Va::new(font)).or_raise(at)? else {
        return Err(unsupported(API, Gdi32Case::UnreadableLogFont));
    };
    let charset = bytes.get(CHARSET_AT).copied().unwrap_or_default();
    let face = bytes.get(FACE_AT..).unwrap_or_default();
    let Some(end) = face.iter().position(|&byte| byte == 0) else {
        return Err(unsupported(API, Gdi32Case::NameWithoutNul));
    };
    let rows = measured(ctx.core().code_page, charset, face.get(..end).unwrap_or_default()).ok_or(unsupported(API, Gdi32Case::UnmeasuredCharsetAndName))?;
    let mut rest = rows.to_vec();
    rest.reverse();
    let (gdi, core, _) = ctx.parts();
    next(gdi, core.code_page, at.thread, Walk { proc_addr, data, rest }, NOTHING)
}
