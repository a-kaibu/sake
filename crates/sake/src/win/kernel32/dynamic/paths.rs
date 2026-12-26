//! 表の DLL の、Windows が覚えているパス (GetModuleFileNameA が書くもの) の規則 (guest/loadexw.golden)。

use sake_save::Save;
use super::together;
use crate::win::api::Dll;
use crate::win::error::WinError;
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

/// DLL `stem` のファイルを Windows が覚えるパスのうち、測ったもの。
///
/// # 契約
/// - 拒む: どの表にも無ければ `None`
/// - 後: [`RESIDENT`]・[`APISET_PATHS`]・[`KEPT`]・[`together::TOGETHER`] のその名前のパス @test(sake::guests toolmod::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず返さない
pub(super) fn measured(stem: &str) -> Option<&'static str> {
    for &(name, path) in RESIDENT.iter().chain(&APISET_PATHS) {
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

/// 関数を一つも作らず、読み込みと export の名前 (guest/exports*.golden) だけを作る DLL。`GetProcAddress` は在る名前に
/// 呼ばれたら止まる入口を返す (guest/loaddmo.golden)。体験版 47d8 は起動で d3dx9_43.dll から D3DXCreateEffect を引き、効果を使う設定のときだけ
/// 呼ぶ (guest/loaddx43.golden・exportsdx43.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct NamedDll {
    /// DLL の名前 (".dll" を外した小文字)。
    pub(in crate::win) name: &'static str,
    /// 全て放したときの最後のエラー (`None` は変えない)。
    pub(super) released: Option<WinError>,
}

/// 名前だけの DLL ([`NamedDll`]) の全て。最後のエラーは終わりの関数が残すもの (guest/loaddmo.golden の最後の
/// free、guest/loaddx43.golden の free)。読み込んだときの最後のエラーは [`crate::win::companions`] が持つ。
pub(in crate::win) const NAMED_DLLS: [NamedDll; 4] = [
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
pub(in crate::win) fn named_dll(stem: &str) -> Option<&'static NamedDll> {
    NAMED_DLLS.iter().find(|dll| dll.name == stem)
}

/// 関数を作らず、読み込みとウィンドウのクラスだけを作る DLL と、それを読み込んだ後に Windows 実機で読み込まれていた DLL。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct ClassDll {
    /// DLL の名前 (".dll" を外した小文字)。
    pub(in crate::win) name: &'static str,
    /// 読み込んだ後に、どの測った組でも (一緒に読み込まれて、または初めから) 読み込まれていた DLL の並び。
    pub(in crate::win) loads: &'static [&'static [&'static str]],
    /// 読み込んだ後に読み込まれていた、sake では C のランタイムのゲストの DLL (後から読み込めないので、読み込んでいなければ
    /// GetModuleHandle は答えない)。
    pub(in crate::win) runtimes: &'static [&'static str],
    /// 測った組。
    pub(in crate::win) sets: &'static [MeasuredSet],
}

/// クラスだけの DLL を読み込んだ後を測った一つの組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct MeasuredSet {
    /// 測ったゲスト (guest/<名前>.golden)。
    pub(in crate::win) guest: &'static str,
    /// 読み込んだ後に読み込まれていた DLL を書いた golden の行の始まり。
    pub(in crate::win) line: &'static str,
    /// 読み込む前に読み込まれていた、他にどの DLL が一緒に読み込まれるかを測っていない表の DLL (ゲストが import した DLL)。
    /// 読み込む前の互換層のその集まりがこれと同じときだけ、この組を使う。
    pub(in crate::win) imports: &'static [&'static str],
    /// [`ClassDll::loads`] の他に、読み込んだ後に読み込まれていた DLL。
    pub(in crate::win) extra: &'static [&'static str],
    /// 読み込んだ後に読み込まれていなかった DLL。
    pub(in crate::win) absent: &'static [&'static str],
}

/// DLL `stem` を読み込むと user32 と gdi32 も読み込まれるか: gdi32 を import する d3dx9 の版 (guest/loaddx43.golden・loaddx35.golden の user32・gdi32) と x3daudio1_7 (guest/loadaudio.golden の modules)。
///
/// # 契約
/// - 後: d3dx9_35 と d3dx9_43 と x3daudio1_7 なら真 @test(sake::guests loadaudio::the_default_host_matches_windows) @test(sake::guests loaddx43::the_default_host_matches_windows) @test(sake::guests loaddx35::the_default_host_matches_windows)
pub(super) fn brings_user32(stem: &str) -> bool {
    stem == Dll::D3dx9.name() || stem == Dll::X3daudio1_7.name() || stem == "d3dx9_43"
}

