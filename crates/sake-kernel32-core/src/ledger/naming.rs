//! 名前と、読み込んだ DLL の Windows が覚えるパスの綴り。

use super::paths::named_dll;

/// 表がある DLL のうち、名前で読み込んだとき、Windows が覚えるパスのディレクトリの綴りが SYSTEM32 のもの (KnownDLLs に無い DLL、
/// guest/loadusp.golden・loaddmo.golden・toolmod.golden)。
const SEARCHED: [&str; 10] = ["d2d1", "d3d11", "dwmapi", "dwrite", "msdmo", "msimg32", "usp10", "uxtheme", "version", "winmm"];

/// Common-Controls 6 の manifest の無いプロセスが読み込む comctl32 (版 5.82) のディレクトリ (guest/loadexw.golden の path)。
const COMMON_CONTROLS_5: &str = r"C:\Windows\WinSxS\x86_microsoft.windows.common-controls_6595b64144ccf1df_5.82.26100.32860_none_bd20e741783c2837\";

/// Common-Controls 6 の manifest のあるプロセスが読み込む comctl32 のディレクトリ (guest/loadcc6.golden の path)。
const COMMON_CONTROLS_6: &str = r"C:\Windows\WinSxS\x86_microsoft.windows.common-controls_6595b64144ccf1df_6.0.26100.33648_none_35e60434ef6a55df\";

/// 名前で読み込んだ DLL の、Windows が覚えているパス。
///
/// # 契約
/// - 後: System32 の下の、渡した綴りのままの名前。拡張子 (.) が無ければ ".DLL" を足す (guest/loadexw.golden の user32.DLL・advapi32.DLL)。
///   名前だけの DLL ([`NAMED_DLLS`]) と [`SEARCHED`] の DLL (KnownDLLs でない) のディレクトリは SYSTEM32 と綴る (guest/loaddmo.golden の path、guest/loadusp.golden)。comctl32 は manifest の求める版 (`version6`) の並びのディレクトリ (guest/loadcc6.golden) @test(sake::guests loadcc6::the_default_host_matches_windows) @test(the_loaded_paths_keep_the_measured_spelling)
#[must_use]
pub fn named_path(stem: &str, text: &str, version6: bool) -> String {
    let directory = if stem == "comctl32" && version6 {
        COMMON_CONTROLS_6
    } else if stem == "comctl32" {
        COMMON_CONTROLS_5
    } else if named_dll(stem).is_some() || SEARCHED.contains(&stem) {
        r"C:\Windows\SYSTEM32\"
    } else {
        r"C:\Windows\System32\"
    };
    let tail = if text.contains('.') { "" } else { ".DLL" };
    [directory, text, tail].concat()
}

/// `C:\Windows\system32\` の長さ。
const SYSTEM32_PREFIX: usize = 20;

/// `C:\Windows\system32\<名前>` の形 (区切りは `\` か `/`、大文字と小文字を区別しない) の名前の、最後の部分。
///
/// # 契約
/// - 拒む: その形でなければ `None`
/// - 後: [`system32_shaped`] が真なら前の 20 バイトを除いた残り @test(system32_names_split_like_the_trial)
#[must_use]
pub fn system32_file(text: &str) -> Option<&str> {
    if system32_shaped(text.as_bytes()) { text.get(SYSTEM32_PREFIX..) } else { None }
}

/// 名前のバイトが `C:\Windows\system32\<区切りの無い空でない名前>` の形か。
///
/// # 契約
/// - 後: 区切りで分けた部分が `C:`・`Windows`・`system32` (大文字と小文字を区別しない) と空でない一つの名前なら真 @test(system32_names_split_like_the_trial) @kani(system32_file_names)
#[must_use]
pub fn system32_shaped(bytes: &[u8]) -> bool {
    const PREFIX: &[u8; SYSTEM32_PREFIX] = b"c:\\windows\\system32\\";
    let (Some(head), Some(file)) = (bytes.get(..SYSTEM32_PREFIX), bytes.get(SYSTEM32_PREFIX..)) else { return false };
    let fixed = head.iter().zip(PREFIX).all(|(got, wanted)| match wanted {
        b'\\' => matches!(got, b'\\' | b'/'),
        _ => got.eq_ignore_ascii_case(wanted),
    });
    fixed && !file.is_empty() && !file.iter().any(|byte| matches!(byte, b'\\' | b'/'))
}

/// 区切りの `/` を `\` にした名前。
///
/// # 契約
/// - 後: 各 `/` を `\` にし、他の文字はそのままの名前 @test(paths_keep_the_given_spelling) @test(sake::guests loadfull::the_default_host_matches_windows)
#[must_use]
pub fn backslashed(text: &str) -> String {
    text.chars().map(|c| if c == '/' { '\\' } else { c }).collect()
}
