//! OS の版 (kernel32 の `GetVersionExA`・`GetVersionExW`・`GetVersion`)。
//!
//! 互換の宣言 (manifest の supportedOS) の無い実行ファイルに Windows 8 以後の Windows が見せる版
//! 6.2.9200 (Windows 8) を返す (sake は実行ファイルの manifest を読まない。guest/version.golden)。


/// 実行ファイルの manifest によらない、Windows の本当の版 (ntdll の `RtlGetNtVersionNumbers`、guest/ntversion.golden):
/// 大の番号、小の番号、ビルドの番号。
pub(in crate::win) const NT_VERSION: [u32; 3] = [10, 0, 26100];