/// user32 と、それと一緒に読み込まれる gdi32 を、読み込んだまま放さないものにする ([`KEPT`]。他の DLL と一緒に読み込まれたときのパスは
/// 測っていないので、初めてならパスを持たない)。
///
/// # 契約
/// - 後: user32 と gdi32 が放さない表の DLL になる @test(sake::guests loaddx43::the_default_host_matches_windows)
/// - 変える: modules
pub(super) fn keep_user32(modules: &mut super::TableModules) {
    for (kept, companion, _) in KEPT {
        for stem in [kept, companion] {
            modules.entry(stem.to_owned()).or_default().imported = true;
        }
    }
}

/// riched20 と riched32 のどちらの後にも、どの測った組でも読み込まれていた DLL (二つを除く)。
const RICH_LOADS: [&str; 15] = [
    "advapi32", "gdi32", "gdi32full", "imm32", "kernel32", "kernelbase", "msls31", "msvcp_win", "ntdll", "rpcrt4",
    "sechost", "ucrtbase", "user32", "usp10", "win32u",
];

/// 体験版 c02c の import の組で、riched20 と riched32 の後に [`RICH_LOADS`] の他に読み込まれていた DLL (guest/richwiz.golden)。
const WIZARD_EXTRA: [&str; 11] = ["combase", "comctl32", "comdlg32", "mpr", "ole32", "oleaut32", "shcore", "shell32", "shlwapi", "uxtheme", "version"];

