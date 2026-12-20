//! 表の DLL の、Windows が覚えているパス (GetModuleFileNameA が書くもの) の規則 (guest/loadexw.golden)。

use crate::win::kernel32::Kernel32;

/// Windows のどのプロセスにも初めから読み込まれている DLL (ntdll・kernel32・kernelbase) と、Windows が覚えているその
/// パス (guest/loadexw.golden の start.*)。
pub(super) const RESIDENT: [(&str, &str); 3] = [
    ("kernel32", r"C:\Windows\System32\KERNEL32.DLL"),
    ("kernelbase", crate::win::modules::KERNELBASE_PATH),
    ("ntdll", r"C:\Windows\SYSTEM32\ntdll.dll"),
];

/// API の集まりの名前から初めて読み込んだ DLL の、Windows が覚えているパス (guest/loadexw.golden)。
pub(super) const APISET_PATHS: [(&str, &str); 3] = [
    ("advapi32", r"C:\Windows\System32\advapi32.dll"),
    ("combase", r"C:\Windows\System32\combase.dll"),
    ("kernel.appcore", r"C:\Windows\SYSTEM32\kernel.appcore.dll"),
];

/// 一度読み込むと FreeLibrary でも放さない DLL と、それが一緒に読み込む DLL とそのパス (guest/loadexw.golden の
/// end.user32.dll・end.gdi32.dll)。
pub(super) const KEPT: [(&str, &str, &str); 1] = [("user32", "gdi32", r"C:\Windows\System32\GDI32.dll")];

impl Kernel32 {
    /// 読み込んだ表の DLL が、他にどの DLL が一緒に読み込まれるかを測った組 ([`RESIDENT`] と [`KEPT`]) だけか。そのときは
    /// 読み込んでいない DLL は Windows でも無い (guest/loadexw.golden の start.*・end.*)。
    ///
    /// # 契約
    /// - 後: 読み込んだ表の DLL が全て [`RESIDENT`] か [`KEPT`] の DLL・一緒に読み込む DLL なら真 @test(sake::guests loadexw::the_default_host_matches_windows)
    pub(in crate::win) fn only_measured_loads(&self) -> bool {
        // sake の DLL (sake の C のランタイムが呼ぶ口) は Windows に無いので数えない。
        let sake = crate::win::api::Dll::Sake.name();
        for (stem, module) in &self.table_modules {
            let loaded = module.imported || module.loads != 0;
            if loaded && stem.as_str() != sake && !measured_stem(stem) {
                return false;
            }
        }
        true
    }

}

/// DLL の名前 `stem` が、一緒に読み込まれる DLL を測った組 ([`RESIDENT`] と [`KEPT`]) のものか。
///
/// # 契約
/// - 後: [`RESIDENT`] の DLL か、[`KEPT`] の DLL か一緒に読み込む DLL なら真 @test(sake::guests loadexw::the_default_host_matches_windows)
fn measured_stem(stem: &str) -> bool {
    for (resident, _) in RESIDENT {
        if resident == stem {
            return true;
        }
    }
    for (kept, companion, _) in KEPT {
        if kept == stem || companion == stem {
            return true;
        }
    }
    false
}

/// 名前で読み込んだ DLL の、Windows が覚えているパス。
///
/// # 契約
/// - 後: System32 の下の、渡した綴りのままの名前。拡張子 (.) が無ければ ".DLL" を足す (guest/loadexw.golden の user32.DLL・advapi32.DLL) @test(the_loaded_paths_keep_the_measured_spelling)
///
/// 篩型で絞らない: 名前はどの長さでも (つなぐだけ)
#[flux_rs::sig(fn(&str) -> String)]
pub(super) fn named_path(text: &str) -> String {
    let tail = if text.contains('.') { "" } else { ".DLL" };
    [r"C:\Windows\System32\", text, tail].concat()
}

/// ハンドルの、読み込んだ表の DLL としてのパス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum TablePath<'a> {
    /// Windows が覚えているパス。
    Known(&'a str),
    /// import に書かれた DLL で、パスを測っていない。
    Unmeasured,
    /// 読み込んだ表の DLL のハンドルでない。
    NotTable,
}

/// GetModuleFileNameA が書くパスの出どころ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum PathSource {
    /// 実行ファイルかゲストの DLL のパス。
    Image,
    /// 表の DLL の、Windows が覚えているパス。
    Table,
    /// 表の DLL のパスを測っていない。
    Unmeasured,
    /// どのモジュールでもない (ERROR_MOD_NOT_FOUND)。
    Missing,
}

/// GetModuleFileNameA が書くパスの出どころを決める。
///
/// # 契約
/// - 後: 実行ファイルかゲストの DLL のパスがあればそれ、無ければ表の DLL のパス (測っていなければ測っていない)、どれでもなければ無い @kani(module_lookup_decisions)
#[flux_rs::spec(fn(bool, TablePath) -> PathSource)]
pub(in crate::win) const fn path_source(image: bool, table: TablePath<'_>) -> PathSource {
    match (image, table) {
        (true, _) => PathSource::Image,
        (false, TablePath::Known(_)) => PathSource::Table,
        (false, TablePath::Unmeasured) => PathSource::Unmeasured,
        (false, TablePath::NotTable) => PathSource::Missing,
    }
}

/// `C:\Windows\system32\` の長さ。
const SYSTEM32_PREFIX: usize = 20;

/// `C:\Windows\system32\<名前>` の形 (区切りは `\` か `/`、大文字と小文字を区別しない) の名前の、最後の部分。
///
/// # 契約
/// - 拒む: その形でなければ `None`
/// - 後: [`system32_shaped`] が真なら前の 20 バイトを除いた残り @test(system32_names_split_like_the_trial)
///
/// 篩型で絞らない: 名前はどの長さでも (分けるだけ)
#[flux_rs::sig(fn(&str) -> Option<&str>)]
pub(super) fn system32_file(text: &str) -> Option<&str> {
    if system32_shaped(text.as_bytes()) { text.get(SYSTEM32_PREFIX..) } else { None }
}

/// 名前のバイトが `C:\Windows\system32\<区切りの無い空でない名前>` の形か。
///
/// # 契約
/// - 後: 区切りで分けた部分が `C:`・`Windows`・`system32` (大文字と小文字を区別しない) と空でない一つの名前なら真 @test(system32_names_split_like_the_trial) @kani(system32_file_names)
///
/// 篩型で絞らない: 名前はどの長さでも (形を見るだけ)
#[flux_rs::sig(fn(&[u8]) -> bool)]
pub(super) fn system32_shaped(bytes: &[u8]) -> bool {
    const PREFIX: &[u8; SYSTEM32_PREFIX] = b"c:\\windows\\system32\\";
    let (Some(head), Some(file)) = (bytes.get(..SYSTEM32_PREFIX), bytes.get(SYSTEM32_PREFIX..)) else { return false };
    let fixed = head.iter().zip(PREFIX).all(|(got, wanted)| match wanted {
        b'\\' => matches!(got, b'\\' | b'/'),
        _ => got.eq_ignore_ascii_case(wanted),
    });
    fixed && !file.is_empty() && !file.iter().any(|byte| matches!(byte, b'\\' | b'/'))
}
