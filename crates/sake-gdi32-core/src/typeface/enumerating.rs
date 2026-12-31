//! 書体の列挙 (gdi32 の `EnumFontFamiliesExA`・`EnumFontFamiliesA`・`EnumFontsA` と W の三つ)。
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
//! (書体があるかを sake が知らないので) 断る。
//!
//! 家族の列挙 `EnumFontFamiliesA` (体験版 f5b8。日本語の Windows 11 の 808 の PC の guest/fontfam.ja-golden。fontenum.932.txt も
//! 同じ PC の出力): 名前 NULL は EnumFontFamiliesExA(DEFAULT_CHARSET、空の名前) の書体ごとの最初の行を同じ順に渡し、
//! 置き換えの名前 (Arial Baltic・Courier New CE など。Ex の列挙には無い) を元の書体の直後に、その文字集合の元の行の名前を
//! 置き換えて渡す。名前があればその家族の形ごとに文字集合 0 の行と置き換えの名前の行。呼び戻しは (ENUMLOGFONTA、
//! NEWTEXTMETRICA (TrueType でなければ TEXTMETRICA)、FontType、lParam)、止め方・答え・最後のエラーは Ex と同じ。表は 932 の
//! 測った名前の分だけで、1252 の家族の列挙は測っていない。
//!
//! W の列挙 `EnumFontFamiliesExW` (体験版 47d8): 日本語の Windows (808 の PC、guest/widefont.ja-golden) の「ＭＳ ゴシック」は
//! 文字集合ごとに一つの書体、DEFAULT_CHARSET は扱う七つの文字集合の順。OS/2 に無い中国語の文字集合 (0x86・0x88) も、頼んだ
//! 文字集合の書体が一つ来て、文字集合の名前だけが英語の CHINESE_GB2312・CHINESE_BIG5 になる。止め方・答え・最後のエラーは
//! A と同じ。`EnumFontFamiliesW` と `EnumFontsW` (CI の 1252 の Windows、guest/fontfamw.golden) の呼び戻しは (ENUMLOGFONTW、
//! NEWTEXTMETRICW (TrueType でなければ TEXTMETRICW)、FontType、lParam)。名前のある列挙と空の名前は二つの関数で同じで、
//! 名前 NULL は EnumFontsW だけが、可変の書体 (Cascadia Code・Cascadia Mono) の形ごとの行も渡す。DC でないハンドルは
//! ERROR_INVALID_HANDLE で 0。
//!
//! 一覧に出すのは、測った書体のうち機械に有るもの: 既定では受け取ったフォントのファイルに面の有る書体だけ。書体を一覧から
//! 選んで描くゲスト (体験版 7766) が、一覧に出た書体を必ず描ける。測った機械の出力と比べるときだけ全て。
//!
//! `EnumFontsA` (体験版 c02c の Inno Setup の子 trial.tmp。808 の guest/fontsa.c): どの名前と DC でも同じ引数の
//! `EnumFontFamiliesA` と同じ書体を同じ順に同じ引数で渡し、答えと最後のエラーも同じ。

use sake_font::sysface::FontFile;
use sake_kernel32_core::codepage::CodePage;
use sake_save::Save;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Ask, Halt, Step};

use crate::cases::Gdi32Case;
use crate::dc::Hgdi;

pub use self::calls::{EnumFontFamiliesA, EnumFontFamiliesExA, EnumFontFamiliesExW, EnumFontFamiliesW, EnumFontsA, EnumFontsW, Entry, Enumeration};
pub use self::walk::FontWalk;

mod calls;
mod walk;

/// 列挙の読むオブジェクトの表と、機械の一覧の決まり。
pub trait Listing {
    /// `handle` が DC か。
    fn is_dc(&self, handle: Hgdi) -> bool;

    /// `handle` が生きているオブジェクトか。
    fn is_live(&self, handle: Hgdi) -> bool;

    /// 測った一覧の書体のうち、受け取ったファイルに面が有るか `held` のものを、一覧に出すか。
    fn lists(&self, held: bool) -> bool;
}

/// 処理の関数の引数のほかに借りるもの。
pub struct Enumerating<'a> {
    /// オブジェクトの表。
    pub table: &'a dyn Listing,
    /// 機械のフォントのファイル。
    pub files: &'a [FontFile],
    /// 入力を読むゲストのメモリ。
    pub guest: Guest<'a>,
    /// 既定の ANSI コードページ。
    pub code_page: CodePage,
}

/// 書体の呼び戻し一回。
#[derive(Debug, PartialEq, Eq)]
pub struct Visit {
    /// 呼び戻し。
    pub target: u32,
    /// ENUMLOGFONT の構造体。
    pub font: Vec<u8>,
    /// TEXTMETRIC の構造体。
    pub metrics: Vec<u8>,
    /// FontType。
    pub kind: u32,
    /// 呼び戻しに渡す lParam。
    pub data: u64,
}

impl Ask for Visit {
    type Reply = u32;
}

/// 書体が無い列挙の答え。
const NOTHING: u32 = 1;

/// 扱わない理由で止まる。
fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 次の書体の呼び戻し、無ければ `last` で終わる。
fn advance(code_page: CodePage, mut walk: FontWalk, last: u32) -> Result<Step<Visit, FontWalk>, Halt> {
    match walk.visit(code_page)? {
        Some(visit) => Ok(Step::Ask(visit, walk)),
        None => Ok(Step::Done(Answer::new(last))),
    }
}

/// 呼び戻しが戻った後: 0 なら列挙を終えて 0、他は次の書体へ (最後なら呼び戻しの答え)。
fn resume(state: &Enumerating<'_>, walk: FontWalk, result: u32) -> Result<Step<Visit, FontWalk>, Halt> {
    if result == 0 {
        return Ok(Step::Done(Answer::new(0)));
    }
    advance(state.code_page, walk, result)
}
