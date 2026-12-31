//! 表の DLL を名前で読み込んだ直後の、読み込んだスレッドの最後のエラー。
//!
//! 一緒に読み込まれる DLL の初期化が残す値なので、先に読み込まれている DLL で変わる。808 で、35 個の DLL の全ての二つの組を、新しい
//! プロセスで順に読み込んで測った (guest/loadpairs.golden)。後から足した七つも、その 35 個との組を同じに測った
//! (guest/loaddx.golden)。d2d1 と dwrite も同じ (guest/loadd2d.golden)。d3dcompiler_47 (guest/loadd3dc.golden)、d3d12 (guest/loadd12set.golden)、x3daudio1_7・xaudio2_8・
//! xaudio2_9 (guest/loadaudio.golden)、xaudio2_7 (guest/loadx27.golden)、msimg32 (guest/loadimg.golden)、windowscodecs (guest/loadwic.golden)、wintrust (guest/loadtrust.golden)、crypt32・imagehlp・rpcrt4 (guest/loadnet.golden)、dnsapi
//! (guest/loaddns.golden)、comdlg32 (guest/loadcdlg.golden)、cabinet (guest/loadcab.golden)、opengl32 (guest/loadgl.golden) と glu32 (guest/loadglu.golden)、dwmapi (guest/loaddwm.golden) は CI の Windows で同じに測った。
//!
//! 遅れて読み込む関数の「初めての呼び出しだけが変える最後のエラー」も、この値で決まる (guest/delaymods.golden): 要る DLL が先に
//! 読み込まれていれば変わらない ([`Windows::load_late`])。

use crate::end::End;
use crate::win::api::{Dll, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::companions::Deed;
use crate::win::word::Word;
use crate::win::{WinError, Windows};

/// 読み込んだ後の最後のエラーの決まり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
enum Left {
    /// 変えない。
    Kept,
    /// いつも同じ値。
    Always(WinError),
    /// 一つめの DLL が先に読み込まれていなければ一つめの値、いれば二つめの答え (`None` は変えない)。
    Without(Witness, WinError, Option<WinError>),
    /// shell32 の三通り: advapi32 が先に無ければ ERROR_MOD_NOT_FOUND、有って user32 が無ければ user32 の初期化の値、どちらも有れば変えない。
    Shell,
    /// gdiplus の三通り: user32 が先に無ければ user32 の初期化の値、有って combase も DirectInput も無ければ combase の初期化の値、他は変えない。
    Gdiplus,
    /// olepro32 の三通り: oleaut32 が先に無ければ oleaut32 の初期化の値、有って ole32 が無ければ 0、どちらも有れば変えない。
    Olepro,
    /// opengl32・glu32・dwmapi の三通り: combase も shell32 も先に無ければ combase の初期化の値、どちらか有って user32 が無ければ user32 の初期化の値、他は変えない。
    ComThenWindow,
    /// comdlg32 の三通り: comctl32 が先に無ければその初期化の値、有って combase が無ければ combase の初期化の値、どちらも有れば変えない。
    Dialog,
    /// 測っていない。
    Unmeasured,
}

/// 答えを分ける、先に読み込まれている DLL。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
enum Witness {
    /// レジストリ。
    Advapi32,
    /// COM の土台。
    Combase,
    /// コモンコントロール。
    Comctl32,
    /// 古い DirectInput。
    Dinput,
    /// DirectInput 8。
    Dinput8,
    /// 画面のアダプタ。
    Dxgi,
    /// OLE。
    Ole32,
    /// OLE の自動化。
    Oleaut32,
    /// RichEdit 2.0 以後。
    Riched20,
    /// シェル。
    Shell32,
    /// C の実行時の土台 (初期化が最後のエラーを 0 にする)。
    Ucrtbase,
    /// ウィンドウ。
    User32,
    /// 音。
    Winmm,
}

impl Witness {
    /// ".dll" を外した小文字の名前。
    ///
    /// # 契約
    /// - 後: 名前 @test(sake::guests loadpairs::the_default_host_matches_windows)
    const fn stem(self) -> &'static str {
        match self {
            Witness::Advapi32 => "advapi32",
            Witness::Combase => "combase",
            Witness::Comctl32 => "comctl32",
            Witness::Dinput => "dinput",
            Witness::Dinput8 => "dinput8",
            Witness::Dxgi => "dxgi",
            Witness::Ole32 => "ole32",
            Witness::Oleaut32 => "oleaut32",
            Witness::Riched20 => "riched20",
            Witness::Shell32 => "shell32",
            Witness::Ucrtbase => "ucrtbase",
            Witness::User32 => "user32",
            Witness::Winmm => "winmm",
        }
    }
}

