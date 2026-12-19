//! Linux の x86-64 では、この crate の実行ファイルを位置に依存する形 (non-PIE) で link する。
//!
//! PIE の実行ファイルは起動のたびに動的リンカが関数の表などの絶対番地を全て直す (R_X86_64_RELATIVE、
//! sake-bench で約 2.4 万個、約 31 万命令。wasmi の simd 機能だけで約 4 千個)。non-PIE なら link のときに番地が
//! 決まり、起動の直しが無い。コードは PIC のまま (`-no-pie` は実行ファイルの link だけに付く) なので、proc-macro
//! などの共有ライブラリはそのまま作れる (`-C relocation-model=static` を全体に掛けると proc-macro が link できない)。
//! wasm32 (sake-node) と他の OS は変えない。

/// 対象 (`os`・`arch` は cargo の CARGO_CFG_TARGET_OS・CARGO_CFG_TARGET_ARCH) で cargo に伝える行。
///
/// # 契約
/// - 後: Linux の x86-64 なら実行ファイルの link だけに `-no-pie` を足す行 (`rustc-link-arg-bins`)。他の対象では `None`
#[must_use]
pub fn link_line(os: &str, arch: &str) -> Option<&'static str> {
    (os == "linux" && arch == "x86_64").then_some("cargo::rustc-link-arg-bins=-no-pie")
}

/// 対象が Linux の x86-64 なら、実行ファイルの link に `-no-pie` を足すよう cargo に伝える。
///
/// # 契約
/// - 前: build script の中 (cargo が CARGO_CFG_* を渡す)
/// - 後: [`link_line`] の行があれば出す
pub fn link_without_pie() {
    let target = |key: &str| std::env::var(key).unwrap_or_default();
    if let Some(line) = link_line(&target("CARGO_CFG_TARGET_OS"), &target("CARGO_CFG_TARGET_ARCH")) {
        println!("{line}");
    }
}
