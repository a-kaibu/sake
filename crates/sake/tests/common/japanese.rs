//! 一覧のゲストを機械のフォントと既定の ANSI コードページ 932 で動かし、日本語版 Windows 実機の出力 (guest/<名前>.ja-golden) と比べる。

use sake_testkit::JapaneseGolden;

use crate::{machine_fonts, scenario};

/// 一覧の `index` 番目のゲストを、CI の Windows 実機と同じ実行ファイルの名前と機械のフォントと既定の ANSI コードページ 932 で動かし、日本語版
/// Windows 実機の標準出力 (guest/<名前>.ja-golden) と比べる。
pub fn plain(index: usize) -> Result<(), String> {
    japanese(index, |program, golden, guest| scenario::matches_windows(program, golden, guest.exit, sake_host_fake::Behavior::default()))
}

/// [`plain`] を、記憶域の根にも実行ファイルを置いて確かめる (自分を子として起こすゲスト)。
pub fn restarting(index: usize) -> Result<(), String> {
    japanese(index, |program, golden, guest| {
        scenario::matches_windows_with_files(program, golden, b"", guest.exit, sake_host_fake::Behavior::default(), &[(guest.file, guest.exe)])
    })
}

/// [`plain`] を、書体を割り当てて最後のエラーが 0 になった行のエラーを、変わらない値 (0x1234) に直した出力で確かめる。CI の Windows ではどの書体の
/// 初めてでも最後のエラーは変わらず、808 でも 7 行の他の書体の初めては変わらない (docs/measured/dwrite.md)。
pub fn cached(index: usize) -> Result<(), String> {
    japanese(index, |program, JapaneseGolden(measured), guest| {
        let (loaded, kept) = (" error=0 covered=", " error=4660 covered=");
        let text = str::from_utf8(measured).map_err(|error| error.to_string())?;
        if text.matches(loaded).count() != 7 {
            return Err("最後のエラーが 0 になった行の数".to_owned());
        }
        let golden = JapaneseGolden(text.replace(loaded, kept).into_bytes().leak());
        scenario::matches_windows(program, golden, guest.exit, sake_host_fake::Behavior::default())
    })
}

/// 一覧の `index` 番目のゲストのプログラムと日本語版 Windows 実機の出力を `compare` に渡す。
fn japanese(index: usize, compare: impl Fn(sake::run::Program<'_>, JapaneseGolden, &sake_testkit::Guest) -> Result<(), String>) -> Result<(), String> {
    let guest = sake_testkit::GUESTS.get(index).ok_or("一覧に無いゲスト")?;
    let golden = guest.japanese.ok_or("ja-golden が無い")?;
    let file = sake::run::ExeName::new(guest.file).ok_or("実行ファイルの名前")?;
    machine_fonts::with_machine_fonts(|fonts| compare(sake::run::Program::exe(guest.exe).named(file).with_fonts(fonts), golden, guest))
}
