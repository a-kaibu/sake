//! 縦断シナリオ: セットアップの画面の部品 (文字の行・メモ・一覧・テーマのボタン・リッチエディット) のゲストを偽のホストで動かし、
//! 日本語版 Windows 実機 (932、808 の PC) の出力 (guest/<名前>.ja-golden) と比べる。

#[cfg(test)]
#[path = "common/japanese.rs"]
mod japanese;

#[cfg(test)]
#[path = "common/machine_fonts.rs"]
mod machine_fonts;

#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
use self::japanese::matches_japanese_windows;

/// `guest/drawcalc.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn drawcalc_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("drawcalc"), Ok(()));
}

/// `guest/linkdraw.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn linkdraw_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("linkdraw"), Ok(()));
}

/// ホストが機械のフォントを渡していないときは、内部の障害でなく、測っていない形として止まる
/// (fuzz_targets/pe.rs が linkdraw の実行ファイルから見つけた)。
#[test]
fn linkdraw_without_the_linked_font_is_refused_by_name() {
    let guest = sake_testkit::GUESTS.iter().find(|guest| guest.name == "linkdraw").unwrap();
    let mut host = sake_host_fake::FakeHost::new(sake_host_fake::Behavior::default());
    let outcome = sake_windows::run(&mut host, guest.exe, sake::run::Options::default());
    let case = sake_gdi32::cases::Gdi32Case::LinkedFontGlyph.into();
    assert_eq!(outcome.end, sake::end::End::Unsupported(sake::end::Unsupported::Api { api: "DrawTextW", case }));
}

/// `guest/extfirst.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn extfirst_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("extfirst"), Ok(()));
}

/// `guest/wraptext.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn wraptext_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("wraptext"), Ok(()));
}

/// `guest/wizfont.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn wizfont_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("wizfont"), Ok(()));
}

/// `guest/wiztext.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn wiztext_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("wiztext"), Ok(()));
}

/// `guest/rtfja.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn rtfja_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("rtfja"), Ok(()));
}

/// `guest/rich20ja.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn rich20ja_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("rich20ja"), Ok(()));
}

/// `guest/wizpaint.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn wizpaint_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("wizpaint"), Ok(()));
}

/// `guest/wizcues.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn wizcues_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("wizcues"), Ok(()));
}

/// `guest/wiznext.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn wiznext_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("wiznext"), Ok(()));
}

/// `guest/wizlines.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn wizlines_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("wizlines"), Ok(()));
}

/// `guest/wizlong.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn wizlong_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("wizlong"), Ok(()));
}

/// `guest/wizedit.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn wizedit_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("wizedit"), Ok(()));
}

/// `guest/drawpanel.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn drawpanel_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("drawpanel"), Ok(()));
}

/// `guest/wizrich.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn wizrich_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("wizrich"), Ok(()));
}

/// `guest/wizja.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn wizja_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("wizja"), Ok(()));
}

/// 版 6 のテーマの、進み具合の棒の枠・塗り・流れる光の絵は、日本語版 Windows 808 の guest/themebar.ja-golden と同じ。
#[test]
fn themebar_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("themebar"), Ok(()));
}

/// 進み具合の棒を受け継いだウィンドウの作成・伸び方・流れる光は、日本語版 Windows 808 の guest/wizprog.ja-golden と同じ。
#[test]
fn wizprog_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("wizprog"), Ok(()));
}

/// 伸びる途中の進み具合の棒が、タイマーと PBM_SETPOS でその場で描き直すかは、日本語版 Windows 808 の guest/wizbeat.ja-golden と同じ。
#[test]
fn wizbeat_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("wizbeat"), Ok(()));
}

/// 進み具合の棒の範囲と状態の替え方と、いろいろな幅の塗りを光が明るくする絵は、日本語版 Windows 808 の guest/wizrange.ja-golden と同じ。
#[test]
fn wizrange_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("wizrange"), Ok(()));
}

/// 版 6 のテーマの、チェックの箱と丸いボタンの絵は、日本語版 Windows 808 の guest/themebtn.ja-golden と同じ。
#[test]
fn themebtn_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("themebtn"), Ok(()));
}

/// 自分で描く LISTBOX を受け継いだ見える一覧は、日本語版 Windows 808 の guest/wizlist.ja-golden と同じ。
#[test]
fn wizlist_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("wizlist"), Ok(()));
}

/// 複数行の EDIT を受け継いだ見えるメモは、日本語版 Windows 808 の guest/wizmemo.ja-golden と同じ。
#[test]
fn wizmemo_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("wizmemo"), Ok(()));
}

/// インストール中のページの、隠れたボタン・COMBOBOX・空の STATICは、日本語版 Windows 808 の guest/wizrun.ja-golden と同じ。
#[test]
fn wizrun_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("wizrun"), Ok(()));
}
