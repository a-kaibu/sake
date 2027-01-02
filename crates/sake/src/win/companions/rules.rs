//! 関数の表のある DLL を名前で読み込んだ直後の、最後のエラーの決まり方の表。DLL を足すと、ここも書かないとビルドできない。

use sake_kernel32_core::ledger::left::{Left, Witness};

use crate::win::WinError;
use crate::win::api::Dll;

/// `dll` を読み込んだ後の最後のエラーの決まり方。
///
/// # 契約
/// - 後: 808 で測った決まり方。kernel32 はどのプロセスにもあるので変えない。sfc も変えない @test(sake::guests instcalls::the_default_host_matches_windows) @test(sake::guests loadpairs::the_default_host_matches_windows) @test(sake::guests loadd2d::the_default_host_matches_windows) @test(sake::guests loadcdlg::the_default_host_matches_windows) @test(sake::guests loadwic::the_default_host_matches_windows) @test(sake::guests loadd3dc::the_default_host_matches_windows) @test(sake::guests loadd12set::the_default_host_matches_windows) @test(sake::guests loadimg::the_default_host_matches_windows) @test(sake::guests loadaudio::the_default_host_matches_windows) @test(sake::guests loadnet::the_default_host_matches_windows) @test(sake::guests loaddns::the_default_host_matches_windows) @test(sake::guests loadx27::the_default_host_matches_windows) @test(sake::guests smallload::the_default_host_matches_windows) @test(sake::guests xinput::the_default_host_matches_windows) @test(sake::guests xinputoff::the_default_host_matches_windows) @test(sake::guests loadgl::the_default_host_matches_windows) @test(sake::guests loaddwm::the_default_host_matches_windows)
pub(super) const fn rule(dll: Dll) -> Left {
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
        // sake の表は互換層だけの関数。ntdll は常に読み込まれていて降りない。bcryptprimitives・userenv・dbghelp は測っていない。
        Dll::Sake | Dll::Sakecomctl32 | Dll::Sakequartz | Dll::Sakeshell32 | Dll::Sakeuser32 | Dll::Sakenet | Dll::Bcryptprimitives | Dll::Userenv | Dll::Ntdll | Dll::Dbghelp => Left::Unmeasured,
    }
}
