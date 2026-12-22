//! sake の C のランタイムの DLL。互換層は、import の名前がこれらの DLL を指すとき、ここの中身を
//! ゲストのメモリに置いて読み込む (KnownDLLs と同じく、実行ファイルと同じ所の同じ名前の DLL より
//! 先に使う)。

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。sake-lint の flux-scope。
#[cfg(flux)]
extern crate flux_core;

/// msvcrt.dll (`guest/crt/msvcrt.c`)。
pub const MSVCRT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/msvcrt.dll"));

/// kernelbase.dll (`guest/crt/kernelbase.c`): ユーザーモードだけで済む kernel32 の関数。
pub const KERNELBASE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/kernelbase.dll"));

/// IE の WebBrowser の部品 (`guest/crt/sakeweb.c`)。ゲストが名前で読み込む DLL ではなく、ole32 の CoCreateInstance が
/// Shell.Explorer を作るときに読み込む。
pub const WEB_BROWSER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sakeweb.dll"));

/// 読み込める DLL (ファイルの名前は小文字、拡張子つき)。
pub const RUNTIMES: [(&str, &[u8]); 2] = [("msvcrt.dll", MSVCRT), ("kernelbase.dll", KERNELBASE)];

/// 組み込む DLL の全て (実行の記録が、同じ中身のビルドかを確かめる)。
///
/// build.rs がビルドする DLL の一覧から作るので、足した DLL が識別から漏れることは無い。
pub const EMBEDDED: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/embedded.rs"));

/// 組み込み DLL と共有できる export 名。実際に PE の export にある名前だけをローダが借りる。
pub const STATIC_EXPORT_NAMES: [(&str, &[&str]); 1] = [("msvcrt.dll", &["_read"])];