impl Witness {
    /// 名前で読み込んだとき (か、それを使う riched32 を読み込んだとき) だけ有る DLL か。動作と一緒には読み込まれない。
    ///
    /// # 契約
    /// - 後: riched20 だけが真。InitCommonControlsEx の全ての種類の後も無い (guest/richctl.golden の load.riched32 の最後のエラーは 0) @test(sake::guests richctl::the_default_host_matches_windows) @test(sake::guests comboedit::the_default_host_matches_windows)
    const fn by_name_only(self) -> bool {
        matches!(self, Witness::Riched20)
    }
}

/// `dll` を読み込んだ後の最後のエラーの決まり方。
///
/// # 契約
/// - 後: 808 で測った決まり方。kernel32 はどのプロセスにもあるので変えない。sfc も変えない @test(sake::guests instcalls::the_default_host_matches_windows) @test(sake::guests loadpairs::the_default_host_matches_windows) @test(sake::guests loadd2d::the_default_host_matches_windows) @test(sake::guests loadcdlg::the_default_host_matches_windows) @test(sake::guests loadwic::the_default_host_matches_windows) @test(sake::guests loadd3dc::the_default_host_matches_windows) @test(sake::guests loadd12set::the_default_host_matches_windows) @test(sake::guests loadimg::the_default_host_matches_windows) @test(sake::guests loadaudio::the_default_host_matches_windows) @test(sake::guests loadnet::the_default_host_matches_windows) @test(sake::guests loaddns::the_default_host_matches_windows) @test(sake::guests loadx27::the_default_host_matches_windows) @test(sake::guests smallload::the_default_host_matches_windows) @test(sake::guests xinput::the_default_host_matches_windows) @test(sake::guests xinputoff::the_default_host_matches_windows) @test(sake::guests loadgl::the_default_host_matches_windows) @test(sake::guests loaddwm::the_default_host_matches_windows)
const fn rule(dll: Dll) -> Left {
    match dll {
        Dll::Advapi32
        | Dll::Appcore
        | Dll::Avrt
        | Dll::Hid
        | Dll::Kernel32
        | Dll::Psapi
        | Dll::Rpcrt4
        | Dll::Sfc
        | Dll::Usp10
        | Dll::Version
        | Dll::Xaudio2_8
        | Dll::Ncrypt
        | Dll::Xinput9_1_0 => Left::Kept,
        Dll::Combase
        | Dll::Dinput => Left::Always(WinError::FILE_NOT_FOUND),
        Dll::Dwrite => Left::Always(WinError::INSUFFICIENT_BUFFER),
        Dll::Comctl32 => Left::Always(WinError::MOD_NOT_FOUND),
        Dll::Bcrypt
        | Dll::D2d1
        | Dll::D3d10
        | Dll::D3d101
        | Dll::D3d11
        | Dll::D3d12
        | Dll::D3d8
        | Dll::D3d9
        | Dll::Dinput8
        | Dll::Dnsapi
        | Dll::Dsound
        | Dll::Dxgi
        | Dll::Mpr
        | Dll::Msacm32
        | Dll::Quartz
        | Dll::Uxtheme
        | Dll::Windowscodecs
        | Dll::Wintrust
        | Dll::Winmm
        | Dll::Xaudio2_7
        | Dll::Xaudio2_9
        | Dll::Xinput1_3 => Left::Always(WinError::SUCCESS),
        Dll::D3dx9
        | Dll::Msimg32
        | Dll::X3daudio1_7 => Left::Without(Witness::User32, WinError::SXS_KEY_NOT_FOUND, None),
        Dll::Ddraw => Left::Without(Witness::Dxgi, WinError::SUCCESS, None),
        Dll::Gdi32
        | Dll::Imm32
        | Dll::User32
        | Dll::Xinput1_4 => Left::Always(WinError::SXS_KEY_NOT_FOUND),
        Dll::Msvfw32 => Left::Without(Witness::Winmm, WinError::SUCCESS, Some(WinError::MOD_NOT_FOUND)),
        Dll::Ole32 => Left::Without(Witness::Oleaut32, WinError::MOD_NOT_FOUND, Some(WinError::SUCCESS)),
        Dll::Oleaut32 => Left::Always(WinError::ENVVAR_NOT_FOUND),
        Dll::Cabinet
        | Dll::Crypt32
        | Dll::D3dcompiler
        | Dll::Imagehlp
        | Dll::Shcore
        | Dll::Shlwapi
        | Dll::Winhttp
        | Dll::Wininet
        | Dll::Ws2_32 => Left::Without(Witness::Ucrtbase, WinError::SUCCESS, None),
        Dll::Shell32 => Left::Shell,
        Dll::Gdiplus => Left::Gdiplus,
        Dll::Dwmapi | Dll::Opengl32 | Dll::Glu32 => Left::ComThenWindow,
        Dll::Msdmo
        | Dll::Wtsapi32 => Left::Without(Witness::Combase, WinError::FILE_NOT_FOUND, None),
        Dll::Comdlg32 => Left::Dialog,
        // sake の表は互換層だけの関数。ntdll は常に読み込まれていて降りない。bcryptprimitives と userenv は測っていない。
        Dll::Sake | Dll::Sakecomctl32 | Dll::Sakequartz | Dll::Sakeuser32 | Dll::Sakenet | Dll::Bcryptprimitives | Dll::Userenv | Dll::Ntdll => Left::Unmeasured,
    }
}