/// クラスだけを作る DLL。riched20 は RichEdit20A を、riched32 は RichEdit 1.0 のクラス (RICHEDIT) を登録し、riched32 は riched20 も
/// 読み込む。guest/richedit.golden (kernel32・user32・gdi32 を import) と guest/richctl.golden (体験版 206195984562 と同じ advapi32・
/// kernel32・comctl32・comdlg32・gdi32・shell32・user32・ole32 を import。コモンコントロール版 6 の manifest を付けても同じ) の known、
/// guest/richwiz.golden (体験版 c02c と同じ import と読み込みの順と manifest) の riched20 と riched32。
pub(in crate::win) const CLASS_DLLS: [ClassDll; 2] = [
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
                imports: &["advapi32", "gdi32full", "imm32", "msls31", "msvcp_win", "riched20", "rpcrt4", "sechost", "ucrtbase", "usp10", "win32u"],
                extra: &[],
                absent: &["clbcatq", "combase", "comctl32", "comdlg32", "coml2", "difxapi", "gdiplus", "imagehlp", "msctf", "msftedit", "mpr", "normaliz", "nsi", "ole32", "oleaut32", "psapi", "setupapi", "shcore", "shell32", "shlwapi", "uxtheme", "version", "wldap32", "wow64", "ws2_32"],
            },
            MeasuredSet {
                guest: "richwiz",
                line: "riched32 ",
                imports: &[
                    "advapi32", "combase", "comctl32", "comdlg32", "gdi32full", "imm32", "mpr", "msls31", "msvcp_win", "ole32", "oleaut32",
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

impl ClassDll {
    /// 読み込むと、どの測った組でも `stem` が (一緒に、または初めから) 読み込まれていたか。
    ///
    /// # 契約
    /// - 後: [`ClassDll::loads`] のどれかの並びにあれば真 @test(class_dll_sets_match_their_goldens)
    pub(in crate::win) fn always_loads(&self, stem: &str) -> bool {
        self.loads.iter().any(|stems| stems.contains(&stem))
    }
}

impl Kernel32 {
    /// import に書かれたものとして持つ表の DLL の名前。
    pub(in crate::win) fn imported_tables(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (stem, module) in &self.table_modules {
            if module.imported {
                out.push(stem.clone());
            }
        }
        out
    }

    /// 実行中の読み込みで新しく import に書かれたものとなった (`before` に無い) 表の DLL を、放せる数に変える ([`KEPT`] の DLL は放さない)。
    ///
    /// # 契約
    /// - 後: 数に変えた表の DLL の名前 (それぞれ読み込んだ数が一つ増える) @test(sake::guests loadplug::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(&mut Self, &[String]) -> Vec<String>)]
    pub(in crate::win) fn release_imports(&mut self, before: &[String]) -> Vec<String> {
        let mut out = Vec::new();
        for (stem, module) in &mut self.table_modules {
            let kept = KEPT.iter().any(|(kept, companion, _)| kept == stem || companion == stem);
            if module.imported && !kept && !before.contains(stem) {
                module.imported = false;
                module.loads = module.loads.saturating_add(1);
                out.push(stem.clone());
            }
        }
        out
    }

    /// [`Kernel32::release_imports`] で数に変えた表の DLL を一つずつ放す。
    #[flux_rs::spec(fn(&mut Self, &[String]))]
    pub(in crate::win) fn drop_tables(&mut self, stems: &[String]) {
        for stem in stems {
            if let Some(module) = self.table_modules.get_mut(stem) {
                module.loads = module.loads.saturating_sub(1);
            }
        }
    }

    /// 名前 `stem` のハンドルを、表の DLL のページとして渡したか。
    ///
    /// # 契約
    /// - 後: ページを置いていれば真 @test(sake::guests procmods::the_default_host_matches_windows)
    pub(in crate::win) fn handed_out(&self, stem: &str) -> bool {
        self.table_modules.get(stem).is_some_and(|module| module.base.is_some())
    }

    /// 読み込んだ表の DLL の名前。
    ///
    /// # 契約
    /// - 後: import に書かれたか読み込んだ数が 0 でない、sake の DLL でない表の DLL と、名前を引き当てた回送の DLL ([`super::forwarding::Forwarding`]) の回送先の名前 (名前の順) @test(sake::guests loadfwd::the_default_host_matches_windows) @test(sake::guests procmods::the_default_host_matches_windows)
    pub(in crate::win) fn loaded_stems(&self) -> Vec<&str> {
        // 互換層だけの DLL (sake の C のランタイムが呼ぶ口) は Windows に無いので数えない。
        let mut out = Vec::new();
        for (loaded, module) in &self.table_modules {
            if (module.imported || module.loads != 0) && !crate::win::api::Dll::named(loaded).is_some_and(crate::win::api::Dll::is_hosted) {
                out.push(loaded.as_str());
                if module.resolved && let Some(known) = super::forwarding::found(loaded) {
                    out.push(known.brings);
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// 読み込んだ表の DLL のうち、sake の DLL と、他にどの DLL が一緒に読み込まれるかを測った組 ([`RESIDENT`]・[`KEPT`]・[`super::together::TOGETHER`]) を除いたもの。
    ///
    /// # 契約
    /// - 後: import に書かれたか読み込んだ数が 0 でない、測っていない表の DLL の名前 (名前の順) @test(sake::guests richctl::the_default_host_matches_windows)
    pub(in crate::win) fn unmeasured_loads(&self) -> Vec<&str> {
        let mut out = Vec::new();
        for loaded in self.loaded_stems() {
            if !measured_stem(loaded) && !super::together::measured(&self.table_modules, loaded) {
                out.push(loaded);
            }
        }
        out
    }

    /// 読み込んでいない名前の DLL `stem` が Windows でも無いと言えるか: 測っていない読み込んだ表の DLL が無いか、読み込んだ
    /// クラスだけの DLL ([`CLASS_DLLS`]) の使った組が、読み込んだ DLL を全て含み `stem` が読み込まれていなかった組なら真
    /// (guest/loadexw.golden の start.*・end.*、guest/richedit.golden と guest/richctl.golden の known)。
    ///
    /// # 契約
    /// - 後: 上のとおり @test(sake::guests loadexw::the_default_host_matches_windows) @test(sake::guests richedit::the_default_host_matches_windows) @test(sake::guests richctl::the_default_host_matches_windows)
    pub(in crate::win) fn unloaded_is_absent(&self, stem: &str) -> bool {
        let unmeasured = self.unmeasured_loads();
        unmeasured.is_empty() || CLASS_DLLS.iter().any(|class| {
            self.class_set(class).is_some_and(|set| {
                set.absent.contains(&stem)
                    && unmeasured.iter().all(|loaded| *loaded == class.name || class.always_loads(loaded) || set.extra.contains(loaded) || set.imports.contains(loaded))
            })
        })
    }

    /// これから読み込む表の DLL `target` が、Windows で初めて読み込まれるか。
    ///
    /// # 契約
    /// - 拒む: 読み込んだ測っていない DLL が `target` を読み込んでいるかを測っていなければ `None`
    /// - 後: 読み込んだままなら偽。combase は、それを使う ole32 が読み込んであれば偽 (guest/winrtinit.golden)。どこからも読み込まれていないと測った組なら真 (guest/loadexw.golden) @test(sake::guests winrtinit::the_default_host_matches_windows) @test(sake::guests loadexw::the_default_host_matches_windows)
    pub(super) fn first_load_in_windows(&self, target: &str) -> Option<bool> {
        if self.loaded(target) || (target == "combase" && self.loaded("ole32")) {
            return Some(false);
        }
        self.unloaded_is_absent(target).then_some(true)
    }

    /// 読み込んだクラスだけの DLL ([`CLASS_DLLS`]) に、使った組で `stem` が読み込まれていなかったと測っていないものがあるか。
    ///
    /// # 契約
    /// - 後: 名前で読み込んだクラスだけの DLL があり、その使った組で `stem` が読み込まれていなかったのでなければ真。他のクラスだけの DLL が一緒に読み込んだもの (riched32 の riched20) は、読み込んだ方の組に任せる @test(sake::guests richedit::the_default_host_matches_windows) @test(sake::guests richwiz::the_default_host_matches_windows)
    pub(in crate::win) fn class_dll_may_load(&self, stem: &str) -> bool {
        CLASS_DLLS.iter().any(|class| {
            self.loaded(class.name) && match self.class_set(class) {
                Some(set) => !set.absent.contains(&stem) && !self.loaded(stem),
                None => !CLASS_DLLS.iter().any(|other| other.always_loads(class.name) && self.class_set(other).is_some()),
            }
        })
    }

    /// 読み込んだクラスだけの DLL が、C のランタイムのゲストの DLL `stem` を読み込んでいるか ([`ClassDll::runtimes`])。
    ///
    /// # 契約
    /// - 後: 読み込んだクラスだけの DLL の後に読み込まれていた C のランタイムなら真 @test(class_dll_sets_match_their_goldens)
    pub(in crate::win) fn class_dll_runtime(&self, stem: &str) -> bool {
        CLASS_DLLS.iter().any(|class| self.loaded(class.name) && class.runtimes.contains(&stem))
    }

    /// 読み込んだクラスだけの DLL `class` を初めて読み込んだときに使った組。
    ///
    /// # 契約
    /// - 拒む: 読み込んでいないか組を覚えていなければ `None`
    /// - 後: 読み込んでいて組を覚えていればその組 @test(sake::guests richctl::the_default_host_matches_windows)
    pub(super) fn class_set(&self, class: &ClassDll) -> Option<&'static MeasuredSet> {
        let module = self.table_modules.get(class.name).filter(|module| module.imported || module.loads != 0)?;
        module.measured_set.and_then(|index| index.of(class))
    }

    /// 表の DLL `stem` を import したか読み込んだままか。
    ///
    /// # 契約
    /// - 後: import に書かれたか読み込んだ数が 0 でなければ真 @test(sake::guests richedit::the_default_host_matches_windows)
    pub(in crate::win) fn loaded(&self, stem: &str) -> bool {
        self.table_modules.get(stem).is_some_and(super::together::held)
    }

}

/// クラスだけの DLL の測った組 ([`ClassDll::sets`]) の位置。表の DLL の状態 ([`super::TableModule`]) の詰め物に収まるように
/// 1 バイトで持つ (起動のときに作る表の大きさを増やさない)。組の数が 256 以下であることは [`CLASS_DLLS`] の後の定数の検査が確かめる。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
#[save(transparent)]
pub(in crate::win) struct SetIndex(u8);

impl SetIndex {
    /// クラスだけの DLL `class` のこの位置の組。
    ///
    /// # 契約
    /// - 拒む: `class` の組の数を超える位置なら `None`
    /// - 後: その位置の組 @test(class_dll_sets_match_their_goldens)
    pub(in crate::win) fn of(self, class: &ClassDll) -> Option<&'static MeasuredSet> {
        class.sets.get(usize::from(self.0))
    }
}

/// どのクラスだけの DLL の組の数も [`SetIndex`] に収まる。
const _: () = {
    let mut rest: &[ClassDll] = &CLASS_DLLS;
    while let Some((class, after)) = rest.split_first() {
        assert!(class.sets.len() <= 256, "測った組の数が SetIndex (u8) に収まらない");
        rest = after;
    }
};

/// 読み込む前の測っていない表の DLL `unmeasured` (名前の順) と同じ集まりを import した、クラスだけの DLL `class` の測った組の位置。
///
/// # 契約
/// - 拒む: 同じ集まりの組が無ければ `None`
/// - 後: 組の `imports` が `unmeasured` と同じ集まりならその位置 @test(class_dll_sets_match_their_goldens)
pub(in crate::win) fn matching_set(class: &ClassDll, unmeasured: &[&str]) -> Option<SetIndex> {
    let index = class.sets.iter().position(|set| set.imports.len() == unmeasured.len() && unmeasured.iter().all(|loaded| set.imports.contains(loaded)))?;
    u8::try_from(index).ok().map(SetIndex)
}

/// DLL の名前 `stem` が、どのプロセスにも初めから読み込まれている DLL か。
///
/// # 契約
/// - 後: [`RESIDENT`] の DLL なら真 @test(sake::guests loadexw::the_default_host_matches_windows)
pub(in crate::win) fn resident(stem: &str) -> bool {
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
fn measured_stem(stem: &str) -> bool {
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

/// 表がある DLL のうち、名前で読み込んだとき、Windows が覚えるパスのディレクトリの綴りが SYSTEM32 のもの (KnownDLLs に無い DLL、
/// guest/loadusp.golden・loaddmo.golden・toolmod.golden)。
const SEARCHED: [&str; 4] = ["msdmo", "usp10", "uxtheme", "winmm"];

/// Common-Controls 6 の manifest の無いプロセスが読み込む comctl32 (版 5.82) のディレクトリ (guest/loadexw.golden の path)。
const COMMON_CONTROLS_5: &str = r"C:\Windows\WinSxS\x86_microsoft.windows.common-controls_6595b64144ccf1df_5.82.26100.32860_none_bd20e741783c2837\";

/// Common-Controls 6 の manifest のあるプロセスが読み込む comctl32 のディレクトリ (guest/loadcc6.golden の path)。
const COMMON_CONTROLS_6: &str = r"C:\Windows\WinSxS\x86_microsoft.windows.common-controls_6595b64144ccf1df_6.0.26100.33648_none_35e60434ef6a55df\";

/// 名前で読み込んだ DLL の、Windows が覚えているパス。
///
/// # 契約
/// - 後: System32 の下の、渡した綴りのままの名前。拡張子 (.) が無ければ ".DLL" を足す (guest/loadexw.golden の user32.DLL・advapi32.DLL)。
///   名前だけの DLL ([`NAMED_DLLS`]) と [`SEARCHED`] の DLL (KnownDLLs でない) のディレクトリは SYSTEM32 と綴る (guest/loaddmo.golden の path、guest/loadusp.golden)。comctl32 は manifest の求める版 (`version6`) の並びのディレクトリ (guest/loadcc6.golden) @test(sake::guests loadcc6::the_default_host_matches_windows) @test(the_loaded_paths_keep_the_measured_spelling)
///
/// 篩型で絞らない: 名前はどの長さでも (つなぐだけ)
pub(super) fn named_path(stem: &str, text: &str, version6: bool) -> String {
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
pub(super) fn system32_file(text: &str) -> Option<&str> {
    if system32_shaped(text.as_bytes()) { text.get(SYSTEM32_PREFIX..) } else { None }
}

/// 名前のバイトが `C:\Windows\system32\<区切りの無い空でない名前>` の形か。
///
/// # 契約
/// - 後: 区切りで分けた部分が `C:`・`Windows`・`system32` (大文字と小文字を区別しない) と空でない一つの名前なら真 @test(system32_names_split_like_the_trial) @kani(system32_file_names)
///
/// 篩型で絞らない: 名前はどの長さでも (形を見るだけ)
pub(super) fn system32_shaped(bytes: &[u8]) -> bool {
    const PREFIX: &[u8; SYSTEM32_PREFIX] = b"c:\\windows\\system32\\";
    let (Some(head), Some(file)) = (bytes.get(..SYSTEM32_PREFIX), bytes.get(SYSTEM32_PREFIX..)) else { return false };
    let fixed = head.iter().zip(PREFIX).all(|(got, wanted)| match wanted {
        b'\\' => matches!(got, b'\\' | b'/'),
        _ => got.eq_ignore_ascii_case(wanted),
    });
    fixed && !file.is_empty() && !file.iter().any(|byte| matches!(byte, b'\\' | b'/'))
}

/// 表の DLL を一つ放すときの形 ([`Release::refused`] の入力)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::kernel32) struct Release {
    /// クラスだけの DLL そのものの最後の読み込みか。
    pub(in crate::win::kernel32) class_last: bool,
    /// 読み込んだクラスだけの DLL が数えうる DLL か。
    pub(in crate::win::kernel32) counted: bool,
    /// そのクラスだけの DLL が読み込まれているか。
    pub(in crate::win::kernel32) class_loaded: bool,
    /// 実行ファイルが import する DLL か。
    pub(in crate::win::kernel32) imported: bool,
}

impl Release {
    /// 測っていない手放しになるか: クラスだけの DLL の最後の読み込みか、読み込んだクラスだけの DLL が数えた DLL で実行ファイルが
    /// import しないもの。実行ファイルが import する DLL は放しても読み込んだまま (GetModuleHandleA で見え続ける) なので測った通り。
    ///
    /// # 契約
    /// - 後: `class_last` か、`counted` かつ `class_loaded` かつ import しないなら真 @kani(class_dll_release_rule) @test(class_dll_release_is_refused_only_where_unmeasured)
    #[must_use]
    pub(in crate::win::kernel32) const fn refused(self) -> bool {
        self.class_last || (self.counted && self.class_loaded && !self.imported)
    }
}

#[cfg(test)]
mod tests {
    use super::{CLASS_DLLS, matching_set};

    /// 組を測ったゲストの golden。
    const GOLDENS: [(&str, &str); 4] = [
        ("richedit", include_str!("../../../../../../guest/richedit.golden")),
        ("richctl", include_str!("../../../../../../guest/richctl.golden")),
        ("richwiz", include_str!("../../../../../../guest/richwiz.golden")),
        ("richbare", include_str!("../../../../../../guest/richbare.golden")),
    ];

    /// クラスだけの DLL の測った組は、そのゲストの golden の known の行 (と読み込みの行) と同じ: 1 の名前は数える DLL か組の他の DLL、
    /// 0 の名前は組の読み込まれていなかった DLL で、どちらにも同じ名前は無い。
    #[test]
    fn class_dll_sets_match_their_goldens() {
        for class in &CLASS_DLLS {
            for set in class.sets {
                let path = set.guest;
                let golden = GOLDENS.iter().find(|(guest, _)| *guest == set.guest).map_or("", |(_, text)| *text);
                // known の行と、読み込みの行の riched20・msftedit (guest/richedit.golden)。
                let mut fields: Vec<&str> = Vec::new();
                for line in golden.lines() {
                    if !line.starts_with(set.line) && !line.starts_with("load.riched32=") {
                        continue;
                    }
                    for field in line.split(' ') {
                        let key = field.split_once('=').map(|(key, _)| key);
                        if key.is_some_and(|key| !["load.riched32", "error", "same"].contains(&key)) {
                            fields.push(field);
                        }
                    }
                }
                let mut present: Vec<&str> = Vec::new();
                let mut absent: Vec<&str> = Vec::new();
                for field in fields {
                    let (name, value) = field.split_once('=').unwrap_or_default();
                    let stem = name.strip_suffix(".dll").unwrap_or(name);
                    if value == "0x00000001" { present.push(stem) } else { absent.push(stem) }
                }
                assert!(!present.is_empty(), "{path}");
                // クラスだけの DLL そのものを問うた golden (guest/richwiz.golden) では、それも読み込まれている。
                assert!(!absent.contains(&class.name), "{path}");
                present.retain(|name| *name != class.name);
                assert!(class.runtimes.iter().all(|runtime| !present.contains(runtime) && !absent.contains(runtime)), "{path}");
                assert!(set.imports.iter().all(|import| class.always_loads(import) || set.extra.contains(import)), "{path}");
                let mut wanted: Vec<&str> = class.loads.iter().copied().flatten().chain(set.extra).copied().filter(|name| present.contains(name) || absent.contains(name)).collect();
                wanted.sort_unstable();
                present.sort_unstable();
                assert_eq!(present, wanted, "{path}");
                let mut listed: Vec<&str> = set.absent.to_vec();
                listed.sort_unstable();
                absent.sort_unstable();
                assert_eq!(absent, listed, "{path}");
                let found = matching_set(class, set.imports).and_then(|index| index.of(class));
                assert_eq!(found, Some(set), "{path}");
            }
        }
    }
}
