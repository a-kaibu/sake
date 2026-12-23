//! 書体の列挙 (gdi32 の `EnumFontFamiliesExA`・`EnumFontFamiliesA`・`EnumFontsA`)。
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
//!
//! 家族の列挙 `EnumFontFamiliesA` (体験版 f5b8。日本語の Windows 11 の 808 の PC の guest/fontfam.ja-golden。fontenum.932.txt も
//! 同じ PC の出力): 名前 NULL は EnumFontFamiliesExA(DEFAULT_CHARSET、空の名前) の書体ごとの最初の行を同じ順に渡し、
//! 置き換えの名前 (Arial Baltic・Courier New CE など。Ex の列挙には無い) を元の書体の直後に、その文字集合の元の行の名前を
//! 置き換えて渡す。名前があればその家族の形ごとに文字集合 0 の行と置き換えの名前の行。呼び戻しは (ENUMLOGFONTA、
//! NEWTEXTMETRICA (TrueType でなければ TEXTMETRICA)、FontType、lParam)、止め方・答え・最後のエラーは Ex と同じ。表は 932 の
//! 測った名前の分だけで、1252 の家族の列挙は測っていない。
//!
//! 一覧に出すのは、測った書体のうち機械に有るもの ([`crate::run::FontList`]): 既定では受け取ったフォントのファイルに面の有る書体
//! だけ。書体を一覧から選んで描くゲスト (体験版 7766) が、一覧に出た書体を必ず描ける。測った機械の出力と比べるときだけ全て。
//!
//! `EnumFontsA` (体験版 c02c の Inno Setup の子 trial.tmp。808 の guest/fontsa.c): どの名前と DC でも同じ引数の
//! `EnumFontFamiliesA` と同じ書体を同じ順に同じ引数で渡し、答えと最後のエラーも同じ。

use crate::win::cases::Gdi32Case;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use kome::ThreadId;

use crate::win::gdi32::api::dc_ref_of;
use crate::win::kernel32::codepage::wide;
use crate::win::kernel32::ctype::upper;
use crate::end::End;
use crate::run::CodePage;
use crate::win::api::{Api, api, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::{Reply, state};
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

include!(concat!(env!("OUT_DIR"), "/fontlist_table.rs"));

mod walk;
mod wide;

pub use self::walk::FontWalk;
use self::wide::{WideFamily, WideListed, enum_font_families_ex_w, enum_font_families_w, enum_fonts_w};

/// 書体の列挙の関数。
pub static APIS: [Api; 6] = [
    api!(Gdi32, "EnumFontFamiliesA", enum_font_families_a),
    api!(Gdi32, "EnumFontFamiliesExA", enum_font_families_ex_a),
    api!(Gdi32, "EnumFontFamiliesExW", enum_font_families_ex_w),
    api!(Gdi32, "EnumFontFamiliesW", enum_font_families_w),
    api!(Gdi32, "EnumFontsA", enum_fonts_a),
    api!(Gdi32, "EnumFontsW", enum_fonts_w),
];

const API: &str = "EnumFontFamiliesExA";
/// 家族の列挙の関数の名前。
const FAMILY_API: &str = "EnumFontFamiliesA";
/// EnumFontsA の名前 (家族の列挙と同じ)。
const FONTS_API: &str = "EnumFontsA";
/// ENUMLOGFONTA の名前の欄の大きさ (名前、全体の名前、形の名前)。
const FAMILY_ROOMS: [usize; 3] = [32, 64, 32];
/// NEWTEXTMETRICA の大きさ (TEXTMETRICA の 56 バイトと残りの 16 バイト)。
const FAMILY_METRIC_LEN: usize = 72;
/// LOGFONTA の大きさ。
const LOGFONT_LEN: usize = 60;
/// LOGFONTA の文字集合の位置。
const CHARSET_AT: usize = 23;
/// LOGFONTA の名前の位置と大きさ。
const FACE_AT: usize = 28;
/// LOGFONTA の名前の欄の大きさ (終わりの NUL を含む)。
const FACE_ROOM: usize = 32;
/// ENUMLOGFONTEXA の各々の名前の欄の大きさ (名前、全体の名前、形の名前、文字集合の名前)。
const NAME_ROOMS: [usize; 4] = [32, 64, 32, 32];
/// NEWTEXTMETRICEXA の大きさ (TEXTMETRICA の 56 バイト、NEWTEXTMETRICA の残りの 16 バイト、FONTSIGNATURE の 24 バイト)。
const METRIC_LEN: usize = 96;
/// 書体が無い列挙の答え。
const NOTHING: u32 = 1;

/// 測った列挙の一つの書体 (guest/fontenum.golden の一行)。寸法の語の並びは参照で持つ: 文字集合だけが違う書体の行は同じ並びを
/// 持ち、同じ並びは wasm の中に一度だけ置かれる (並びのまま持つと、3,240 行で約 530 KB になる)。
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
    font: &'static [u32; 7],
    /// TEXTMETRICA の、文字集合の語 ([`charset_word`]) の前の 13 語。
    metric: &'static [u32; 13],
    /// TrueType なら NEWTEXTMETRICA の残りの 4 語と FONTSIGNATURE の 6 語。
    truetype: Option<&'static [u32; 10]>,
}

