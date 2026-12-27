//! 縦断シナリオ: golden のある全てのゲスト (guest/guests.toml の `golden = true`)。
//! 偽のホストの様々な振る舞いの下で、標準出力・標準エラー・終了コードが Windows 実機
//! (guest/<名前>.golden と guest/<名前>.stderr) と同じで、資源が残らない。
//! ゲストごとの試験は guest/guests.toml から作る (ゲストを足すときにこのファイルは変えない)。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/apart.rs"]
mod apart;
#[cfg(test)]
#[path = "common/japanese.rs"]
mod japanese;
#[cfg(test)]
#[path = "common/directshow.rs"]
mod directshow;
#[cfg(test)]
#[path = "common/machine_fonts.rs"]
mod machine_fonts;
#[cfg(test)]
#[path = "common/listed.rs"]
mod listed;
#[cfg(test)]
#[path = "common/regressions.rs"]
mod regressions;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
use self::japanese::matches_japanese_windows;
#[cfg(test)]
use self::listed::{cached_matches_japanese_windows, matches_windows, restarting_matches_japanese_windows, steps_matching_windows};
#[cfg(test)]
use self::regressions::REGRESSIONS;

/// 日本語版 Windows 実機の出力のあるゲストは、どれも下の試験のどれかで比べる (このファイルと wizard.rs と DirectShow と表の元のゲストの試験に呼び出しがあるかを見る。名前の並びを別に持たない)。
#[test]
fn every_japanese_golden_has_a_test() {
    for (name, _) in sake_testkit::JAPANESE_GOLDENS {
        let compared = format!("matches_japanese_windows(\"{name}\"");
        assert!([include_str!("guests.rs"), include_str!("common/directshow.rs"), include_str!("wizard.rs"), include_str!("dwfallmap.rs")].iter().any(|tests| tests.contains(&compared)), "{name} の ja-golden を比べる試験が無い");
    }
}

/// `guest/dlgpitch.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dlgpitch_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dlgpitch"), Ok(()));
}

/// 日本語の文字の WM_CHAR と WM_SYSCHAR の読み方。
#[test]
fn accelansi_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("accelansi"), Ok(()));
}

/// 日本語の画面の言語の名前を短い入れ物に書く。
#[test]
fn verlang_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("verlang"), Ok(()));
}

/// 日本語の設定のアクセラレータのキーの合い方。
#[test]
fn accelkeys_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("accelkeys"), Ok(()));
}

/// 日本語の設定で作って写すアクセラレータの表。
#[test]
fn accelmake_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("accelmake"), Ok(()));
}

/// 日本語の設定で読む MENUITEMINFO の欄と名前。
#[test]
fn menuquery_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("menuquery"), Ok(()));
}

/// 日本語の設定で 2 バイトの文字の途中までの入れ物へ読む名前。
#[test]
fn menusplit_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("menusplit"), Ok(()));
}

/// 日本語の設定で付けて読む、A と W のメニューの項目の名前。
#[test]
fn menuwide_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("menuwide"), Ok(()));
}

/// `guest/ddenuma.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn ddenuma_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("ddenuma"), Ok(()));
}

/// `guest/facefall.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn facefall_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("facefall"), Ok(()));
}

/// `guest/widefont.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn widefont_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("widefont"), Ok(()));
}

/// `guest/bigfont.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn bigfont_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("bigfont"), Ok(()));
}

/// `guest/meiryow.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn meiryow_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("meiryow"), Ok(()));
}

/// `guest/cursorinfo.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn cursorinfo_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("cursorinfo"), Ok(()));
}

/// `guest/dxfont.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dxfont_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dxfont"), Ok(()));
}

/// `guest/stringsort.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn stringsort_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("stringsort"), Ok(()));
}

/// `guest/lonebyte.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn lonebyte_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("lonebyte"), Ok(()));
}

/// `guest/sfxrich.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn sfxrich_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("sfxrich"), Ok(()));
}

/// `guest/stringtail.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn stringtail_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("stringtail"), Ok(()));
}

/// `guest/fontfam.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn fontfam_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("fontfam"), Ok(()));
}