/// 関数を作らない DLL ([`crate::win::kernel32::dynamic::NAMED_DLLS`] と、クラスだけを作る riched20・riched32) `stem` を読み込んだ後の最後のエラーの決まり方。
///
/// # 契約
/// - 拒む: 上に無い名前なら `None`
/// - 後: 808 で測った決まり方。riched32 は riched20 が先に無ければ 0、有れば変えない (guest/richbare.golden・guest/richwiz.golden) @test(sake::guests richwiz::the_default_host_matches_windows) @test(sake::guests loaddx::the_default_host_matches_windows) @test(sake::guests loaddmo::the_default_host_matches_windows) @test(every_named_dll_has_a_rule_and_a_closure)
fn named_rule(stem: &str) -> Option<Left> {
    match stem {
        "ksproxy.ax" | "riched20" => Some(Left::Always(WinError::SUCCESS)),
        "ksuser" => Some(Left::Without(Witness::Combase, WinError::FILE_NOT_FOUND, None)),
        "d3dx9_43" => Some(Left::Without(Witness::User32, WinError::SXS_KEY_NOT_FOUND, None)),
        "olepro32" => Some(Left::Olepro),
        "riched32" => Some(Left::Without(Witness::Riched20, WinError::SUCCESS, None)),
        _ => None,
    }
}

