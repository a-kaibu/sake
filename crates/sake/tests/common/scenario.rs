//! 縦断シナリオのゲストを偽のホストで動かし、Windows 実機の出力と比べる (tls.rs・critsec.rs・dll.rs が使う)。
//! 既定の ANSI コードページは CI の Windows 実機と同じ 1252 にする。日本語版 Windows 実機で測った出力
//! (guest/*.ja-golden、[`JapaneseGolden`]) とは 932 で比べる。

use sake::end::{Detail, End};
use sake_host_fake::{Behavior, FakeHost};
use sake::run::{CodePage, OpenGl, PopupMenus, FontList, Options, Program};
use sake_testkit::JapaneseGolden;

#[path = "reloading.rs"]
mod reloading;

/// 比べる実機の出力と、そのときの既定の ANSI コードページ。CI の Windows 実機の出力 (`&[u8]`) は 1252、
/// 日本語版 Windows 実機の出力 ([`JapaneseGolden`]) は 932 で比べる。
pub trait Measured {
    /// 出力のバイトとコードページ。
    fn measured(&self) -> (&[u8], CodePage);

    /// ポップアップメニューを開くか。
    fn popup_menus(&self) -> PopupMenus {
        PopupMenus::Unsupported
    }

    /// ゲストから見える OpenGL の版。
    fn opengl(&self) -> OpenGl {
        OpenGl::Generic
    }

    /// 出力 `got` が実機の出力 `want` と同じと見るか。
    fn agrees(&self, got: &str, want: &str) -> bool {
        got == want
    }
}

impl Measured for &[u8] {
    fn measured(&self) -> (&[u8], CodePage) {
        (self, CodePage::Western)
    }
}

/// 出力のバイトとコードページと、ポップアップメニューを開くか。
impl Measured for (&[u8], CodePage, PopupMenus) {
    fn measured(&self) -> (&[u8], CodePage) {
        (self.0, self.1)
    }

    fn popup_menus(&self) -> PopupMenus {
        self.2
    }
}

/// 出力のバイトとコードページと、ゲストから見える OpenGL の版 (guests.toml の compat のゲストは Driver)。
impl Measured for (&[u8], CodePage, OpenGl) {
    fn measured(&self) -> (&[u8], CodePage) {
        (self.0, self.1)
    }

    fn opengl(&self) -> OpenGl {
        self.2
    }
}

impl Measured for (&[u8], CodePage) {
    fn measured(&self) -> (&[u8], CodePage) {
        *self
    }
}

impl Measured for JapaneseGolden {
    fn measured(&self) -> (&[u8], CodePage) {
        (self.0, CodePage::Japanese)
    }
}

/// `program` の終わり方が終了コード `exit`、標準出力が `golden` で、資源と標準エラーが残らない。
pub fn matches_windows<'p>(program: impl Into<Program<'p>>, golden: impl Measured, exit: u32, behavior: Behavior) -> Result<(), String> {
    matches_windows_with_stderr(program, golden, b"", exit, behavior)
}

/// `program` の終わり方が終了コード `exit` (例外で終わるなら、その番号が `exit`)、標準出力が `golden`、標準エラーが `stderr` で、資源が残らない。
pub fn matches_windows_with_stderr<'p>(program: impl Into<Program<'p>>, golden: impl Measured, stderr: &[u8], exit: u32, behavior: Behavior) -> Result<(), String> {
    matches_windows_with_files(program, golden, stderr, exit, behavior, &[])
}

/// [`matches_windows_with_stderr`] を、記憶域に初めからファイル `files` (道筋と中身) を置いて確かめる (Windows 実機の実行ファイルの
/// ディレクトリには実行ファイルがある)。
pub fn matches_windows_with_files<'p>(program: impl Into<Program<'p>>, golden: impl Measured, stderr: &[u8], exit: u32, behavior: Behavior, files: &[(&str, &[u8])]) -> Result<(), String> {
    steps_matching_windows(program, golden, stderr, exit, behavior, files).map(|_steps| ())
}

/// [`matches_windows_with_files`] を確かめ、ゲストの命令の数を返す。書体の一覧は、測った Windows 実機のもの全て ([`FontList::Measured`])。
pub fn steps_matching_windows<'p>(program: impl Into<Program<'p>>, golden: impl Measured, stderr: &[u8], exit: u32, behavior: Behavior, files: &[(&str, &[u8])]) -> Result<u64, String> {
    let measured = golden;
    let (golden, code_page) = measured.measured();
    let mut host = FakeHost::new(behavior);
    for (path, contents) in files {
        host.add_file(path, contents);
    }
    let (outcome, host) = reloading::run(host, program.into().listing(FontList::Measured), Options { code_page, popup_menus: measured.popup_menus(), opengl: measured.opengl(), ..Options::default() })?;
    // 処理されなかった例外で終わるゲストは、終了コードがその例外の番号 (アクセス違反だけが触れた所を持つ)。
    let ended = if let End::Exited { code, exception } = outcome.end {
        code == exit && exception.is_none_or(|exception| exception.code == exit && (matches!(exception.detail, Detail::Access(_)) == (exit == 0xC000_0005)))
    } else {
        false
    };
    if !ended {
        return Err(format!("終わり方 {:?}", outcome.end));
    }
    let (got, want) = (String::from_utf8_lossy(host.stdout()), String::from_utf8_lossy(golden));
    // 字にして同じでも、字でないバイト (ANSI の文字) が違うことがある。
    if !measured.agrees(&got, &want) || (got == want && host.stdout() != golden) {
        return Err(format!("標準出力が違う:\n{got}"));
    }
    if host.stderr() != stderr {
        return Err(format!("標準エラーが違う:\n{}", String::from_utf8_lossy(host.stderr())));
    }
    if host.open_files() != 0 {
        return Err("資源が残った".to_owned());
    }
    Ok(outcome.steps)
}
