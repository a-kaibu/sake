//! 縦断シナリオ: golden のある全てのゲスト (guest/guests.toml の `golden = true`)。
//! 偽のホストの様々な振る舞いの下で、標準出力・標準エラー・終了コードが Windows 実機
//! (guest/<名前>.golden と guest/<名前>.stderr) と同じで、資源が残らない。
//! ゲストごとの試験は guest/guests.toml から作る (ゲストを足すときにこのファイルは変えない)。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

/// 一覧の `index` 番目のゲストを `behavior` のホストで、CI の Windows 実機と同じ実行ファイルの名前と機械のフォント
/// (Windows 実機の C:\Windows\Fonts と同じファイル、[`sake_testkit::machine_fonts`]) で動かす。
#[cfg(test)]
fn matches_windows(index: usize, behavior: sake_host_fake::Behavior) -> Result<(), String> {
    steps_matching_windows(index, behavior).map(|_steps| ())
}

/// [`matches_windows`] を確かめ、ゲストの命令の数を返す。
#[cfg(test)]
fn steps_matching_windows(index: usize, behavior: sake_host_fake::Behavior) -> Result<u64, String> {
    let guest = sake_testkit::GUESTS.get(index).ok_or("一覧に無いゲスト")?;
    let golden = guest.golden.ok_or("golden が無い")?;
    let name = sake::run::ExeName::new(guest.file).ok_or("実行ファイルの名前")?;
    with_machine_fonts(|fonts| {
        let program = sake::run::Program::exe(guest.exe).named(name).with_fonts(fonts);
        // Windows 実機 (CI) と同じく、実行ファイルは記憶域の根 (sake の C:\) にある (guest/childproc.c は自分を子として起こす)。
        let beside = [(guest.file, guest.exe)];
        scenario::steps_matching_windows(program, golden, guest.stderr.unwrap_or_default(), guest.exit, behavior, &beside)
    })
}

/// 機械のフォント (Windows 実機の C:\Windows\Fonts と同じファイル、[`sake_testkit::machine_fonts`]) を渡して `run` を動かす。
#[cfg(test)]
fn with_machine_fonts<T>(run: impl FnOnce(&[sake::run::MachineFont<'_>]) -> Result<T, String>) -> Result<T, String> {
    let files = sake_testkit::machine_fonts()?;
    let fonts: Vec<sake::run::MachineFont<'_>> = files.iter().map(|(name, bytes)| sake::run::MachineFont { name, bytes }).collect();
    run(&fonts)
}

/// 一覧の `name` のゲストを、CI の Windows 実機と同じ実行ファイルの名前と機械のフォントと既定の ANSI コードページ 932 で動かし、日本語版
/// Windows 実機の標準出力 (guest/<名前>.ja-golden) と比べる。
#[cfg(test)]
fn matches_japanese_windows(name: &str) -> Result<(), String> {
    japanese(name, |program, golden, guest| scenario::matches_windows(program, golden, guest.exit, sake_host_fake::Behavior::default()))
}

/// [`matches_japanese_windows`] を、記憶域の根にも実行ファイルを置いて確かめる (自分を子として起こすゲスト)。
#[cfg(test)]
fn restarting_matches_japanese_windows(name: &str) -> Result<(), String> {
    japanese(name, |program, golden, guest| {
        scenario::matches_windows_with_files(program, golden, b"", guest.exit, sake_host_fake::Behavior::default(), &[(guest.file, guest.exe)])
    })
}

/// 一覧の `name` のゲストのプログラムと日本語版 Windows 実機の出力を `compare` に渡す。
#[cfg(test)]
fn japanese(name: &str, compare: impl Fn(sake::run::Program<'_>, sake_testkit::JapaneseGolden, &sake_testkit::Guest) -> Result<(), String>) -> Result<(), String> {
    let guest = sake_testkit::GUESTS.iter().find(|guest| guest.name == name).ok_or("一覧に無いゲスト")?;
    let (_, golden) = sake_testkit::JAPANESE_GOLDENS.iter().find(|(guest, _)| *guest == name).ok_or("ja-golden が無い")?;
    let file = sake::run::ExeName::new(guest.file).ok_or("実行ファイルの名前")?;
    with_machine_fonts(|fonts| compare(sake::run::Program::exe(guest.exe).named(file).with_fonts(fonts), *golden, guest))
}

/// 日本語版 Windows 実機の出力のあるゲストは、どれも下の試験のどれかで比べる (このファイルに呼び出しがあるかを見る。名前の並びを別に持たない)。
#[test]
fn every_japanese_golden_has_a_test() {
    for (name, _) in sake_testkit::JAPANESE_GOLDENS {
        let compared = format!("matches_japanese_windows(\"{name}\")");
        assert!(include_str!("guests.rs").contains(&compared), "{name} の ja-golden を比べる試験が無い");
    }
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

/// `guest/dsalloc.c` (DirectShow のメモリの割り当て役と、RenderFile の名前) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dsalloc_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dsalloc"), Ok(()));
}

/// `guest/dsgone.c` (描き手が外れるときの知らせと、フィルタグラフを解放するときに外す順) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dsgone_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dsgone"), Ok(()));
}

/// `guest/dsmovie.c` (自作の描き手で MPEG-1 の動画を流すフィルタグラフ) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dsmovie_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dsmovie"), Ok(()));
}

/// `guest/dspins.c` (動画の分け手と復号器のつなぎ口) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dspins_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dspins"), Ok(()));
}

/// `guest/dstimes.c` (動画の長さと絵の時刻) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dstimes_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dstimes"), Ok(()));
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

