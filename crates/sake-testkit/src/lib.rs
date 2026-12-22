//! sake の試験基盤。guest/ の C のゲストをビルドした実行ファイルと、ゲストが読むデータを渡す。
//!
//! 同じ実行ファイルを Windows 実機でも動かし、`guest/*.golden` (Windows 実機の標準出力) と
//! 比べる。CI の `windows` ジョブが実機の側を確かめる。

pub mod synth;
mod fonts;

pub use self::fonts::{MACHINE_FONTS, machine_fonts};

/// 縦断シナリオのゲストが C:\data.txt として読む内容。
pub const HEADLESS_DATA: &[u8] = include_bytes!("../../../guest/data.txt");

/// 日本語版 Windows 実機 (既定の ANSI コードページ 932) で測ったゲストの標準出力 (guest/*.ja-golden)。CI の
/// Windows 実機は 1252 なので CI では出し直さず、sake も 932 で動かして比べる (型で 1252 の比べ方と分ける)。
#[derive(Clone, Copy, Debug)]
pub struct JapaneseGolden(pub &'static [u8]);

/// Shift_JIS の名前の縦断シナリオのゲストが日本語版 Windows 実機で書く標準出力。
pub const SJISPATH_GOLDEN: JapaneseGolden = JapaneseGolden(include_bytes!("../../../guest/sjispath.ja-golden"));

/// システムのメッセージの文を問うゲストが日本語版 Windows 実機 (808) で書く標準出力 (guest/formatmsg.c)。
pub const FORMATMSG_JA_GOLDEN: JapaneseGolden = JapaneseGolden(include_bytes!("../../../guest/formatmsg.ja-golden"));

/// 地域を列挙するゲストが日本語版 Windows 実機 (808) で書く標準出力 (guest/locales.c)。地域にコードページの無い名前
/// (Māori) だけが 1252 の出力と違う。
pub const LOCALES_JA_GOLDEN: JapaneseGolden = JapaneseGolden(include_bytes!("../../../guest/locales.ja-golden"));
/// 日本語版 Windows 実機で測った、golden のあるゲスト (guest/guests.toml の名前) の標準出力。CI の golden と同じ実行ファイルを
/// 932 で動かして比べる。
pub const JAPANESE_GOLDENS: [(&str, JapaneseGolden); 38] = [
    ("charlower", JapaneseGolden(include_bytes!("../../../guest/charlower.ja-golden"))),
    ("charprev", JapaneseGolden(include_bytes!("../../../guest/charprev.ja-golden"))),
    ("charupper", JapaneseGolden(include_bytes!("../../../guest/charupper.ja-golden"))),
    ("childnest", JapaneseGolden(include_bytes!("../../../guest/childnest.ja-golden"))),
    ("dlgfocus", JapaneseGolden(include_bytes!("../../../guest/dlgfocus.ja-golden"))),
    ("dlgheld", JapaneseGolden(include_bytes!("../../../guest/dlgheld.ja-golden"))),
    ("dlgpitch", JapaneseGolden(include_bytes!("../../../guest/dlgpitch.ja-golden"))),
    ("dxfont", JapaneseGolden(include_bytes!("../../../guest/dxfont.ja-golden"))),
    ("enumfonts", JapaneseGolden(include_bytes!("../../../guest/enumfonts.ja-golden"))),
    ("exename", JapaneseGolden(include_bytes!("../../../guest/exename.ja-golden"))),
    ("expandenv", JapaneseGolden(include_bytes!("../../../guest/expandenv.ja-golden"))),
    ("fontfam", JapaneseGolden(include_bytes!("../../../guest/fontfam.ja-golden"))),
    ("fontfilew", JapaneseGolden(include_bytes!("../../../guest/fontfilew.ja-golden"))),
    ("fontsa", JapaneseGolden(include_bytes!("../../../guest/fontsa.ja-golden"))),
    ("fontsubst", JapaneseGolden(include_bytes!("../../../guest/fontsubst.ja-golden"))),
    ("fontw", JapaneseGolden(include_bytes!("../../../guest/fontw.ja-golden"))),
    ("glyphbold", JapaneseGolden(include_bytes!("../../../guest/glyphbold.ja-golden"))),
    ("glyphdense", JapaneseGolden(include_bytes!("../../../guest/glyphdense.ja-golden"))),
    ("glyphsizes", JapaneseGolden(include_bytes!("../../../guest/glyphsizes.ja-golden"))),
    ("hidfocus", JapaneseGolden(include_bytes!("../../../guest/hidfocus.ja-golden"))),
    ("kanawidth", JapaneseGolden(include_bytes!("../../../guest/kanawidth.ja-golden"))),
    ("loadstr", JapaneseGolden(include_bytes!("../../../guest/loadstr.ja-golden"))),
    ("lonebyte", JapaneseGolden(include_bytes!("../../../guest/lonebyte.ja-golden"))),
    ("mbcs", JapaneseGolden(include_bytes!("../../../guest/mbcs.ja-golden"))),
    ("menu", JapaneseGolden(include_bytes!("../../../guest/menu.ja-golden"))),
    ("menuchars", JapaneseGolden(include_bytes!("../../../guest/menuchars.ja-golden"))),
    ("menupairs", JapaneseGolden(include_bytes!("../../../guest/menupairs.ja-golden"))),
    ("nls", JapaneseGolden(include_bytes!("../../../guest/nls.ja-golden"))),
    ("oemchar", JapaneseGolden(include_bytes!("../../../guest/oemchar.ja-golden"))),
    ("outlinetm", JapaneseGolden(include_bytes!("../../../guest/outlinetm.ja-golden"))),
    ("pathgrid", JapaneseGolden(include_bytes!("../../../guest/pathgrid.ja-golden"))),
    ("sfxrich", JapaneseGolden(include_bytes!("../../../guest/sfxrich.ja-golden"))),
    ("sortkeyja", JapaneseGolden(include_bytes!("../../../guest/sortkeyja.ja-golden"))),
    ("stringsort", JapaneseGolden(include_bytes!("../../../guest/stringsort.ja-golden"))),
    ("stringtail", JapaneseGolden(include_bytes!("../../../guest/stringtail.ja-golden"))),
    ("uilang", JapaneseGolden(include_bytes!("../../../guest/uilang.ja-golden"))),
    ("widefont", JapaneseGolden(include_bytes!("../../../guest/widefont.ja-golden"))),
    ("winnls", JapaneseGolden(include_bytes!("../../../guest/winnls.ja-golden"))),
];

/// DLL の縦断シナリオの下の DLL (`guest/dllbase.c`、dllbase.dll)。
pub const DLLBASE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dllbase.dll"));

/// DLL の縦断シナリオの上の DLL (`guest/dllmod.c`、dllmod.dll)。
pub const DLLMOD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dllmod.dll"));

/// モジュールのアドレスを調べるゲストが読む DLL。
pub const CAPTURE_OWNER_IMAGE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/capture_owner_image.dll"));

/// ゲストの一覧 (guest/guests.toml) の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Guest {
    /// guest/<name>.c の名前。
    pub name: &'static str,
    /// 実機と sake で動かすときの実行ファイルの名前。
    pub file: &'static str,
    /// 実行ファイル。
    pub exe: &'static [u8],
    /// Windows 実機の標準出力 (guest/<name>.golden)。CI の Windows 実機と比べるゲストだけが持つ。
    pub golden: Option<&'static [u8]>,
    /// Windows 実機の標準エラー (guest/<name>.stderr)。
    pub stderr: Option<&'static [u8]>,
    /// Windows 実機の終了コード。
    pub exit: u32,
    /// golden と比べるとき sake を動かす ANSI コードページ (guests.toml に無ければ、golden を出した CI の Windows の 1252)。
    pub codepage: u16,
    /// CI の Windows のジョブで sake (実ホスト) も動かして golden と比べるか (false は実機で測った表だけのゲスト)。
    pub sake: bool,
}

include!(concat!(env!("OUT_DIR"), "/guests.rs"));
