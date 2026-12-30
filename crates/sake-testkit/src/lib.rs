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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JapaneseGolden(pub &'static [u8]);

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
    /// 日本語版 Windows 実機の標準出力 (guest/<name>.ja-golden)。
    pub japanese: Option<JapaneseGolden>,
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