/// 振る舞いの性質試験がかつて落とした (縮めた) ホストの振る舞いと、そのときのゲスト (名前が `guest` で始まるゲスト)。
#[cfg(test)]
struct Regression {
    guest: &'static str,
    latency: u64,
    timing: Timing,
    cancel: CancelPolicy,
    duplicate: bool,
    step_cost: u64,
    utc: u64,
    bias: i32,
}

#[cfg(test)]
use sake_host_fake::{CancelPolicy, Timing};

/// かつて落ちた振る舞い (それぞれのゲストの試験の proptest-regressions から写した)。
#[cfg(test)]
const REGRESSIONS: [Regression; 17] = [
    Regression { guest: "capture", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 980, utc: 119_014_471_550_000_000, bias: 555 },
    Regression { guest: "devbitmap", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 481, utc: 137_631_895_040_000_000, bias: -750 },
    Regression { guest: "devcaps", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 2, utc: 134_394_349_750_000_000, bias: -480 },
    Regression { guest: "fontselect", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 2, utc: 133_520_187_700_000_000, bias: 150 },
    Regression { guest: "insertmenu", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Ignore, duplicate: false, step_cost: 3, utc: 132_117_315_690_000_000, bias: -390 },
    Regression { guest: "menustate", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 150, utc: 120_549_140_500_000_000, bias: -465 },
    Regression { guest: "monitors", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 210, utc: 129_095_282_420_000_000, bias: -615 },
    Regression { guest: "namedmutex", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Ignore, duplicate: false, step_cost: 3, utc: 120_765_553_050_000_000, bias: -825 },
    Regression { guest: "oncedraw", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 646, utc: 137_480_397_180_000_000, bias: 60 },
    Regression { guest: "onceinput", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 14, utc: 137_542_338_900_000_000, bias: 525 },
    Regression { guest: "oncemisc", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 7, utc: 122_628_930_380_000_000, bias: 375 },
    Regression { guest: "oncesetitem", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Ignore, duplicate: false, step_cost: 1, utc: 122_560_904_840_000_000, bias: -810 },
    Regression { guest: "sdlwindow", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Ignore, duplicate: false, step_cost: 222, utc: 122_931_428_690_000_000, bias: 510 },
    Regression { guest: "seh", latency: 28860, timing: Timing::Unannounced, cancel: CancelPolicy::Honor, duplicate: true, step_cost: 1997, utc: 119_027_870_630_000_000, bias: -165 },
    Regression { guest: "showframed", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Ignore, duplicate: false, step_cost: 30, utc: 134_035_073_820_000_000, bias: 45 },
    Regression { guest: "track", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 3, utc: 135_137_448_270_000_000, bias: 75 },
    Regression { guest: "wintext", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 0, utc: 136_438_678_440_000_000, bias: -255 },
];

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

/// 振る舞いの性質試験 (8 回動かす) を作るゲストの、一回の命令の数の上限。参照実行器は一命令に 0.2 マイクロ秒ほどかかり、
/// CI の混んだランナーではその数倍になる。1700 万命令のゲストは、試験の上限 (.config/nextest.toml の 30 秒) をときどき超えた。
#[cfg(test)]
const MOST_STEPS: u64 = 10_000_000;

/// 実機と同じに動いたゲストの命令の数 `ran` が、性質試験で繰り返せる数に収まる。超えるゲストは二つに分ける。
#[cfg(test)]
fn short_enough(ran: Result<u64, String>) -> Result<(), String> {
    match ran? {
        steps if steps <= MOST_STEPS => Ok(()),
        steps => Err(format!("{steps} 命令は性質試験で繰り返すには多い (上限 {MOST_STEPS})。確かめる範囲を減らさずにゲストを分ける")),
    }
}

/// 上限を一つ超えた数を拒み、上限と、実機と違ったという誤りはそのまま返す。
#[test]
fn a_guest_too_long_to_repeat_is_refused() {
    assert_eq!(short_enough(Ok(MOST_STEPS)), Ok(()));
    assert!(short_enough(Ok(MOST_STEPS + 1)).is_err());
    assert_eq!(short_enough(Err("違う".to_owned())), Err("違う".to_owned()));
}

/// 一覧の `index` 番目のゲストが、無作為な 8 通りの振る舞いのホストで実機と同じに動く (性質試験の仕掛けはゲストの数だけ作らず、ここで一度だけ作る)。
#[cfg(test)]
fn any_working_host_matches_windows(index: usize) {
    use proptest::prelude::*;
    proptest!(ProptestConfig { cases: 8, ..ProptestConfig::default() }, |(behavior in behaviors::behaviors())| {
        prop_assert_eq!(matches_windows(index, behavior), Ok(()));
    });
}

/// ゲストごとの試験のモジュール。振る舞いの性質試験は、guest/guests.toml で `behaviors = false` のゲストには作らない。
#[cfg(test)]
macro_rules! scenarios {
    ($($name:ident $index:literal $behaviors:ident)*) => {
        $(scenarios!(@guest $name $index $behaviors);)*
    };
    (@guest $name:ident $index:literal true) => {
        mod $name {
            #[test]
            fn the_default_host_matches_windows() {
                assert_eq!(super::short_enough(super::steps_matching_windows($index, sake_host_fake::Behavior::default())), Ok(()));
            }

            /// どの振る舞いのホストでも、標準出力と終了コードは同じ。
            #[test]
            fn any_working_host_matches_windows() {
                super::any_working_host_matches_windows($index);
            }
        }
    };
    (@guest $name:ident $index:literal false) => {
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
