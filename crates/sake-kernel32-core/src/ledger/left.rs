//! 表の DLL を名前で読み込んだ直後の、読み込んだスレッドの最後のエラー。
//!
//! 一緒に読み込まれる DLL の初期化が残す値なので、先に読み込まれている DLL で変わる。808 で、35 個の DLL の全ての二つの組を、新しい
//! プロセスで順に読み込んで測った (guest/loadpairs.golden)。後から足した七つも、その 35 個との組を同じに測った
//! (guest/loaddx.golden)。d2d1 と dwrite も同じ (guest/loadd2d.golden)。d3dcompiler_47 (guest/loadd3dc.golden)、d3d12 (guest/loadd12set.golden)、x3daudio1_7・xaudio2_8・
//! xaudio2_9 (guest/loadaudio.golden)、xaudio2_7 (guest/loadx27.golden)、msimg32 (guest/loadimg.golden)、windowscodecs (guest/loadwic.golden)、wintrust (guest/loadtrust.golden)、crypt32・imagehlp・rpcrt4 (guest/loadnet.golden)、dnsapi
//! (guest/loaddns.golden)、comdlg32 (guest/loadcdlg.golden)、cabinet (guest/loadcab.golden)、opengl32 (guest/loadgl.golden) と glu32 (guest/loadglu.golden)、dwmapi (guest/loaddwm.golden) は CI の Windows で同じに測った。
//!
//! 遅れて読み込む関数の「初めての呼び出しだけが変える最後のエラー」も、この値で決まる (guest/delaymods.golden): 要る DLL が先に
//! 読み込まれていれば変わらない (`sake::win::Windows::load_late`)。

use crate::cases::Kernel32Case;
use crate::error::WinError;

/// 読み込んだ後の最後のエラーの決まり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Left {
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
pub enum Witness {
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
    #[must_use]
    pub(super) const fn stem(self) -> &'static str {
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
    #[must_use]
    pub(super) const fn by_name_only(self) -> bool {
        matches!(self, Witness::Riched20)
    }
}

/// 関数を作らない DLL ([`super::paths::NAMED_DLLS`] と、クラスだけを作る riched20・riched32) `stem` を読み込んだ後の最後のエラーの決まり方。
///
/// # 契約
/// - 拒む: 上に無い名前なら `None`
/// - 後: 808 で測った決まり方。riched32 は riched20 が先に無ければ 0、有れば変えない (guest/richbare.golden・guest/richwiz.golden) @test(sake::guests richwiz::the_default_host_matches_windows) @test(sake::guests loaddx::the_default_host_matches_windows) @test(sake::guests loaddmo::the_default_host_matches_windows) @test(every_named_dll_has_a_rule_and_a_closure)
#[must_use]
pub fn named_rule(stem: &str) -> Option<Left> {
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
pub(super) fn answer(left: Left, loaded: impl Fn(Witness) -> Option<bool>) -> Result<Option<WinError>, Kernel32Case> {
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

#[cfg(kani)]
mod proofs;