/// `guest/gdipfam.c` (GDI+ の書体の族と集まり) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn gdipfam_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("gdipfam"), Ok(()));
}

/// `guest/gdipfont.c` (GDI+ のフォントと LOGFONT) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn gdipfont_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("gdipfont"), Ok(()));
}

/// `guest/gdiplist.c` (GDI+ の機械の書体の一覧) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn gdiplist_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("gdiplist"), Ok(()));
}

/// `guest/imestatus.c` (IME の状態) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn imestatus_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("imestatus"), Ok(()));
}

/// `guest/dwcollect.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwcollect_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwcollect"), Ok(()));
}

/// `guest/dwedge.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwedge_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwedge"), Ok(()));
}

/// `guest/dwface.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwface_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwface"), Ok(()));
}

/// `guest/dwfirstface.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwfirstface_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwfirstface"), Ok(()));
}

/// `guest/dwfirstfile.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwfirstfile_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwfirstfile"), Ok(()));
}

/// `guest/dwfirstoutline.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwfirstoutline_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwfirstoutline"), Ok(()));
}

/// `guest/dwfirstpick.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwfirstpick_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwfirstpick"), Ok(()));
}

/// `guest/dwfall.c` は、書体のファイルを初めて使って最後のエラーが 0 になる 7 行のその値の他は、日本語版 Windows 実機 (932、808 の PC) と同じ。
///
/// CI の Windows ではどの書体の初めてでも最後のエラーは変わらず、808 でも 7 行の他の書体の初めては変わらない (docs/measured/dwrite.md)。
#[test]
fn dwfall_matches_japanese_windows() {
    assert_eq!(cached_matches_japanese_windows("dwfall"), Ok(()));
}

/// `guest/dwfalljoin.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwfalljoin_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwfalljoin"), Ok(()));
}

/// `guest/dwheight.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwheight_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwheight"), Ok(()));
}

/// `guest/dwfallrun.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwfallrun_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwfallrun"), Ok(()));
}

/// `guest/dwfirsttable.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwfirsttable_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwfirsttable"), Ok(()));
}

/// `guest/dwfont.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwfont_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwfont"), Ok(()));
}

/// `guest/dwfonts.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwfonts_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwfonts"), Ok(()));
}

/// `guest/dwfresh.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwfresh_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwfresh"), Ok(()));
}

/// `guest/dwhold.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwhold_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwhold"), Ok(()));
}

/// `guest/dwkey.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwkey_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwkey"), Ok(()));
}

/// `guest/dwmatch.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwmatch_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwmatch"), Ok(()));
}

/// `guest/dwobj.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwobj_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwobj"), Ok(()));
}

/// `guest/dwoutline.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwoutline_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwoutline"), Ok(()));
}

/// `guest/dwpick.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwpick_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwpick"), Ok(()));
}

/// `guest/dwtypo.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwtypo_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwtypo"), Ok(()));
}

/// `guest/dwtypofresh.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwtypofresh_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwtypofresh"), Ok(()));
}

/// `guest/dwtypomatch.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dwtypomatch_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dwtypomatch"), Ok(()));
}

/// `guest/menu.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn menu_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("menu"), Ok(()));
}

/// `guest/menuchars.c` (932 の全ての文字と下線の印の、メニューの項目の幅) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn menuchars_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("menuchars"), Ok(()));
}

/// `guest/menusym.c` (メニューの記号の文字の項目の幅) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn menusym_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("menusym"), Ok(()));
}

/// `guest/menupairs.c` (メニューの隣り合う文字の組の字詰め) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn menupairs_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("menupairs"), Ok(()));
}

/// `guest/imewnd.c` (既定の IME のウィンドウと入力文脈の状態) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn imewnd_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("imewnd"), Ok(()));
}

/// `guest/winnls.c` (IME の入り切り) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn winnls_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("winnls"), Ok(()));
}

/// `guest/fontsa.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn fontsa_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("fontsa"), Ok(()));
}

/// `guest/fontfilew.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn fontfilew_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("fontfilew"), Ok(()));
}

/// `guest/gditext.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn gditext_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("gditext"), Ok(()));
}

/// `guest/stock.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn stock_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("stock"), Ok(()));
}

