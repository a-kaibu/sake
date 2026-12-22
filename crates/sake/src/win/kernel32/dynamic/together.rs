//! 関数を作る DLL のうち、一緒に読み込まれる DLL の全てを Windows 実機で測ったもの (guest/dwmods.golden)。
//!
//! 一緒に読み込まれる DLL は数えずに、元の DLL が読み込まれている間は読み込まれているものとして答える。元の DLL を全て放せば、
//! 残るもの ([`Together::stays`]) の他は読み込まれていない。

use super::{TableModule, TableModules};
use crate::win::kernel32::Kernel32;

/// 一緒に読み込まれる DLL の全てを測った DLL。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Together {
    /// 元の DLL の名前 (".dll" を外した小文字)。
    pub(in crate::win) name: &'static str,
    /// 元の DLL が読み込まれている間だけ読み込まれている DLL と、Windows が覚えているそのパス。
    pub(in crate::win) companions: &'static [(&'static str, &'static str)],
    /// 元の DLL を放しても読み込まれたまま残る DLL と、Windows が覚えているそのパス。
    pub(in crate::win) stays: &'static [(&'static str, &'static str)],
}

/// 測った DLL (guest/dwmods.golden)。
pub(in crate::win) const TOGETHER: [Together; 1] = [Together {
    name: "dwrite",
    companions: &[
        ("msvcp_win", r"C:\Windows\System32\msvcp_win.dll"),
        ("rpcrt4", r"C:\Windows\System32\RPCRT4.dll"),
        ("ucrtbase", r"C:\Windows\System32\ucrtbase.dll"),
    ],
    stays: &[("bcryptprimitives", r"C:\Windows\System32\bcryptPrimitives.dll")],
}];

/// 表の DLL の状態が、import に書かれたか読み込んだままのものか。
///
/// # 契約
/// - 後: import に書かれたか読み込んだ数が 0 でなければ真 @test(companions_live_as_long_as_their_dll)
const fn held(module: &TableModule) -> bool {
    module.imported || module.loads != 0
}

/// `stem` を一緒に読み込んだ、読み込まれたままの測った DLL が覚えているそのパス。
///
/// # 契約
/// - 拒む: 読み込まれた測った DLL のどれも一緒に読み込んでいなければ `None`
/// - 後: 元の DLL が読み込まれている間は、その DLL のパス @test(companions_live_as_long_as_their_dll) @test(sake::guests dwmods::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&TableModules, &str) -> Option<&str>)]
pub(super) fn brought(modules: &TableModules, stem: &str) -> Option<&'static str> {
    for together in &TOGETHER {
        if !modules.get(together.name).is_some_and(held) {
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

/// 表の DLL `stem` が読み込まれているか (一緒に読み込まれた DLL を含む)。
///
/// # 契約
/// - 後: import に書かれたか、読み込んだ数が 0 でないか、読み込まれた DLL が一緒に読み込んだものなら真 @test(companions_live_as_long_as_their_dll)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&TableModules, &str) -> bool)]
pub(super) fn present(modules: &TableModules, stem: &str) -> bool {
    modules.get(stem).is_some_and(held) || brought(modules, stem).is_some()
}

/// `stem` を読み込むと残る DLL ([`Together::stays`]) を、放さないものにする。
///
/// # 契約
/// - 後: 測った DLL なら、残る DLL が放さない表の DLL になる。他の DLL なら何も変えない @test(companions_live_as_long_as_their_dll) @test(sake::guests dwmods::the_default_host_matches_windows)
/// - 変える: modules
pub(super) fn keep_stays(modules: &mut TableModules, stem: &str) {
    for together in &TOGETHER {
        if together.name != stem {
            continue;
        }
        for &(name, path) in together.stays {
            let module = modules.entry(name.to_owned()).or_default();
            if !held(module) {
                module.path = Some(path.to_owned());
            }
            module.imported = true;
        }
    }
}

/// 一緒に読み込まれる DLL を測ってある DLL の名前か: 測った元の DLL か、放しても残る DLL か、読み込まれた DLL が一緒に読み込んだもの。
///
/// # 契約
/// - 後: 上のとおりなら真 @test(companions_live_as_long_as_their_dll)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&TableModules, &str) -> bool)]
pub(super) fn measured(modules: &TableModules, stem: &str) -> bool {
    TOGETHER.iter().any(|together| together.name == stem || together.stays.iter().any(|&(name, _)| name == stem)) || brought(modules, stem).is_some()
}

impl Kernel32 {
    /// 表の DLL `stem` を import したか、読み込んだままか、読み込まれた DLL が一緒に読み込んだか。
    ///
    /// # 契約
    /// - 後: [`present`] の答え @test(sake::guests dwmods::the_default_host_matches_windows)
    pub(in crate::win) fn present(&self, stem: &str) -> bool {
        present(&self.table_modules, stem)
    }
}

#[cfg(test)]
mod tests {
    use super::{TOGETHER, TableModules, brought, keep_stays, measured, present};

    /// 一緒に読み込まれる DLL は元の DLL と同じ間だけ読み込まれ、残る DLL は放しても残る。
    #[test]
    fn companions_live_as_long_as_their_dll() {
        let mut modules = TableModules::default();
        assert!(!present(&modules, "rpcrt4") && !measured(&modules, "rpcrt4") && measured(&modules, "dwrite"));
        modules.entry("dwrite".to_owned()).or_default().loads = 1;
        keep_stays(&mut modules, "dwrite");
        assert!(present(&modules, "rpcrt4") && measured(&modules, "rpcrt4") && present(&modules, "bcryptprimitives"));
        assert!(!present(&modules, "user32") && brought(&modules, "user32").is_none());
        modules.entry("dwrite".to_owned()).or_default().loads = 0;
        assert!(!present(&modules, "rpcrt4") && present(&modules, "bcryptprimitives") && measured(&modules, "bcryptprimitives"));
    }

    /// 表は guest/dwmods.golden の行と同じ: 読み込んだ後に初めて読み込まれていた名前が一緒に読み込まれる DLL で、放した後も
    /// 読み込まれていた名前が残る DLL。
    #[test]
    fn the_table_matches_the_golden() {
        const GOLDEN: &str = include_str!("../../../../../../guest/dwmods.golden");
        let rows = |tag: &str| -> Vec<(&str, &str)> {
            let mut out = Vec::new();
            for line in GOLDEN.lines() {
                if let Some((name, path)) = line.strip_prefix(tag).and_then(|rest| rest.split_once(".dll=0x00000001 path=")) {
                    out.push((name, path));
                }
            }
            out.sort_unstable();
            out
        };
        let before = rows("before ");
        for together in &TOGETHER {
            let mut loaded: Vec<(&str, &str)> = together.companions.iter().chain(together.stays).chain(&before).copied().collect();
            loaded.sort_unstable();
            let mut freed: Vec<(&str, &str)> = together.stays.iter().chain(&before).copied().collect();
            freed.sort_unstable();
            assert_eq!((rows("loaded "), rows("factory "), rows("released ")), (loaded.clone(), loaded.clone(), loaded));
            assert_eq!(rows("freed "), freed);
        }
    }
}