/// 決まり方 `left` の答え。`loaded` は、その DLL が先に読み込まれていたか (分からなければ `None`)。
///
/// # 契約
/// - 拒む: 測っていない決まり方と、答えを分ける DLL が読み込まれているか分からないときは ModuleSetUnmeasured
/// - 後: 書く値。変えないなら `None` @kani(load_errors_left) @test(sake::guests loadpairs::the_default_host_matches_windows)
fn answer(left: Left, loaded: impl Fn(Witness) -> Option<bool>) -> Result<Option<WinError>, Kernel32Case> {
    let known = |witness| loaded(witness).ok_or(Kernel32Case::ModuleSetUnmeasured);
    match left {
        Left::Kept => Ok(None),
        Left::Always(error) => Ok(Some(error)),
        Left::Without(witness, absent, present) => Ok(if known(witness)? { present } else { Some(absent) }),
        Left::Shell => Ok(match (known(Witness::Advapi32)?, known(Witness::User32)?) {
            (false, _) => Some(WinError::MOD_NOT_FOUND),
            (true, false) => Some(WinError::SXS_KEY_NOT_FOUND),
            (true, true) => None,
        }),
        Left::Gdiplus => Ok(match (known(Witness::User32)?, known(Witness::Combase)? || known(Witness::Dinput)? || known(Witness::Dinput8)?) {
            (false, _) => Some(WinError::SXS_KEY_NOT_FOUND),
            (true, false) => Some(WinError::FILE_NOT_FOUND),
            (true, true) => None,
        }),
        Left::Olepro => Ok(match (known(Witness::Oleaut32)?, known(Witness::Ole32)?) {
            (false, _) => Some(WinError::ENVVAR_NOT_FOUND),
            (true, false) => Some(WinError::SUCCESS),
            (true, true) => None,
        }),
        Left::ComThenWindow => Ok(match (known(Witness::Combase)? || known(Witness::Shell32)?, known(Witness::User32)?) {
            (false, _) => Some(WinError::FILE_NOT_FOUND),
            (true, false) => Some(WinError::SXS_KEY_NOT_FOUND),
            (true, true) => None,
        }),
        Left::Dialog => Ok(match (known(Witness::Comctl32)?, known(Witness::Combase)?) {
            (false, _) => Some(WinError::MOD_NOT_FOUND),
            (true, false) => Some(WinError::FILE_NOT_FOUND),
            (true, true) => None,
        }),
        Left::Unmeasured => Err(Kernel32Case::ModuleSetUnmeasured),
    }
}

impl Windows {
    /// まだ読み込まれていない表の DLL `stem` を名前で読み込むと、最後のエラーに書かれる値 (読み込んだと数える前に尋ねる)。
    ///
    /// # 契約
    /// - 拒む: 値を測っていない DLL と、値を分ける DLL が読み込まれているか分からないプロセスは `api` の `Unsupported`
    /// - 後: 書く値、変えないなら `None`。もう読み込まれている DLL は変えない @test(sake::guests loadpairs::the_default_host_matches_windows)。表の無いクラスだけの DLL は 0 @test(sake::guests richedit::the_default_host_matches_windows)
    pub(in crate::win) fn left_by_load(&self, api: &'static str, stem: &str) -> Result<Option<WinError>, End> {
        let present = |stem: &str| self.companion(stem) || self.own.kernel32.loaded_stems().contains(&stem);
        if present(stem) {
            return Ok(None);
        }
        // x64 の x3daudio1_7.dll は、user32 が無くても最後のエラーを残さない (guest/x64x3dplace.golden)。
        if Dll::named(stem) == Some(Dll::X3daudio1_7) && self.word() == Word::Wide {
            return Ok(None);
        }
        let Some(rule) = Dll::named(stem).map(rule).or_else(|| named_rule(stem)) else { return Ok(Some(WinError::SUCCESS)) };
        let loaded = |witness: Witness| match present(witness.stem()) {
            true => Some(true),
            false if self.core.deeds.done(Deed::Unmeasured) && !witness.by_name_only() => None,
            false => Some(false),
        };
        answer(rule, loaded).map_err(|case| unsupported(api, case))
    }

    /// 関数 `api` が動作 `deed` で遅れて DLL を読み込む。答えは、そのうち `stem` の初期化が最後のエラーに書く値。
    ///
    /// # 契約
    /// - 拒む: [`Windows::left_by_load`] の拒むもの
    /// - 後: `stem` が先に読み込まれていれば `None`、他は [`Windows::left_by_load`] の値。`deed` をしたことになり、次からは `None` @test(sake::guests delaymods::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &str, &str, Deed) -> Result<Option<WinError>, End>)]
    pub fn load_late(&mut self, api: &'static str, stem: &str, deed: Deed) -> Result<Option<WinError>, End> {
        let left = self.left_by_load(api, stem)?;
        self.core.deeds.mark(deed);
        Ok(left)
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    /// 関数を作らない DLL は、どれも読み込んだ後の最後のエラーと一緒に読み込まれる DLL を測ってあり、関数の表を持たない。
    #[test]
    fn every_named_dll_has_a_rule_and_a_closure() {
        for dll in crate::win::kernel32::dynamic::NAMED_DLLS {
            assert!(super::named_rule(dll.name).is_some(), "{}", dll.name);
            assert!(super::super::closure(dll.name).is_some(), "{}", dll.name);
            assert!(super::Dll::named(dll.name).is_none(), "{}", dll.name);
        }
    }
}