/// `guest/stockfont.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn stockfont_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("stockfont"), Ok(()));
}

/// `guest/fontsubst.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn fontsubst_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("fontsubst"), Ok(()));
}

/// `guest/shelldlg.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn shelldlg_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("shelldlg"), Ok(()));
}

/// `guest/fontw.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn fontw_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("fontw"), Ok(()));
}

/// `guest/kanawidth.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn kanawidth_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("kanawidth"), Ok(()));
}

/// `guest/glyphbold.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn glyphbold_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("glyphbold"), Ok(()));
}

/// `guest/glyphchar.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn glyphchar_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("glyphchar"), Ok(()));
}

/// `guest/glyphdense.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn glyphdense_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("glyphdense"), Ok(()));
}

/// `guest/glyphsizes.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn glyphsizes_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("glyphsizes"), Ok(()));
}

/// `guest/charlower.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn charlower_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("charlower"), Ok(()));
}

/// `guest/charprev.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn charprev_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("charprev"), Ok(()));
}

/// `guest/chartype.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn chartype_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("chartype"), Ok(()));
}

/// `guest/charpages.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn charpages_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("charpages"), Ok(()));
}

/// `guest/pathgrid.c` (shlwapi のパスの関数の A の格子) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn pathgrid_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("pathgrid"), Ok(()));
}

/// `guest/strgrid.c` (部分文字列を探す関数の A の格子) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn strgrid_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("strgrid"), Ok(()));
}

/// `guest/pathjoin.c` (shlwapi のパスをつなぐ関数の A の格子) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn pathjoin_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("pathjoin"), Ok(()));
}

/// `guest/pathpfx.c` (パスをつなぐ関数の A の接頭辞の行) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn pathpfx_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("pathpfx"), Ok(()));
}

/// `guest/filetitle.c` (道筋の見せる名前) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn filetitle_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("filetitle"), Ok(()));
}

/// `guest/pathwarm.c` (パスの A の関数の初めの呼び出し) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn pathwarm_matches_japanese_windows() {
    assert_eq!(restarting_matches_japanese_windows("pathwarm"), Ok(()));
}

/// `guest/shlmisc.c` (shlwapi の小さい関数) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn shlmisc_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("shlmisc"), Ok(()));
}

/// `guest/urlchars.c` (URL の関数の A の文字の格子) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn urlchars_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("urlchars"), Ok(()));
}

/// `guest/urlgrid.c` (URL の関数の A の格子) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn urlgrid_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("urlgrid"), Ok(()));
}

/// `guest/strgridw.c` (部分文字列を探す関数の W の格子) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn strgridw_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("strgridw"), Ok(()));
}

/// `guest/strfirsta.c` (shlwapi の初めての準備、StrStrA が初め) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn strfirsta_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("strfirsta"), Ok(()));
}

/// `guest/strfirste.c` (shlwapi の初めての準備、空の探す側の StrStrIA が初め) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn strfirste_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("strfirste"), Ok(()));
}

/// `guest/strfirsti.c` (shlwapi の初めての準備、StrStrIA が初め) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn strfirsti_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("strfirsti"), Ok(()));
}

/// `guest/strfirstl.c` (shlwapi の初めての準備、終わりが初めを指す StrRStrIA が初め) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn strfirstl_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("strfirstl"), Ok(()));
}

/// `guest/strfirstm.c` (shlwapi の初めての準備、初めの字の無い StrStrW が初め) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn strfirstm_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("strfirstm"), Ok(()));
}

/// `guest/strfirstp.c` (shlwapi の初めての準備、PathRemoveFileSpecA が初め) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn strfirstp_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("strfirstp"), Ok(()));
}

/// `guest/strfirstr.c` (shlwapi の初めての準備、StrRStrIA が初め) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn strfirstr_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("strfirstr"), Ok(()));
}

/// `guest/strfirsts.c` (shlwapi の初めての準備、続きの字の違う StrStrA が初め) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn strfirsts_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("strfirsts"), Ok(()));
}

/// `guest/strfirstt.c` (shlwapi の初めての準備、続きの字も同じ StrStrA が初め) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn strfirstt_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("strfirstt"), Ok(()));
}

