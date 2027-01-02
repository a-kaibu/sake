//! 測った組の表。

use super::{ClassDll, MeasuredSet};

/// riched20 と riched32 のどちらの後にも、どの測った組でも読み込まれていた DLL (二つを除く)。
const RICH_LOADS: [&str; 15] = [
    "advapi32", "gdi32", "gdi32full", "imm32", "kernel32", "kernelbase", "msls31", "msvcp_win", "ntdll", "rpcrt4",
    "sechost", "ucrtbase", "user32", "usp10", "win32u",
];

/// 体験版 c02c の import の組で、riched20 と riched32 の後に [`RICH_LOADS`] の他に読み込まれていた DLL (guest/richwiz.golden)。
const WIZARD_EXTRA: [&str; 11] = ["combase", "comctl32", "comdlg32", "mpr", "ole32", "oleaut32", "shcore", "shell32", "shlwapi", "uxtheme", "version"];

/// クラスだけを作る DLL。
///
/// riched20 は RichEdit20A を、riched32 は RichEdit 1.0 のクラス (RICHEDIT) を登録し、riched32 は riched20 も
/// 読み込む。guest/richedit.golden (kernel32・user32・gdi32 を import) と guest/richctl.golden (体験版 206195984562 と同じ advapi32・
/// kernel32・comctl32・comdlg32・gdi32・shell32・user32・ole32 を import。コモンコントロール版 6 の manifest を付けても同じ) の known、
/// guest/richwiz.golden (体験版 c02c と同じ import と読み込みの順と manifest) の riched20 と riched32。
pub const CLASS_DLLS: [ClassDll; 2] = [
    ClassDll {
        name: "riched20",
        loads: &[&RICH_LOADS],
        runtimes: &["msvcrt"],
        sets: &[MeasuredSet {
            guest: "richbare",
            line: "riched20 ",
            imports: &[],
            extra: &[],
            absent: &["clbcatq", "combase", "comctl32", "comdlg32", "coml2", "difxapi", "gdiplus", "imagehlp", "msctf", "msftedit", "mpr", "normaliz", "nsi", "ole32", "oleaut32", "psapi", "riched32", "setupapi", "shcore", "shell32", "shlwapi", "uxtheme", "version", "wldap32", "wow64", "ws2_32"],
        }, MeasuredSet {
            guest: "richwiz",
            line: "riched20 ",
            imports: &["advapi32", "comctl32", "comdlg32", "mpr", "ole32", "oleaut32", "shell32", "uxtheme", "version"],
            extra: &WIZARD_EXTRA,
            absent: &[
                "clbcatq", "coml2", "difxapi", "gdiplus", "imagehlp", "msctf", "msftedit", "normaliz", "nsi", "psapi", "riched32",
                "setupapi", "wldap32", "wow64", "ws2_32",
            ],
        }],
    },
    ClassDll {
        name: "riched32",
        loads: &[&RICH_LOADS, &["riched20"]],
        runtimes: &["msvcrt"],
        sets: &[
            MeasuredSet {
                guest: "richedit",
                line: "known ",
                imports: &[],
                extra: &[],
                absent: &[
                    "clbcatq", "combase", "comctl32", "comdlg32", "coml2", "difxapi", "gdiplus", "imagehlp", "msctf", "msftedit", "normaliz",
                    "nsi", "ole32", "oleaut32", "psapi", "setupapi", "shcore", "shell32", "shlwapi", "uxtheme", "wldap32", "wow64", "ws2_32",
                ],
            },
            MeasuredSet {
                guest: "richctl",
                line: "known ",
                imports: &["advapi32", "comctl32", "comdlg32", "ole32", "shell32"],
                extra: &["combase", "comctl32", "comdlg32", "ole32", "shcore", "shell32", "shlwapi"],
                absent: &[
                    "clbcatq", "coml2", "difxapi", "gdiplus", "imagehlp", "msctf", "msftedit", "normaliz", "nsi", "oleaut32", "psapi",
                    "setupapi", "uxtheme", "wldap32", "wow64", "ws2_32",
                ],
            },
            MeasuredSet {
                guest: "richbare",
                line: "riched32 ",
                imports: &["advapi32", "gdi32full", "msls31", "msvcp_win", "riched20", "rpcrt4", "sechost", "ucrtbase", "usp10", "win32u"],
                extra: &[],
                absent: &["clbcatq", "combase", "comctl32", "comdlg32", "coml2", "difxapi", "gdiplus", "imagehlp", "msctf", "msftedit", "mpr", "normaliz", "nsi", "ole32", "oleaut32", "psapi", "setupapi", "shcore", "shell32", "shlwapi", "uxtheme", "version", "wldap32", "wow64", "ws2_32"],
            },
            MeasuredSet {
                guest: "richwiz",
                line: "riched32 ",
                imports: &[
                    "advapi32", "combase", "comctl32", "comdlg32", "gdi32full", "mpr", "msls31", "msvcp_win", "ole32", "oleaut32",
                    "riched20", "rpcrt4", "sechost", "shcore", "shell32", "shlwapi", "ucrtbase", "usp10", "uxtheme", "version", "win32u",
                ],
                extra: &WIZARD_EXTRA,
                absent: &[
                    "clbcatq", "coml2", "difxapi", "gdiplus", "imagehlp", "msctf", "msftedit", "normaliz", "nsi", "psapi", "setupapi",
                    "wldap32", "wow64", "ws2_32",
                ],
            },
        ],
    },
];
