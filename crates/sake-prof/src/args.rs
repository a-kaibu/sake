//! 実行ファイルの引数の読み取り。

/// このプロセスの引数 (実行ファイルの名前の後)。
///
/// `std::env::args` は UTF-8 でない引数 (CP932 の名前の実行ファイルなど) で panic する (clippy.toml の disallowed-methods)。
///
/// # 契約
/// - 拒む: UTF-8 でない引数があれば、最初のもの
/// - 後: 渡された順の引数
pub fn utf8() -> Result<Vec<String>, std::ffi::OsString> {
    std::env::args_os().skip(1).map(std::ffi::OsString::into_string).collect()
}
