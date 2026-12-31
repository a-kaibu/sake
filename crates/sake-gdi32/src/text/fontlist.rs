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
//! 一覧に出すのは、測った書体のうち機械に有るもの ([`sake::run::FontList`]): 既定では受け取ったフォントのファイルに面の有る書体
//! だけ。書体を一覧から選んで描くゲスト (体験版 7766) が、一覧に出た書体を必ず描ける。測った機械の出力と比べるときだけ全て。
//!
//! `EnumFontsA` (体験版 c02c の Inno Setup の子 trial.tmp。808 の guest/fontsa.c): どの名前と DC でも同じ引数の
//! `EnumFontFamiliesA` と同じ書体を同じ順に同じ引数で渡し、答えと最後のエラーも同じ。

use sake_save::Save;
use sake::win::args::{Flags, Hdc, Param};
use crate::cases::Gdi32Case;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use kome::ThreadId;

use crate::api::dc_ref_of;
use sake::end::End;
use sake::run::CodePage;
use sake::win::api::{Api, api, unsupported};
use sake::win::callback::{Arg, Callback};
use crate::then::GdiThen;
use sake::win::{Reply, state};
use sake::win::ctx::Ctx;
use crate::Gdi;
use sake_gdi32_core::typeface::listed::{FAMILY_ROWS_932, WIDE_FAMILY_LISTS, WIDE_FAMILY_ROWS, measured, rows_of, FAMILY_LISTS_932, listed_wide, measured_wide, name_matches};

mod walk;
mod wide;

pub use self::walk::FontWalk;
use self::wide::{enum_font_families_ex_w, enum_font_families_w, enum_fonts_w};

/// 書体の列挙の関数。
pub static APIS: [Api; 6] = [
    api!(Gdi32, "EnumFontFamiliesA", enum_font_families_a),
    api!(Gdi32, "EnumFontFamiliesExA", enum_font_families_ex_a),
    api!(Gdi32, "EnumFontFamiliesExW", portable enum_font_families_ex_w),
    api!(Gdi32, "EnumFontFamiliesW", enum_font_families_w),
    api!(Gdi32, "EnumFontsA", enum_fonts_a),
    api!(Gdi32, "EnumFontsW", enum_fonts_w),
];

const API: &str = "EnumFontFamiliesExA";
/// 家族の列挙の関数の名前。
const FAMILY_API: &str = "EnumFontFamiliesA";
/// EnumFontsA の名前 (家族の列挙と同じ)。
const FONTS_API: &str = "EnumFontsA";
/// LOGFONTA の大きさ。
const LOGFONT_LEN: usize = 60;
/// LOGFONTA の文字集合の位置。
const CHARSET_AT: usize = 23;
/// LOGFONTA の名前の位置と大きさ。
const FACE_AT: usize = 28;
/// LOGFONTA の名前の欄の大きさ (終わりの NUL を含む)。
const FACE_ROOM: usize = 32;
/// 書体が無い列挙の答え。
const NOTHING: u32 = 1;

/// 列挙の表の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Table {
    /// EnumFontFamiliesExA の `FONT_ROWS`。
    Fonts,
    /// EnumFontFamiliesA の `FAMILY_ROWS_932`。
    Families,
    /// EnumFontFamiliesExW の `WIDE_LISTS` の、この番号の列挙。
    Wide(usize),
    /// EnumFontFamiliesW と EnumFontsW の `WIDE_FAMILY_ROWS`。
    WideFamilies,
}

/// 次の書体の呼び戻し、無ければ `last` を返す。
///
/// # 契約
/// - 拒む: 表に無い番号なら `End`
/// - 後: 残りが在れば次の書体で呼び戻しを呼び (列挙を `thread` の列に戻す)、無ければ `last` @test(sake::guests fontenum::the_default_host_matches_windows)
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
            let listed = listed_wide(list, index).ok_or(state("W の書体の表に無い番号"))?;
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
    let args = vec![Arg::Record(font), Arg::Record(metrics), Arg::Value(kind), Arg::Pointer(data)];
    gdi.fonts_walking.entry(thread).or_default().push(walk);
    Ok(Reply::Call(Callback { target, args, then: GdiThen::Fonts.then() }))
}

/// 呼び戻しが戻った後。
///
/// # 契約
/// - 拒む: `thread` に途中の列挙が無ければ `End`。`next` の拒むもの
/// - 後: 呼び戻しが 0 なら列挙を終えて 0、他は次の書体へ (最後なら呼び戻しの答え) @test(sake::guests fontenum::the_default_host_matches_windows)
/// - 失敗: 変えうる gdi — 列挙を外した後で止まる
#[flux_rs::spec(fn(&mut Gdi, CodePage, ThreadId, u32) -> Result<Reply, End>)]
pub(crate) fn returned(gdi: &mut Gdi, page: CodePage, thread: ThreadId, result: u32) -> Result<Reply, End> {
    let walk = gdi.fonts_walking.get_mut(&thread).and_then(Vec::pop).ok_or(state("途中の書体の列挙が無い"))?;
    if result == 0 {
        return Ok(Reply::Return(0));
    }
    next(gdi, page, thread, walk, result)
}

