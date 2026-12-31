//! ファイルのシステムコールの照合。同じシステムコールの列を、この機械の Linux の tmpfs の空のディレクトリと、sake とで呼ぶ (guest/linux/calls.c)。
//! 行は i386 のシステムコールで書き、x86-64 の機械では i386 と x86-64 の両方で、Arm の機械では同じ意味の Arm64 の行にして呼ぶ ([`arm64`]・[`x86_64`])。Arm の Linux の答えは記録
//! (tests/files/arm64.txt) に持ち、どの機械でも sake の答えと比べる ([`record`])。

#![cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]

/// i386 の行を Arm64 の行にする。
#[cfg(test)]
mod arm64;
/// 照合の道具。
#[cfg(test)]
mod bench;
#[cfg(test)]
mod calls;
/// プログラムの入れ替えの照合。
#[cfg(test)]
mod exec;
/// 列挙の照合。
#[cfg(test)]
mod lists;
/// sake の上で動かす道具。
#[cfg(test)]
#[path = "../real/sake.rs"]
mod on_sake;
#[cfg(test)]
#[path = "../real/mod.rs"]
mod real;
/// Arm の Linux の答えの記録。
#[cfg(test)]
mod record;
/// 乱数の場面。
#[cfg(test)]
mod scenes;
/// 機械ごとに違う欄。
#[cfg(test)]
mod settle;

/// パイプ、長さの境目、sendfile。
#[cfg(test)]
mod transfers;
/// i386 の行を x86-64 の行にする。
#[cfg(test)]
mod x86_64;