/// 測った家族の列挙の一つの書体 (guest/fontfam.ja-golden の一行)。
#[derive(Debug)]
pub(crate) struct Family {
    /// FontType。
    kind: u32,
    /// LOGFONTA の名前。
    face: &'static [u8],
    /// 全体の名前 (elfFullName)。
    full: &'static [u8],
    /// 形の名前 (elfStyle)。
    style: &'static [u8],
    /// LOGFONTA の名前の前の 7 語。
    font: &'static [u32; 7],
    /// TEXTMETRICA の、文字集合の語 ([`charset_word`]) の前の 13 語。
    metric: &'static [u32; 13],
    /// TrueType なら NEWTEXTMETRICA の残りの 4 語。
    truetype: Option<&'static [u32; 4]>,
}

const _: () = assert!(size_of::<Listed>() <= 12 * size_of::<usize>(), "行は語の並びを参照で持つ (並びのまま持つと wasm が約 400 KB 大きくなる)");
const _: () = assert!(size_of::<Family>() <= 10 * size_of::<usize>(), "行は語の並びを参照で持つ (並びのまま持つと wasm が大きくなる)");

/// TEXTMETRICA の最後の語 (文字集合のバイトと 0 の詰め物): LOGFONTA の文字集合 (6 語目の一番上のバイト) と同じ。
///
/// # 契約
/// - 後: `font` の文字集合の番号 @test(sake::guests fontenum::the_default_host_matches_windows) @test(sake::guests fontfam_matches_japanese_windows)
///
/// 篩型で絞らない: 語はどの値でも (バイトを取り出すだけ)
#[flux_rs::spec(fn(&[u32; 7]) -> u32)]
fn charset_word(font: &[u32; 7]) -> u32 {
    let [_, _, _, _, _, charset, _] = *font;
    let [_, _, _, charset] = charset.to_le_bytes();
    u32::from(charset)
}

/// NEWTEXTMETRICA (EX) の `len` バイト: TEXTMETRICA の 13 語、文字集合の語、TrueType の残りの語 `rest`、後ろは 0。
///
/// # 契約
/// - 後: 語を順に並べ、`len` バイトまで 0 で埋めたもの @test(sake::guests fontenum::the_default_host_matches_windows) @test(sake::guests fontfam_matches_japanese_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
#[flux_rs::spec(fn(&[u32; 7], &[u32; 13], &[u32], usize) -> Vec<u8>)]
fn metric_bytes(font: &[u32; 7], metric: &[u32; 13], rest: &[u32], len: usize) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(len);
    for word in metric.iter().chain([&charset_word(font)]).chain(rest) {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.resize(len, 0);
    bytes
}