/// # 契約
/// - 拒む: DC でないハンドル、読めない LOGFONTA、NUL の無い名前、測っていない文字集合と名前の組なら `End`
/// - 後: 測った組の書体を順に呼び戻しへ渡す (呼び戻しが 0 なら 0、全て渡せば最後の答え、書体が無ければ呼ばずに 1)。最後のエラーは変えない @test(sake::guests fontenum::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列挙を積んだ後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, Va, Param, Flags)) -> Result<Reply, End>)]
fn enum_font_families_ex_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, font, proc_addr, data, _flags): (Hdc, Va, Va, Param, Flags)) -> Result<Reply, End> {
    let at = ctx.at();
    dc_ref_of(ctx.dll(), API, dc.0)?;
    let Ok(bytes) = ctx.read_or_raise::<[u8; LOGFONT_LEN]>(font)? else {
        return Err(unsupported(API, Gdi32Case::UnreadableLogFont));
    };
    let (Some(&charset), Some(face)) = (bytes.get(CHARSET_AT), bytes.get(FACE_AT..)) else {
        return Err(unsupported(API, Gdi32Case::UnreadableLogFont));
    };
    let Some(end) = face.iter().position(|&byte| byte == 0) else {
        return Err(unsupported(API, Gdi32Case::NameWithoutNul));
    };
    let rows = measured(ctx.core().code_page, charset, face.get(..end).ok_or(unsupported(API, Gdi32Case::NameWithoutNul))?).ok_or(unsupported(API, Gdi32Case::UnmeasuredCharsetAndName))?;
    let (gdi, core, _) = ctx.parts();
    let walk = FontWalk::begin(gdi, core.code_page, (proc_addr.get(), u64::from(data.0)), Table::Fonts, rows.iter().copied());
    next(gdi, core.code_page, at.thread, walk, NOTHING)
}

/// 測った家族の列挙の書体の番号の列 (渡す順)。
///
/// # 契約
/// - 拒む: 932 でないコードページ (家族の列挙を測っていない)、測っていない名前なら `None`
/// - 後: 名前 (`None` は NULL) が大文字と小文字 (ASCII) を除いて同じ測った列挙の番号の列 @test(sake::guests japan::fontfam::the_japanese_host_matches_windows)
fn measured_family(page: CodePage, family: Option<&[u8]>) -> Option<&'static [u16]> {
    match page {
        CodePage::Japanese => FAMILY_LISTS_932.iter().find(|(known, _)| name_matches(*known, family)).map(|(_, rows)| *rows),
        CodePage::Western => None,
    }
}

/// 関数 `api` (`EnumFontFamiliesA` か `EnumFontsA`) の家族の列挙 (DC、家族の名前、呼び戻し、lParam)。
///
/// # 契約
/// - 拒む: DC でないハンドル、読めないか 32 バイトまでに NUL の無い名前、測っていない名前かコードページなら `End`
/// - 後: 測った名前の書体を順に呼び戻しへ渡す (呼び戻しが 0 なら 0、全て渡せば最後の答え、書体が無ければ呼ばずに 1)。最後のエラーは変えない @test(sake::guests japan::fontfam::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 列挙を積んだ後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, Va, Param)) -> Result<Reply, End>)]
fn enum_font_families_a(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Va, Va, Param)) -> Result<Reply, End> {
    walk_families(ctx, FAMILY_API, args)
}

/// `EnumFontsA(DC, 書体の名前, 呼び戻し, lParam)`。日本語の Windows 11 の 808 の PC (guest/fontsa.c) では、どの名前と DC
/// でも呼び戻しの引数 (FontType・LOGFONTA・TEXTMETRICA と NEWTEXTMETRICA の残り・lParam)・順・答え・最後のエラーが
/// 同じ引数の `EnumFontFamiliesA` と同じ (書体名の NUL より後ろは実機が前の中身を残すので比べない)。
///
/// # 契約
/// - 拒む: DC でないハンドル、読めないか 32 バイトまでに NUL の無い名前、測っていない名前かコードページなら `End`
/// - 後: 同じ引数の EnumFontFamiliesA と同じ書体を同じ順に呼び戻しへ渡し、同じ答え。最後のエラーは変えない @test(sake::guests japan::fontsa::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 列挙を積んだ後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, Va, Param)) -> Result<Reply, End>)]
fn enum_fonts_a(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Va, Va, Param)) -> Result<Reply, End> {
    walk_families(ctx, FONTS_API, args)
}

/// 家族の列挙 (EnumFontFamiliesA と EnumFontsA) を `api` の名前で始める。
///
/// # 契約
/// - 拒む: DC でないハンドル、読めないか 32 バイトまでに NUL の無い名前、測っていない名前かコードページなら `api` の `End`
/// - 後: 測った名前の書体を順に呼び戻しへ渡す列挙を始める @test(sake::guests japan::fontfam::the_japanese_host_matches_windows) @test(sake::guests japan::fontsa::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 列挙を積んだ後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (Hdc, Va, Va, Param)) -> Result<Reply, End>)]
fn walk_families(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, (dc, family, proc_addr, data): (Hdc, Va, Va, Param)) -> Result<Reply, End> {
    let at = ctx.at();
    dc_ref_of(ctx.dll(), api, dc.0)?;
    let name = if family.get() == 0 {
        None
    } else {
        let Ok(read) = abi::read_c_string(ctx.core().process, ctx.env(), family, FACE_ROOM).or_raise(at)? else {
            return Err(unsupported(api, Gdi32Case::UnreadableName));
        };
        Some(read.ok_or(unsupported(api, Gdi32Case::NameWithoutNul))?)
    };
    let rows = measured_family(ctx.core().code_page, name.as_deref()).ok_or(unsupported(api, Gdi32Case::UnmeasuredCharsetAndName))?;
    let (gdi, core, _) = ctx.parts();
    let walk = FontWalk::begin(gdi, core.code_page, (proc_addr.get(), u64::from(data.0)), Table::Families, rows.iter().copied());
    next(gdi, core.code_page, at.thread, walk, NOTHING)
}
