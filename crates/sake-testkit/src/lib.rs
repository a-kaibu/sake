//! sake の試験基盤。guest/ の C のゲストをビルドした実行ファイルと、ゲストが読むデータを渡す。
//!
//! 同じ実行ファイルを Windows 実機でも動かし、`guest/*.golden` (Windows 実機の標準出力) と
//! 比べる。CI の `windows` ジョブが実機の側を確かめる。

pub mod exports;
pub mod linux;
pub mod mac;
pub mod ne;
pub mod outside;
pub mod synth;
pub mod vtable;
pub mod x64;
mod fonts;
mod threads;

pub use self::fonts::{machine_font, machine_fonts};
pub use self::threads::some_threads;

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
pub const JAPANESE_GOLDENS: &[(&str, JapaneseGolden)] = &[
    ("accelansi", JapaneseGolden(include_bytes!("../../../guest/accelansi.ja-golden"))),
    ("accelkeys", JapaneseGolden(include_bytes!("../../../guest/accelkeys.ja-golden"))),
    ("accelmake", JapaneseGolden(include_bytes!("../../../guest/accelmake.ja-golden"))),
    ("bigfont", JapaneseGolden(include_bytes!("../../../guest/bigfont.ja-golden"))),
    ("charlower", JapaneseGolden(include_bytes!("../../../guest/charlower.ja-golden"))),
    ("charpages", JapaneseGolden(include_bytes!("../../../guest/charpages.ja-golden"))),
    ("charprev", JapaneseGolden(include_bytes!("../../../guest/charprev.ja-golden"))),
    ("chartype", JapaneseGolden(include_bytes!("../../../guest/chartype.ja-golden"))),
    ("charupper", JapaneseGolden(include_bytes!("../../../guest/charupper.ja-golden"))),
    ("childnest", JapaneseGolden(include_bytes!("../../../guest/childnest.ja-golden"))),
    ("cursorinfo", JapaneseGolden(include_bytes!("../../../guest/cursorinfo.ja-golden"))),
    ("ddenuma", JapaneseGolden(include_bytes!("../../../guest/ddenuma.ja-golden"))),
    ("dlgfocus", JapaneseGolden(include_bytes!("../../../guest/dlgfocus.ja-golden"))),
    ("dlgheld", JapaneseGolden(include_bytes!("../../../guest/dlgheld.ja-golden"))),
    ("dlgpitch", JapaneseGolden(include_bytes!("../../../guest/dlgpitch.ja-golden"))),
    ("drawcalc", JapaneseGolden(include_bytes!("../../../guest/drawcalc.ja-golden"))),
    ("drawpanel", JapaneseGolden(include_bytes!("../../../guest/drawpanel.ja-golden"))),
    ("dsalloc", JapaneseGolden(include_bytes!("../../../guest/dsalloc.ja-golden"))),
    ("dsgone", JapaneseGolden(include_bytes!("../../../guest/dsgone.ja-golden"))),
    ("dsmovie", JapaneseGolden(include_bytes!("../../../guest/dsmovie.ja-golden"))),
    ("dspins", JapaneseGolden(include_bytes!("../../../guest/dspins.ja-golden"))),
    ("dstimes", JapaneseGolden(include_bytes!("../../../guest/dstimes.ja-golden"))),
    ("dwcollect", JapaneseGolden(include_bytes!("../../../guest/dwcollect.ja-golden"))),
    ("dwedge", JapaneseGolden(include_bytes!("../../../guest/dwedge.ja-golden"))),
    ("dwface", JapaneseGolden(include_bytes!("../../../guest/dwface.ja-golden"))),
    ("dwfall", JapaneseGolden(include_bytes!("../../../guest/dwfall.ja-golden"))),
    ("dwfalljoin", JapaneseGolden(include_bytes!("../../../guest/dwfalljoin.ja-golden"))),
    ("dwfallmap", JapaneseGolden(include_bytes!("../../../guest/dwfallmap.ja-golden"))),
    ("dwheight", JapaneseGolden(include_bytes!("../../../guest/dwheight.ja-golden"))),
    ("dwfallsame", JapaneseGolden(include_bytes!("../../../guest/dwfallsame.ja-golden"))),
    ("dwfallrun", JapaneseGolden(include_bytes!("../../../guest/dwfallrun.ja-golden"))),
    ("dwfirstface", JapaneseGolden(include_bytes!("../../../guest/dwfirstface.ja-golden"))),
    ("dwfirstfile", JapaneseGolden(include_bytes!("../../../guest/dwfirstfile.ja-golden"))),
    ("dwfirstoutline", JapaneseGolden(include_bytes!("../../../guest/dwfirstoutline.ja-golden"))),
    ("dwfirstpick", JapaneseGolden(include_bytes!("../../../guest/dwfirstpick.ja-golden"))),
    ("dwfirsttable", JapaneseGolden(include_bytes!("../../../guest/dwfirsttable.ja-golden"))),
    ("dwfont", JapaneseGolden(include_bytes!("../../../guest/dwfont.ja-golden"))),
    ("dwfonts", JapaneseGolden(include_bytes!("../../../guest/dwfonts.ja-golden"))),
    ("dwfresh", JapaneseGolden(include_bytes!("../../../guest/dwfresh.ja-golden"))),
    ("dwhold", JapaneseGolden(include_bytes!("../../../guest/dwhold.ja-golden"))),
    ("dwjustset", JapaneseGolden(include_bytes!("../../../guest/dwjustset.ja-golden"))),
    ("dwkey", JapaneseGolden(include_bytes!("../../../guest/dwkey.ja-golden"))),
    ("dwmatch", JapaneseGolden(include_bytes!("../../../guest/dwmatch.ja-golden"))),
    ("dwobj", JapaneseGolden(include_bytes!("../../../guest/dwobj.ja-golden"))),
    ("dwoutline", JapaneseGolden(include_bytes!("../../../guest/dwoutline.ja-golden"))),
    ("dwpick", JapaneseGolden(include_bytes!("../../../guest/dwpick.ja-golden"))),
    ("dwtypo", JapaneseGolden(include_bytes!("../../../guest/dwtypo.ja-golden"))),
    ("dwtypofresh", JapaneseGolden(include_bytes!("../../../guest/dwtypofresh.ja-golden"))),
    ("dwtypomatch", JapaneseGolden(include_bytes!("../../../guest/dwtypomatch.ja-golden"))),
    ("dxfont", JapaneseGolden(include_bytes!("../../../guest/dxfont.ja-golden"))),
    ("enumfonts", JapaneseGolden(include_bytes!("../../../guest/enumfonts.ja-golden"))),
    ("exename", JapaneseGolden(include_bytes!("../../../guest/exename.ja-golden"))),
    ("expandenv", JapaneseGolden(include_bytes!("../../../guest/expandenv.ja-golden"))),
    ("extfirst", JapaneseGolden(include_bytes!("../../../guest/extfirst.ja-golden"))),
    ("facefall", JapaneseGolden(include_bytes!("../../../guest/facefall.ja-golden"))),
    ("filetitle", JapaneseGolden(include_bytes!("../../../guest/filetitle.ja-golden"))),
    ("fontfam", JapaneseGolden(include_bytes!("../../../guest/fontfam.ja-golden"))),
    ("fontfilew", JapaneseGolden(include_bytes!("../../../guest/fontfilew.ja-golden"))),
    ("fontsa", JapaneseGolden(include_bytes!("../../../guest/fontsa.ja-golden"))),
    ("fontsubst", JapaneseGolden(include_bytes!("../../../guest/fontsubst.ja-golden"))),
    ("fontw", JapaneseGolden(include_bytes!("../../../guest/fontw.ja-golden"))),
    ("gdipfam", JapaneseGolden(include_bytes!("../../../guest/gdipfam.ja-golden"))),
    ("gdipfont", JapaneseGolden(include_bytes!("../../../guest/gdipfont.ja-golden"))),
    ("gdiplist", JapaneseGolden(include_bytes!("../../../guest/gdiplist.ja-golden"))),
    ("gditext", JapaneseGolden(include_bytes!("../../../guest/gditext.ja-golden"))),
    ("glyphbold", JapaneseGolden(include_bytes!("../../../guest/glyphbold.ja-golden"))),
    ("glyphchar", JapaneseGolden(include_bytes!("../../../guest/glyphchar.ja-golden"))),
    ("glyphdense", JapaneseGolden(include_bytes!("../../../guest/glyphdense.ja-golden"))),
    ("glyphsizes", JapaneseGolden(include_bytes!("../../../guest/glyphsizes.ja-golden"))),
    ("hidfocus", JapaneseGolden(include_bytes!("../../../guest/hidfocus.ja-golden"))),
    ("imestatus", JapaneseGolden(include_bytes!("../../../guest/imestatus.ja-golden"))),
    ("imewnd", JapaneseGolden(include_bytes!("../../../guest/imewnd.ja-golden"))),
    ("kanawidth", JapaneseGolden(include_bytes!("../../../guest/kanawidth.ja-golden"))),
    ("linkdraw", JapaneseGolden(include_bytes!("../../../guest/linkdraw.ja-golden"))),
    ("loadstr", JapaneseGolden(include_bytes!("../../../guest/loadstr.ja-golden"))),
    ("lonebyte", JapaneseGolden(include_bytes!("../../../guest/lonebyte.ja-golden"))),
    ("mbcs", JapaneseGolden(include_bytes!("../../../guest/mbcs.ja-golden"))),
    ("meiryow", JapaneseGolden(include_bytes!("../../../guest/meiryow.ja-golden"))),
    ("menu", JapaneseGolden(include_bytes!("../../../guest/menu.ja-golden"))),
    ("menuchars", JapaneseGolden(include_bytes!("../../../guest/menuchars.ja-golden"))),
    ("menupairs", JapaneseGolden(include_bytes!("../../../guest/menupairs.ja-golden"))),
    ("menuquery", JapaneseGolden(include_bytes!("../../../guest/menuquery.ja-golden"))),
    ("menusplit", JapaneseGolden(include_bytes!("../../../guest/menusplit.ja-golden"))),
    ("menusym", JapaneseGolden(include_bytes!("../../../guest/menusym.ja-golden"))),
    ("menuwide", JapaneseGolden(include_bytes!("../../../guest/menuwide.ja-golden"))),
    ("nls", JapaneseGolden(include_bytes!("../../../guest/nls.ja-golden"))),
    ("oemchar", JapaneseGolden(include_bytes!("../../../guest/oemchar.ja-golden"))),
    ("outlinetm", JapaneseGolden(include_bytes!("../../../guest/outlinetm.ja-golden"))),
    ("pathgrid", JapaneseGolden(include_bytes!("../../../guest/pathgrid.ja-golden"))),
    ("pathjoin", JapaneseGolden(include_bytes!("../../../guest/pathjoin.ja-golden"))),
    ("pathpfx", JapaneseGolden(include_bytes!("../../../guest/pathpfx.ja-golden"))),
    ("pathwarm", JapaneseGolden(include_bytes!("../../../guest/pathwarm.ja-golden"))),
    ("printfset", JapaneseGolden(include_bytes!("../../../guest/printfset.ja-golden"))),
    ("qlieconf", JapaneseGolden(include_bytes!("../../../guest/qlieconf.ja-golden"))),
    ("rich20ja", JapaneseGolden(include_bytes!("../../../guest/rich20ja.ja-golden"))),
    ("rtfja", JapaneseGolden(include_bytes!("../../../guest/rtfja.ja-golden"))),
    ("sfxrich", JapaneseGolden(include_bytes!("../../../guest/sfxrich.ja-golden"))),
    ("shelldlg", JapaneseGolden(include_bytes!("../../../guest/shelldlg.ja-golden"))),
    ("shlmisc", JapaneseGolden(include_bytes!("../../../guest/shlmisc.ja-golden"))),
    ("sortkeyja", JapaneseGolden(include_bytes!("../../../guest/sortkeyja.ja-golden"))),
    ("stringsort", JapaneseGolden(include_bytes!("../../../guest/stringsort.ja-golden"))),
    ("stringtail", JapaneseGolden(include_bytes!("../../../guest/stringtail.ja-golden"))),
    ("stock", JapaneseGolden(include_bytes!("../../../guest/stock.ja-golden"))),
    ("stockfont", JapaneseGolden(include_bytes!("../../../guest/stockfont.ja-golden"))),
    ("strfirsta", JapaneseGolden(include_bytes!("../../../guest/strfirsta.ja-golden"))),
    ("strfirste", JapaneseGolden(include_bytes!("../../../guest/strfirste.ja-golden"))),
    ("strfirsti", JapaneseGolden(include_bytes!("../../../guest/strfirsti.ja-golden"))),
    ("strfirstl", JapaneseGolden(include_bytes!("../../../guest/strfirstl.ja-golden"))),
    ("strfirstm", JapaneseGolden(include_bytes!("../../../guest/strfirstm.ja-golden"))),
    ("strfirstp", JapaneseGolden(include_bytes!("../../../guest/strfirstp.ja-golden"))),
    ("strfirstr", JapaneseGolden(include_bytes!("../../../guest/strfirstr.ja-golden"))),
    ("strfirsts", JapaneseGolden(include_bytes!("../../../guest/strfirsts.ja-golden"))),
    ("strfirstt", JapaneseGolden(include_bytes!("../../../guest/strfirstt.ja-golden"))),
    ("strfirstv", JapaneseGolden(include_bytes!("../../../guest/strfirstv.ja-golden"))),
    ("strfirstw", JapaneseGolden(include_bytes!("../../../guest/strfirstw.ja-golden"))),
    ("strfirstx", JapaneseGolden(include_bytes!("../../../guest/strfirstx.ja-golden"))),
    ("strgrid", JapaneseGolden(include_bytes!("../../../guest/strgrid.ja-golden"))),
    ("strgridw", JapaneseGolden(include_bytes!("../../../guest/strgridw.ja-golden"))),
    ("themebtn", JapaneseGolden(include_bytes!("../../../guest/themebtn.ja-golden"))),
    ("themebar", JapaneseGolden(include_bytes!("../../../guest/themebar.ja-golden"))),
    ("verlang", JapaneseGolden(include_bytes!("../../../guest/verlang.ja-golden"))),
    ("wizrange", JapaneseGolden(include_bytes!("../../../guest/wizrange.ja-golden"))),
    ("wizbeat", JapaneseGolden(include_bytes!("../../../guest/wizbeat.ja-golden"))),
    ("wizprog", JapaneseGolden(include_bytes!("../../../guest/wizprog.ja-golden"))),
    ("uilang", JapaneseGolden(include_bytes!("../../../guest/uilang.ja-golden"))),
    ("urlchars", JapaneseGolden(include_bytes!("../../../guest/urlchars.ja-golden"))),
    ("urlgrid", JapaneseGolden(include_bytes!("../../../guest/urlgrid.ja-golden"))),
    ("widefont", JapaneseGolden(include_bytes!("../../../guest/widefont.ja-golden"))),
    ("winnls", JapaneseGolden(include_bytes!("../../../guest/winnls.ja-golden"))),
    ("wizcues", JapaneseGolden(include_bytes!("../../../guest/wizcues.ja-golden"))),
    ("wizedit", JapaneseGolden(include_bytes!("../../../guest/wizedit.ja-golden"))),
    ("wizfont", JapaneseGolden(include_bytes!("../../../guest/wizfont.ja-golden"))),
    ("wizja", JapaneseGolden(include_bytes!("../../../guest/wizja.ja-golden"))),
    ("wizlines", JapaneseGolden(include_bytes!("../../../guest/wizlines.ja-golden"))),
    ("wizlist", JapaneseGolden(include_bytes!("../../../guest/wizlist.ja-golden"))),
    ("wizlong", JapaneseGolden(include_bytes!("../../../guest/wizlong.ja-golden"))),
    ("wizmemo", JapaneseGolden(include_bytes!("../../../guest/wizmemo.ja-golden"))),
    ("wiznext", JapaneseGolden(include_bytes!("../../../guest/wiznext.ja-golden"))),
    ("wizpaint", JapaneseGolden(include_bytes!("../../../guest/wizpaint.ja-golden"))),
    ("wizrich", JapaneseGolden(include_bytes!("../../../guest/wizrich.ja-golden"))),
    ("wizrun", JapaneseGolden(include_bytes!("../../../guest/wizrun.ja-golden"))),
    ("wiztext", JapaneseGolden(include_bytes!("../../../guest/wiztext.ja-golden"))),
    ("wraptext", JapaneseGolden(include_bytes!("../../../guest/wraptext.ja-golden"))),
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
    /// sake を、ポップアップメニューを絵を描かずに開く設定で動かすか。
    pub undrawn_menus: bool,
    /// sake を、ドライバーのある機械の OpenGL を見せる設定で動かすか (guests.toml の compat)。
    pub compat: bool,
    /// CI の Windows のジョブで sake (実ホスト) も動かして golden と比べるか (false は実機で測った表だけのゲスト)。
    pub sake: bool,
    /// コマンド行の引数 (実行ファイルの名前の後)。
    pub arguments: &'static [&'static str],
    /// 標準入力のパイプの中身 (`None` は NUL)。
    pub stdin: Option<&'static str>,
}

include!(concat!(env!("OUT_DIR"), "/guests.rs"));

#[cfg(test)]
mod tests {
    use sake_guestbuild::native::{FIRST_INPUTS, uses_the_desktop};

    use super::GUESTS;

    #[test]
    fn the_first_inputs_are_compared_window_guests() {
        assert!(FIRST_INPUTS.iter().all(|name| GUESTS.iter().any(|guest| guest.name == *name && guest.golden.is_some() && uses_the_desktop(guest.exe))));
    }
}