/// `guest/strfirstv.c` (shlwapi の初めての準備、PathRemoveFileSpecW が初め) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn strfirstv_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("strfirstv"), Ok(()));
}

/// `guest/strfirstw.c` (shlwapi の初めての準備、StrStrW が初め) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn strfirstw_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("strfirstw"), Ok(()));
}

/// `guest/strfirstx.c` (shlwapi の初めての準備、空の文字列と空の探す側が初め) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn strfirstx_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("strfirstx"), Ok(()));
}

/// `guest/charupper.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn charupper_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("charupper"), Ok(()));
}

/// `guest/exename.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn exename_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("exename"), Ok(()));
}

/// `guest/expandenv.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn expandenv_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("expandenv"), Ok(()));
}

/// `guest/loadstr.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn loadstr_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("loadstr"), Ok(()));
}

/// `guest/mbcs.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn mbcs_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("mbcs"), Ok(()));
}

/// `guest/nls.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn nls_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("nls"), Ok(()));
}

/// `guest/oemchar.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn oemchar_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("oemchar"), Ok(()));
}

/// `guest/printfset.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn printfset_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("printfset"), Ok(()));
}

/// `guest/sortkeyja.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn sortkeyja_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("sortkeyja"), Ok(()));
}

/// `guest/uilang.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn uilang_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("uilang"), Ok(()));
}

/// `guest/qlieconf.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn qlieconf_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("qlieconf"), Ok(()));
}

/// `guest/outlinetm.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn outlinetm_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("outlinetm"), Ok(()));
}

/// `guest/enumfonts.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn enumfonts_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("enumfonts"), Ok(()));
}

/// `guest/childnest.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn childnest_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("childnest"), Ok(()));
}

/// `guest/dlgfocus.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dlgfocus_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dlgfocus"), Ok(()));
}

/// `guest/dlgheld.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dlgheld_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dlgheld"), Ok(()));
}

/// `guest/hidfocus.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn hidfocus_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("hidfocus"), Ok(()));
}

/// かつて落ちた振る舞いでも、そのゲストは Windows 実機と同じ。
#[test]
fn earlier_failing_behaviors_match_windows() {
    for regression in &REGRESSIONS {
        let behavior = regression.behavior();
        let mut matched = 0;
        for (index, guest) in sake_testkit::GUESTS.iter().enumerate() {
            if guest.golden.is_some() && guest.name.starts_with(regression.guest) {
                assert_eq!(matches_windows(index, behavior), Ok(()), "{}", guest.name);
                matched += 1;
            }
        }
        assert!(matched > 0, "{} という golden のゲストが無い", regression.guest);
    }
}

/// ゲストごとの試験のモジュール。振る舞いの性質試験は、guest/guests.toml の behaviors の通りに作る。
#[cfg(test)]
macro_rules! scenarios {
    ($($name:ident $index:literal $behaviors:ident)*) => {
        $(scenarios!(@guest $name $index $behaviors);)*
    };
    (@guest $name:ident $index:literal any) => { scenarios!(@property $name $index |behavior| behavior); };
    (@guest $name:ident $index:literal paced) => {
        scenarios!(@property $name $index |behavior| sake_host_fake::Behavior { step_cost: sake_host_fake::Behavior::default().step_cost, ..behavior });
    };
    (@property $name:ident $index:literal |$given:ident| $used:expr) => {
        mod $name {
            #[test]
            fn the_default_host_matches_windows() {
                assert_eq!(super::listed::short_enough(super::steps_matching_windows($index, sake_host_fake::Behavior::default())), Ok(()));
            }

            /// どの振る舞いのホストでも、標準出力と終了コードは同じ。
            #[test]
            fn any_working_host_matches_windows() {
                super::listed::any_working_host_matches_windows($index, |$given| $used);
            }
        }
    };
    (@guest $name:ident $index:literal none) => {
        mod $name {
            #[test]
            fn the_default_host_matches_windows() {
                assert_eq!(super::matches_windows($index, sake_host_fake::Behavior::default()), Ok(()));
            }
        }
    };
}

#[cfg(test)]
sake_testkit::each_golden_guest!(scenarios);