impl Family {
    /// 呼び戻しの 1 つ目の引数 (ENUMLOGFONTA の 156 バイト)。
    ///
    /// # 契約
    /// - 後: LOGFONTA の名前の前の 7 語、名前、全体の名前、形の名前 (各々 NUL の後ろは 0) @test(sake::guests fontfam_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<u8>)]
    fn enum_log_font(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(156);
        for word in self.font {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        for (text, room) in [self.face, self.full, self.style].into_iter().zip(FAMILY_ROOMS) {
            push_name(&mut bytes, text, room);
        }
        bytes
    }

    /// 呼び戻しの 2 つ目の引数 (NEWTEXTMETRICA の 72 バイト)。
    ///
    /// # 契約
    /// - 後: TEXTMETRICA の 14 語と、TrueType なら NEWTEXTMETRICA の残り、他は 0 @test(sake::guests fontfam_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<u8>)]
    fn metrics(&self) -> Vec<u8> {
        metric_bytes(self.font, self.metric, self.truetype.map_or(&[], <[u32; 4]>::as_slice), FAMILY_METRIC_LEN)
    }
}

/// 列挙の表の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Table {
    /// EnumFontFamiliesExA の `FONT_ROWS`。
    Fonts,
    /// EnumFontFamiliesA の `FAMILY_ROWS_932`。
    Families,
    /// EnumFontFamiliesExW の `WIDE_LISTS_932` の、この番号の列挙。
    Wide(usize),
    /// EnumFontFamiliesW と EnumFontsW の `WIDE_FAMILY_ROWS`。
    WideFamilies,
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
        metric_bytes(self.font, self.metric, self.truetype.map_or(&[], <[u32; 10]>::as_slice), METRIC_LEN)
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
#[flux_rs::spec(fn(&mut Gdi, CodePage, ThreadId, FontWalk, u32) -> Result<Reply, End>)]
fn next(gdi: &mut Gdi, page: CodePage, thread: ThreadId, mut walk: FontWalk, last: u32) -> Result<Reply, End> {
    let Some((table, index)) = walk.pop() else {
        return Ok(Reply::Return(last));
    };
    let (font, metrics, kind) = match table {
        Table::Fonts => {
            let listed = rows_of(page).get(usize::from(index)).ok_or(state("書体の表に無い番号"))?;
            (listed.enum_log_font(), listed.metrics(), listed.kind)
        }
        Table::Wide(list) => {
            let listed = wide::listed(list, index).ok_or(state("W の書体の表に無い番号"))?;
            (listed.enum_log_font(), listed.metrics(), listed.kind)
        }
        Table::WideFamilies => {
            let listed = WIDE_FAMILY_ROWS.get(usize::from(index)).ok_or(state("W の家族の表に無い番号"))?;
            (listed.enum_log_font(), listed.metrics(), listed.kind)
        }
        Table::Families => {
            let listed = FAMILY_ROWS_932.get(usize::from(index)).ok_or(state("家族の表に無い番号"))?;
            (listed.enum_log_font(), listed.metrics(), listed.kind)
        }
    };
    let (target, data) = walk.call();
    let args = vec![Arg::Block(font), Arg::Block(metrics), Arg::Value(kind), Arg::Value(data)];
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
        if *known_charset == charset && name_matches(Some(known_face.as_bytes()), Some(face)) {
            return Some(rows);
        }
    }
    None
}

/// 932 の測った列挙に名前 `want` (LCMAP_UPPERCASE の写しの UTF-16) の書体が有るか。
///
/// # 契約
/// - 後: `FONT_ROWS_932` の書体の名前のどれかの写しと同じなら真 @test(names_on_the_japanese_machine_keep_their_own_face)
///
/// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[u16]) -> bool)]
pub(super) fn lists(want: &[u16]) -> bool {
    FONT_ROWS_932.iter().any(|row| wide(row.face, CodePage::Japanese).is_some_and(|units| units.into_iter().map(upper).eq(want.iter().copied())))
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
    let Ok(bytes) = ctx.read_or_raise::<[u8; LOGFONT_LEN]>(Va::new(font))? else {
        return Err(unsupported(API, Gdi32Case::UnreadableLogFont));
    };
    let charset = bytes.get(CHARSET_AT).copied().unwrap_or_default();
    let face = bytes.get(FACE_AT..).unwrap_or_default();
    let Some(end) = face.iter().position(|&byte| byte == 0) else {
        return Err(unsupported(API, Gdi32Case::NameWithoutNul));
    };
    let rows = measured(ctx.core().code_page, charset, face.get(..end).unwrap_or_default()).ok_or(unsupported(API, Gdi32Case::UnmeasuredCharsetAndName))?;
    let (gdi, core, _) = ctx.parts();
    let walk = FontWalk::begin(gdi, core.code_page, (proc_addr, data), Table::Fonts, rows.iter().copied());
    next(gdi, core.code_page, at.thread, walk, NOTHING)
}

