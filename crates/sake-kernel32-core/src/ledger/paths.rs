//! 表の DLL の、Windows が覚えているパス (GetModuleFileNameA が書くもの) の規則 (guest/loadexw.golden)。

use super::together;
use crate::error::WinError;

/// Windows が覚えている kernelbase.dll のパス (大文字の綴り、guest/loadexw.golden の start.kernelbase.dll)。
pub const KERNELBASE_PATH: &str = r"C:\Windows\System32\KERNELBASE.dll";

/// Windows のどのプロセスにも初めから読み込まれている DLL (ntdll・kernel32・kernelbase) と、Windows が覚えているその
/// パス (guest/loadexw.golden の start.*)。
pub const RESIDENT: [(&str, &str); 3] = [
    ("kernel32", r"C:\Windows\System32\KERNEL32.DLL"),
    ("kernelbase", KERNELBASE_PATH),
    ("ntdll", r"C:\Windows\SYSTEM32\ntdll.dll"),
];

/// API の集まりの名前から初めて読み込んだ DLL の、Windows が覚えているパス (guest/loadexw.golden)。
pub const APISET_PATHS: [(&str, &str); 3] = [
    ("advapi32", r"C:\Windows\System32\advapi32.dll"),
    ("combase", r"C:\Windows\System32\combase.dll"),
    ("kernel.appcore", r"C:\Windows\SYSTEM32\kernel.appcore.dll"),
];

/// 一度読み込むと FreeLibrary でも放さない DLL と、それが一緒に読み込む DLL とそのパス (guest/loadexw.golden の
/// end.user32.dll・end.gdi32.dll・end.imm32.dll)。
pub const KEPT: [(&str, &str, &str); 2] = [
    ("user32", "gdi32", r"C:\Windows\System32\GDI32.dll"),
    ("user32", "imm32", r"C:\Windows\System32\IMM32.DLL"),
];

/// dbghelp を import した実行ファイルで、dbghelp と一緒に読み込まれる DLL のうち他の表に無いもののパス (guest/dbgmods.golden)。
pub const BROUGHT_PATHS: [(&str, &str); 1] = [("oleaut32", r"C:\Windows\System32\OLEAUT32.dll")];

/// import に `spelled` と書いた DLL の、Windows が覚えているパス (guest/dbgmods.golden)。測った綴りでなければ `None`。
///
/// # 契約
/// - 後: 測った綴りならそのパス、他は `None` @test(sake::guests dbgmods::the_default_host_matches_windows)
#[must_use]
pub(super) fn imported(spelled: &str) -> Option<&'static str> {
    match spelled {
        "dbghelp.dll" => Some(r"C:\Windows\SYSTEM32\dbghelp.dll"),
        _ => None,
    }
}

/// DLL `stem` のファイルを Windows が覚えるパスのうち、測ったもの。
///
/// # 契約
/// - 拒む: どの表にも無ければ `None`
/// - 後: [`RESIDENT`]・[`APISET_PATHS`]・[`BROUGHT_PATHS`]・[`KEPT`]・[`together::TOGETHER`] のその名前のパス @test(sake::guests toolmod::the_default_host_matches_windows)
#[must_use]
pub(super) fn measured(stem: &str) -> Option<&'static str> {
    for &(name, path) in RESIDENT.iter().chain(&APISET_PATHS).chain(&BROUGHT_PATHS) {
        if name == stem {
            return Some(path);
        }
    }
    for set in &together::TOGETHER {
        for &(name, path) in set.companions {
            if name == stem {
                return Some(path);
            }
        }
        for &(name, path) in set.stays {
            if name == stem {
                return Some(path);
            }
        }
    }
    for &(_, name, path) in &KEPT {
        if name == stem {
            return Some(path);
        }
    }
    None
}

/// 関数を一つも作らず、読み込みと export の名前 (guest/exports*.golden) だけを作る DLL。
///
/// `GetProcAddress` は在る名前に
/// 呼ばれたら止まる入口を返す (guest/loaddmo.golden)。体験版 47d8 は起動で d3dx9_43.dll から D3DXCreateEffect を引き、効果を使う設定のときだけ
/// 呼ぶ (guest/loaddx43.golden・exportsdx43.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NamedDll {
    /// DLL の名前 (".dll" を外した小文字)。
    pub name: &'static str,
    /// 全て放したときの最後のエラー (`None` は変えない)。
    pub released: Option<WinError>,
}

/// 名前だけの DLL ([`NamedDll`]) の全て。最後のエラーは終わりの関数が残すもの (guest/loaddmo.golden の最後の
/// free、guest/loaddx43.golden の free)。読み込んだときの最後のエラーは [`super::left`] が持つ。
pub const NAMED_DLLS: [NamedDll; 4] = [
    NamedDll { name: "d3dx9_43", released: None },
    NamedDll { name: "ksproxy.ax", released: Some(WinError::INVALID_HANDLE) },
    NamedDll { name: "ksuser", released: None },
    NamedDll { name: "olepro32", released: None },
];

/// 名前だけの DLL `stem`。
///
/// # 契約
/// - 拒む: 上に無い名前なら `None`
/// - 後: [`NAMED_DLLS`] の同じ名前の行、無ければ `None` @test(sake::guests loaddmo::the_default_host_matches_windows)
#[must_use]
pub fn named_dll(stem: &str) -> Option<&'static NamedDll> {
    NAMED_DLLS.iter().find(|dll| dll.name == stem)
}

/// DLL `stem` を読み込むと user32 と gdi32 も読み込まれるか: gdi32 を import する d3dx9 の版 (guest/loaddx43.golden・loaddx35.golden の user32・gdi32) と x3daudio1_7 (guest/loadaudio.golden の modules)。
///
/// # 契約
/// - 後: d3dx9_35 と d3dx9_43 と x3daudio1_7 なら真 @test(sake::guests loadaudio::the_default_host_matches_windows) @test(sake::guests loaddx43::the_default_host_matches_windows) @test(sake::guests loaddx35::the_default_host_matches_windows)
#[must_use]
pub(super) fn brings_user32(stem: &str) -> bool {
    matches!(stem, "d3dx9_35" | "d3dx9_43" | "x3daudio1_7")
}

/// DLL の名前 `stem` が、どのプロセスにも初めから読み込まれている DLL か。
///
/// # 契約
/// - 後: [`RESIDENT`] の DLL なら真 @test(sake::guests loadexw::the_default_host_matches_windows)
#[must_use]
pub(super) fn resident(stem: &str) -> bool {
    for (resident, _) in RESIDENT {
        if resident == stem {
            return true;
        }
    }
    false
}

/// DLL の名前 `stem` が、一緒に読み込まれる DLL を測った組 ([`RESIDENT`] と [`KEPT`]) のものか。
///
/// # 契約
/// - 後: [`RESIDENT`] の DLL か、[`KEPT`] の DLL か一緒に読み込む DLL なら真 @test(sake::guests loadexw::the_default_host_matches_windows)
#[must_use]
pub(super) fn measured_stem(stem: &str) -> bool {
    if resident(stem) {
        return true;
    }
    for (kept, companion, _) in KEPT {
        if kept == stem || companion == stem {
            return true;
        }
    }
    false
}
