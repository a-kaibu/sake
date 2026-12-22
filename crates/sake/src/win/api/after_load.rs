//! 互換層の DLL を名前だけで初めて読み込んだ後の最後のエラー (kernel32 の `LoadLibraryA`)。

use super::Dll;
use crate::win::error::WinError;

/// 読み込んでいない DLL を名前だけで読み込んだ後の最後のエラー ([`Dll::error_after_load`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum AfterLoad {
    /// 変えない。
    Kept,
    /// この値にする。
    Set(WinError),
    /// この DLL がまだならこの値にし、読み込んであれば変えない (初期化で値を残す部分を、この DLL が先に読み込む)。
    Unless(Dll, WinError),
}

impl AfterLoad {
    /// gdi32 を import する d3dx9 の版: user32 がまだなら ERROR_SXS_KEY_NOT_FOUND (guest/loaddx43.golden・loaddx43u.golden)。
    pub(in crate::win) const D3DX9: AfterLoad = AfterLoad::Unless(Dll::User32, WinError::SXS_KEY_NOT_FOUND);

    /// 読み込む前に、読み込んであるかを見る DLL。
    ///
    /// # 契約
    /// - 拒む: 他の DLL によらなければ `None`
    /// - 後: [`AfterLoad::Unless`] の DLL @kani(load_error_with_user32)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Option<Dll>)]
    pub(in crate::win) const fn companion(self) -> Option<Dll> {
        match self {
            AfterLoad::Kept | AfterLoad::Set(_) => None,
            AfterLoad::Unless(dll, _) => Some(dll),
        }
    }

    /// 読み込む前に [`AfterLoad::companion`] を読み込んであるか `loaded` からの、書く最後のエラー (書かなければ `None`)。
    ///
    /// # 契約
    /// - 拒む: 変えないなら `None`
    /// - 後: 決まった値か、DLL がまだの `Unless` ならその値 @kani(load_error_with_user32) @test(sake::guests loaddx43::the_default_host_matches_windows) @test(sake::guests loadd3d12::the_default_host_matches_windows) @test(sake::guests loaddx43u::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Self, bool) -> Option<WinError>)]
    pub(in crate::win) const fn error(self, loaded: bool) -> Option<WinError> {
        match self {
            AfterLoad::Kept => None,
            AfterLoad::Set(error) => Some(error),
            AfterLoad::Unless(_, error) => if loaded { None } else { Some(error) },
        }
    }
}

impl Dll {
    /// 読み込んでいないこの DLL を名前だけで読み込んだ後の最後のエラー。Windows の wtsapi32 は初期化の途中で
    /// ERROR_FILE_NOT_FOUND を、xinput1_4 は ERROR_SXS_KEY_NOT_FOUND を、dwrite は ERROR_INSUFFICIENT_BUFFER を残し (guest/wtsnotif.golden の load.error、guest/xinput.golden、guest/loaddw.golden・loaddwu.golden)、usp10 と
    /// xinput9_1_0 は変えず (guest/loadusp.golden の bare、guest/xinputoff.golden)、d3dx9 は
    /// 一緒に読み込む user32 がまだなら ERROR_SXS_KEY_NOT_FOUND (guest/loaddx35.golden・loaddx35u.golden)、d3dcompiler_47 は
    /// d3d12 がまだなら 0 で、読み込んであれば変えない (guest/d3dload.golden・loadd3d12.golden)。他は 0 (guest/dynamic.golden)。
    ///
    /// # 契約
    /// - 後: usp10 と xinput9_1_0 は変えず、wtsapi32 は ERROR_FILE_NOT_FOUND、xinput1_4 は ERROR_SXS_KEY_NOT_FOUND、dwrite は ERROR_INSUFFICIENT_BUFFER、d3dx9 は user32 しだい、d3dcompiler_47 は d3d12 しだい、他は ERROR_SUCCESS @test(sake::guests xinput::the_default_host_matches_windows) @test(sake::guests xinputoff::the_default_host_matches_windows) @test(sake::guests loaddx35::the_default_host_matches_windows) @test(sake::guests loaddx35u::the_default_host_matches_windows) @test(sake::guests loadd3d12::the_default_host_matches_windows) @test(sake::guests d3dload::the_default_host_matches_windows) @test(sake::guests loadusp::the_default_host_matches_windows) @test(sake::guests wtsnotif::the_default_host_matches_windows) @test(sake::guests dynamic::the_default_host_matches_windows) @test(sake::guests loaddw::the_default_host_matches_windows) @test(sake::guests loaddwu::the_default_host_matches_windows) @test(sake::guests d2dload::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win) const fn error_after_load(self) -> AfterLoad {
        match self {
            Dll::Usp10 | Dll::Xinput9_1_0 => AfterLoad::Kept,
            Dll::Xinput1_4 => AfterLoad::Set(WinError::SXS_KEY_NOT_FOUND),
            Dll::D3dx9 => AfterLoad::D3DX9,
            Dll::D3dcompiler => AfterLoad::Unless(Dll::D3d12, WinError::SUCCESS),
            Dll::Dwrite => AfterLoad::Set(WinError::INSUFFICIENT_BUFFER),
            Dll::Wtsapi32 => AfterLoad::Set(WinError::FILE_NOT_FOUND),
            Dll::Advapi32 | Dll::Appcore | Dll::Comctl32 | Dll::D2d1 | Dll::D3d12 | Dll::D3d8 | Dll::D3d9 | Dll::Ddraw | Dll::Dinput | Dll::Dinput8 | Dll::Dsound | Dll::Gdi32 | Dll::Gdiplus | Dll::Imm32 | Dll::Kernel32 | Dll::Mpr | Dll::Msacm32 | Dll::Msvfw32 | Dll::Ole32
            | Dll::Oleaut32 | Dll::Quartz | Dll::Sake | Dll::Shell32 | Dll::Shlwapi | Dll::User32 | Dll::Uxtheme | Dll::Version | Dll::Winmm | Dll::Ws2_32 | Dll::Xinput1_3 => AfterLoad::Set(WinError::SUCCESS),
        }
    }
}