/// 測った列挙の名前 `known` と、渡された名前 `asked` が同じか (`None` は NULL)。
///
/// # 契約
/// - 後: 両方 NULL か、両方あって ASCII の大文字と小文字を除いて同じなら真 (Windows 実機 guest/fontenum.golden の upper、guest/fontfam.ja-golden の upper) @kani(gdi_font_name_matches)
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Option<&[u8]>, Option<&[u8]>) -> bool)]
pub(crate) const fn name_matches(known: Option<&[u8]>, asked: Option<&[u8]>) -> bool {
    match (known, asked) {
        (None, None) => true,
        (Some(known), Some(asked)) => known.eq_ignore_ascii_case(asked),
        (None, Some(_)) | (Some(_), None) => false,
    }
}

/// 測った家族の列挙の書体の番号の列 (渡す順)。
///
/// # 契約
/// - 拒む: 932 でないコードページ (家族の列挙を測っていない)、測っていない名前なら `None`
/// - 後: 名前 (`None` は NULL) が大文字と小文字 (ASCII) を除いて同じ測った列挙の番号の列 @test(sake::guests fontfam_matches_japanese_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(CodePage, Option<&[u8]>) -> Option<&[u16]>)]
fn measured_family(page: CodePage, family: Option<&[u8]>) -> Option<&'static [u16]> {
    match page {
        CodePage::Japanese => FAMILY_LISTS_932.iter().find(|(known, _)| name_matches(known.map(str::as_bytes), family)).map(|(_, rows)| *rows),
        CodePage::Western => None,
    }
}

/// 関数 `api` (`EnumFontFamiliesA` か `EnumFontsA`) の家族の列挙 (DC、家族の名前、呼び戻し、lParam)。
///
/// # 契約
/// - 拒む: DC でないハンドル、読めないか 32 バイトまでに NUL の無い名前、測っていない名前かコードページなら `End`
/// - 後: 測った名前の書体を順に呼び戻しへ渡す (呼び戻しが 0 なら 0、全て渡せば最後の答え、書体が無ければ呼ばずに 1)。最後のエラーは変えない @test(sake::guests fontfam_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列挙を積んだ後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn enum_font_families_a(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    walk_families(ctx, FAMILY_API, args)
}

/// `EnumFontsA(DC, 書体の名前, 呼び戻し, lParam)`。日本語の Windows 11 の 808 の PC (guest/fontsa.c) では、どの名前と DC
/// でも呼び戻しの引数 (FontType・LOGFONTA・TEXTMETRICA と NEWTEXTMETRICA の残り・lParam)・順・答え・最後のエラーが
/// 同じ引数の `EnumFontFamiliesA` と同じ (書体名の NUL より後ろは実機が前の中身を残すので比べない)。
///
/// # 契約
/// - 拒む: DC でないハンドル、読めないか 32 バイトまでに NUL の無い名前、測っていない名前かコードページなら `End`
/// - 後: 同じ引数の EnumFontFamiliesA と同じ書体を同じ順に呼び戻しへ渡し、同じ答え。最後のエラーは変えない @test(sake::guests fontsa_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列挙を積んだ後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn enum_fonts_a(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    walk_families(ctx, FONTS_API, args)
}

/// 家族の列挙 (EnumFontFamiliesA と EnumFontsA) を `api` の名前で始める。
///
/// # 契約
/// - 拒む: DC でないハンドル、読めないか 32 バイトまでに NUL の無い名前、測っていない名前かコードページなら `api` の `End`
/// - 後: 測った名前の書体を順に呼び戻しへ渡す列挙を始める @test(sake::guests fontfam_matches_japanese_windows) @test(sake::guests fontsa_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列挙を積んだ後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn walk_families(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, (dc, family, proc_addr, data): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    dc_ref_of(ctx.dll(), api, dc)?;
    let name = if family == 0 {
        None
    } else {
        let Ok(read) = abi::read_c_string(ctx.core().process, ctx.env(), Va::new(family), FACE_ROOM).or_raise(at)? else {
            return Err(unsupported(api, Gdi32Case::UnreadableName));
        };
        Some(read.ok_or(unsupported(api, Gdi32Case::NameWithoutNul))?)
    };
    let rows = measured_family(ctx.core().code_page, name.as_deref()).ok_or(unsupported(api, Gdi32Case::UnmeasuredCharsetAndName))?;
    let (gdi, core, _) = ctx.parts();
    let walk = FontWalk::begin(gdi, core.code_page, (proc_addr, data), Table::Families, rows.iter().copied());
    next(gdi, core.code_page, at.thread, walk, NOTHING)
}
