//! 縦断シナリオ: golden のある全てのゲスト (guest/guests.toml の `golden = true`)。
//! 偽のホストの様々な振る舞いの下で、標準出力・標準エラー・終了コードが Windows 実機
//! (guest/<名前>.golden と guest/<名前>.stderr) と同じで、資源が残らない。
//! ゲストごとの試験は guest/guests.toml から作る (ゲストを足すときにこのファイルは変えない)。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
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
use self::listed::{matches_japanese_windows, matches_windows, restarting_matches_japanese_windows, steps_matching_windows, with_machine_fonts};
#[cfg(test)]
use self::regressions::REGRESSIONS;

/// 日本語版 Windows 実機の出力のあるゲストは、どれも下の試験のどれかで比べる (このファイルに呼び出しがあるかを見る。名前の並びを別に持たない)。
#[test]
fn every_japanese_golden_has_a_test() {
    for (name, _) in sake_testkit::JAPANESE_GOLDENS {
        let compared = format!("matches_japanese_windows(\"{name}\")");
        assert!(include_str!("guests.rs").contains(&compared), "{name} の ja-golden を比べる試験が無い");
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

/// 測った一覧の全てを出すと決めない機械では、GDI+ の機械の集まりが並べる族は、受け取ったフォントのファイルに面の有る族だけで、測った行のまま同じ順に並ぶこと。
#[test]
fn the_supplied_fonts_are_the_installed_families() {
    let guest = sake_testkit::GUESTS.iter().find(|guest| guest.name == "gdiplist").unwrap();
    let golden = include_str!("../../../guest/gdiplist.ja-golden");
    let listed = |text: &str| text.lines().filter(|line| line.starts_with("family ")).map(str::to_owned).collect::<Vec<_>>();
    let families = ["Meiryo", "Meiryo UI", "MS Gothic", "MS PGothic", "MS UI Gothic"].map(|name| name.bytes().fold(String::from("family "), |line, byte| format!("{line}00{byte:02x}")) + " ");
    let shown = with_machine_fonts(|fonts| {
        let mut host = sake_host_fake::FakeHost::new(sake_host_fake::Behavior::default());
        host.run(sake::run::Program::exe(guest.exe).with_fonts(fonts), sake::run::Options { code_page: sake::run::CodePage::Japanese, ..sake::run::Options::default() });
        Ok(listed(&String::from_utf8_lossy(host.stdout())))
    });
    let expected: Vec<String> = listed(golden).into_iter().filter(|line| families.iter().any(|family| line.starts_with(family))).collect();
    assert_eq!(expected.len(), 5);
    assert_eq!(shown, Ok(expected));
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
        let behavior = sake_host_fake::Behavior {
            latency: kome::Duration::from_nanos(regression.latency),
            timing: regression.timing,
            chunk: None,
            fail: None,
            cancel: regression.cancel,
            duplicate: regression.duplicate,
            step_cost: kome::Duration::from_nanos(regression.step_cost),
            halt_after: None,
            wall: sake::host::WallClock { utc: regression.utc, bias: regression.bias },
        };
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

/// 一覧の `index` 番目のゲストが、無作為な 8 通りの振る舞いを `fit` で合わせたホストで実機と同じに動く (性質試験の仕掛けはゲストの数だけ作らず、ここで一度だけ作る)。
#[cfg(test)]
fn any_working_host_matches_windows(index: usize, fit: fn(sake_host_fake::Behavior) -> sake_host_fake::Behavior) {
    use proptest::prelude::*;
    proptest!(ProptestConfig { cases: 8, ..ProptestConfig::default() }, |(behavior in behaviors::behaviors())| {
        prop_assert_eq!(matches_windows(index, fit(behavior)), Ok(()));
    });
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
                super::any_working_host_matches_windows($index, |$given| $used);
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
