//! sake の C のランタイムの DLL。互換層は、import の名前がこれらの DLL を指すとき、ここの中身を
//! ゲストのメモリに置いて読み込む (KnownDLLs と同じく、実行ファイルと同じ所の同じ名前の DLL より
//! 先に使う)。

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。
#[cfg(flux)]
extern crate flux_core;

/// msvcrt.dll (`guest/crt/msvcrt.c`)。
pub const MSVCRT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/msvcrt.dll"));

/// kernelbase.dll (`guest/crt/kernelbase.c`): ユーザーモードだけで済む kernel32 の関数。
pub const KERNELBASE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/kernelbase.dll"));

/// IE の WebBrowser の部品 (`guest/crt/sakeweb.c`)。ゲストが名前で読み込む DLL ではなく、ole32 の CoCreateInstance が
/// Shell.Explorer を作るときに読み込む。
pub const WEB_BROWSER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sakeweb.dll"));

/// quartz.dll (`guest/crt/quartz.c`): DirectShow のフィルタグラフと標本の入れ物。
pub const QUARTZ: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/quartz.dll"));

/// x64 のプログラムに置く kernelbase.dll (`guest/crt/kernelbase64.def`)。[`KERNELBASE`] と同じ源から作る。
pub const KERNELBASE64: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/x64/kernelbase.dll"));

/// x64 のプログラムに置く msvcrt.dll。[`MSVCRT`] と同じ源から作る (x86 の例外の枠は持たない)。
pub const MSVCRT64: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/x64/msvcrt.dll"));

/// 読み込める DLL (ファイルの名前は小文字、拡張子つき)。
pub const RUNTIMES: [(&str, &[u8]); 3] = [("msvcrt.dll", MSVCRT), ("kernelbase.dll", KERNELBASE), ("quartz.dll", QUARTZ)];

/// 組み込んだ DLL の全て (x64 のものを含む)。記録の再生が、同じランタイムかをこの中身で見分ける。
pub const EMBEDDED: [(&str, &[u8]); 6] = [("x64/msvcrt.dll", MSVCRT64), ("msvcrt.dll", MSVCRT), ("kernelbase.dll", KERNELBASE), ("quartz.dll", QUARTZ), ("x64/kernelbase.dll", KERNELBASE64), ("sakeweb.dll", WEB_BROWSER)];
