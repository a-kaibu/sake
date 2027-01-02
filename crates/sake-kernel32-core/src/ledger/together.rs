//! 関数を作る DLL のうち、一緒に読み込まれる DLL のパスと、放した後に残る DLL を Windows 実機で測ったもの (guest/dwmods.golden)。
//! 一緒に読み込まれる DLL の名前は [`super::closures`] の表と同じ。
//!
//! 一緒に読み込まれる DLL は数えずに、元の DLL が読み込まれている間は読み込まれているものとして答える。元の DLL を全て放せば、
//! 残るもの ([`Together::stays`]) の他は読み込まれていない。

use super::Ledger;

/// 一緒に読み込まれる DLL の全てを測った DLL。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Together {
    /// 元の DLL の名前 (".dll" を外した小文字)。
    pub name: &'static str,
    /// 元の DLL が読み込まれている間だけ読み込まれている DLL と、Windows が覚えているそのパス。
    pub companions: &'static [(&'static str, &'static str)],
    /// 元の DLL を放しても読み込まれたまま残る DLL と、Windows が覚えているそのパス。
    pub stays: &'static [(&'static str, &'static str)],
}

/// 測った DLL (guest/dwmods.golden)。
pub const TOGETHER: [Together; 1] = [Together {
    name: "dwrite",
    companions: &[
        ("msvcp_win", r"C:\Windows\System32\msvcp_win.dll"),
        ("rpcrt4", r"C:\Windows\System32\RPCRT4.dll"),
        ("ucrtbase", r"C:\Windows\System32\ucrtbase.dll"),
    ],
    stays: &[("bcryptprimitives", r"C:\Windows\System32\bcryptPrimitives.dll")],
}];

/// 一緒に読み込んだ DLL の組と、その組のどれも読み込まないと測った DLL (guest/loadsets.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadSet {
    /// 読み込んだ、測った組の DLL (".dll" を外した小文字)。
    pub loads: &'static [&'static str],
    /// 組を読み込んでも読み込まれていない DLL。
    pub absent: &'static [&'static str],
}

/// 測った組 (Notepad++ の import と、起動で名前で読み込む shcore と d2d1)。
pub const LOAD_SETS: [LoadSet; 1] = [LoadSet {
    loads: &[
        "advapi32", "bcrypt", "comctl32", "comdlg32", "crypt32", "d2d1", "dbghelp", "dwmapi", "dwrite", "msimg32", "ole32", "oleaut32", "sensapi", "shcore",
        "shell32", "shlwapi", "uxtheme", "version", "wininet", "wintrust",
    ],
    absent: &["d2d1", "dwrite", "d3d11", "dxgi"],
}];

/// 測っていない読み込んだ DLL `loaded` が全て測った組にあり、その組で `stem` が読み込まれていなかったか。組の一部を読み込んでも、
/// 組の全てで読み込まれない DLL は読み込まれない。
///
/// # 契約
/// - 後: 上のとおりなら真 @test(a_set_covers_its_subsets) @test(sake::guests loadsets::the_default_host_matches_windows)
#[must_use]
pub(super) fn absent_after(loaded: &[&str], stem: &str) -> bool {
    LOAD_SETS.iter().any(|set| set.absent.contains(&stem) && loaded.iter().all(|name| set.loads.contains(name)))
}

/// `stem` を一緒に読み込んだ、読み込まれたままの測った DLL が覚えているそのパス。
///
/// # 契約
/// - 拒む: 読み込まれた測った DLL のどれも一緒に読み込んでいなければ `None`
/// - 後: 元の DLL が読み込まれている間は、その DLL のパス @test(companions_live_as_long_as_their_dll) @test(sake::guests dwmods::the_default_host_matches_windows)
#[must_use]
pub(super) fn brought(ledger: &Ledger, stem: &str) -> Option<&'static str> {
    for together in &TOGETHER {
        if !ledger.loaded(together.name) {
            continue;
        }
        for &(name, path) in together.companions {
            if name == stem {
                return Some(path);
            }
        }
    }
    None
}

/// `stem` を読み込むと残る DLL ([`Together::stays`]) を、放さないものにする。
///
/// # 契約
/// - 後: 測った DLL なら、残る DLL が放さない表の DLL になる。他の DLL なら何も変えない @test(companions_live_as_long_as_their_dll) @test(sake::guests dwmods::the_default_host_matches_windows)
pub(super) fn keep_stays(ledger: &mut Ledger, stem: &str) {
    for together in &TOGETHER {
        if together.name != stem {
            continue;
        }
        for &(name, path) in together.stays {
            ledger.pin(name, Some(path));
        }
    }
}

/// 一緒に読み込まれる DLL を測ってある DLL の名前か: 測った元の DLL か、放しても残る DLL か、読み込まれた DLL が一緒に読み込んだもの。
///
/// # 契約
/// - 後: 上のとおりなら真 @test(companions_live_as_long_as_their_dll)
#[must_use]
pub(super) fn measured(ledger: &Ledger, stem: &str) -> bool {
    TOGETHER.iter().any(|together| together.name == stem || together.stays.iter().any(|&(name, _)| name == stem)) || brought(ledger, stem).is_some()
}

#[cfg(test)]
mod tests;
