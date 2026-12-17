//! sake の C のランタイムの DLL。互換層は、import の名前がこれらの DLL を指すとき、ここの中身を
//! ゲストのメモリに置いて読み込む (KnownDLLs と同じく、実行ファイルと同じ所の同じ名前の DLL より
//! 先に使う)。

/// msvcrt.dll (`guest/crt/msvcrt.c`)。
pub const MSVCRT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/msvcrt.dll"));

/// 読み込める DLL (ファイルの名前は小文字、拡張子つき)。
pub const RUNTIMES: [(&str, &[u8]); 1] = [("msvcrt.dll", MSVCRT)];

/// 組み込み DLL と共有できる export 名。実際に PE の export にある名前だけをローダが借りる。
pub const STATIC_EXPORT_NAMES: [(&str, &[&str]); 1] = [("msvcrt.dll", &["_read"])];
