//! DLL と、一緒に読まれる DLL の表。

/// 一覧の、実行ファイルの次の三つ (実機でいつもこの順)。
pub const FIRST: [&str; 3] = ["ntdll", "kernel32", "kernelbase"];

/// 表の DLL と、それを読み込むと一緒に読み込まれる DLL (どちらも ".dll" を外した小文字。名前の順。どのプロセスにもある ntdll・kernel32・
/// kernelbase は書かない)。
pub static CLOSURES: &[(&str, &[&str])] = &[
    ("advapi32", &["msvcrt", "rpcrt4", "sechost"]),
    ("amstream", &[
        "advapi32", "combase", "crypt32", "dciman32", "ddraw", "dxcore", "dxgi", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt",
        "ole32", "oleaut32", "powrprof", "rpcrt4", "sechost", "ucrtbase", "umpdc", "user32", "win32u",
    ]),
    ("avifil32", &[
        "advapi32", "combase", "comctl32", "gdi32", "gdi32full", "imm32", "msacm32", "msvcp_win", "msvcrt", "msvfw32", "ole32", "rpcrt4",
        "sechost", "shell32", "ucrtbase", "user32", "win32u", "winmm",
    ]),
    ("avrt", &["sechost"]),
    ("bcrypt", &["sechost"]),
    ("bcryptprimitives", &[]),
    ("cabinet", &["ucrtbase"]),
    ("combase", &["rpcrt4", "ucrtbase"]),
    ("comctl32", &["advapi32", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "rpcrt4", "sechost", "ucrtbase", "user32", "win32u"]),
    ("comdlg32", &[
        "advapi32", "combase", "comctl32", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "rpcrt4", "sechost", "shcore", "shell32",
        "shlwapi", "ucrtbase", "user32", "win32u",
    ]),
    ("crypt32", &["ucrtbase"]),
    ("cryptbase", &[]),
    ("cryptsp", &[]),
    ("d2d1", &["msvcrt"]),
    ("d3d10", &["d3d10core", "d3d11", "dxgi", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "powrprof", "rpcrt4", "ucrtbase", "umpdc", "user32", "win32u"]),
    ("d3d10_1", &["d3d10_1core", "d3d11", "dxgi", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "powrprof", "rpcrt4", "ucrtbase", "umpdc", "user32", "win32u"]),
    ("d3d11", &["dxgi", "gdi32", "gdi32full", "imm32", "msvcp_win", "powrprof", "rpcrt4", "ucrtbase", "umpdc", "user32", "win32u"]),
    ("d3d12", &["msvcp_win", "ucrtbase"]),
    ("d3d8", &[
        "advapi32", "combase", "crypt32", "d3d8thk", "dwmapi", "dxcore", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "rpcrt4",
        "sechost", "ucrtbase", "user32", "win32u",
    ]),
    ("d3d9", &[
        "combase", "crypt32", "dwmapi", "dxcore", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "rpcrt4", "sechost", "ucrtbase",
        "user32", "version", "win32u",
    ]),
    ("d3dcompiler_47", &["cryptsp", "msvcp_win", "rpcrt4", "ucrtbase"]),
    ("d3dx9_35", &["advapi32", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "rpcrt4", "sechost", "ucrtbase", "user32", "win32u"]),
    ("d3dx9_43", &["advapi32", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "rpcrt4", "sechost", "ucrtbase", "user32", "win32u"]),
    ("dbghelp", &["combase", "msvcp_win", "oleaut32", "rpcrt4", "ucrtbase"]),
    ("ddraw", &[
        "crypt32", "dciman32", "dxcore", "dxgi", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "powrprof", "rpcrt4", "ucrtbase",
        "umpdc", "user32", "win32u",
    ]),
    ("dinput", &[
        "advapi32", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "rpcrt4", "sechost", "ucrtbase", "user32", "win32u", "winmm",
    ]),
    ("dinput8", &["advapi32", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "rpcrt4", "sechost", "ucrtbase", "user32", "win32u"]),
    ("dnsapi", &["dsparse", "iphlpapi", "msvcrt", "nsi", "rpcrt4", "sechost", "ucrtbase"]),
    ("dsound", &[
        "advapi32", "cfgmgr32", "combase", "msdmo", "msvcp_win", "msvcrt", "oleaut32", "powrprof", "resampledmo", "rpcrt4", "sechost",
        "shcore", "ucrtbase", "umpdc", "winmmbase",
    ]),
    ("dwmapi", &["combase", "gdi32", "gdi32full", "imm32", "msvcp_win", "rpcrt4", "ucrtbase", "user32", "win32u"]),
    ("dwrite", &["bcryptprimitives", "msvcp_win", "rpcrt4", "ucrtbase"]),
    ("dxgi", &["gdi32", "gdi32full", "imm32", "msvcp_win", "powrprof", "rpcrt4", "ucrtbase", "umpdc", "user32", "win32u"]),
    ("gdi32", &["gdi32full", "imm32", "msvcp_win", "ucrtbase", "user32", "win32u"]),
    ("gdiplus", &["combase", "gdi32", "gdi32full", "imm32", "msvcp_win", "rpcrt4", "ucrtbase", "user32", "win32u"]),
    ("glu32", &[
        "advapi32", "combase", "dxcore", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "opengl32", "rpcrt4", "sechost",
        "ucrtbase", "user32", "win32u",
    ]),
    ("hid", &["msvcrt"]),
    ("imagehlp", &["ucrtbase"]),
    ("imm32", &["gdi32", "gdi32full", "msvcp_win", "ucrtbase", "user32", "win32u"]),
    ("iphlpapi", &["ucrtbase"]),
    ("kernel.appcore", &["msvcrt"]),
    ("ksproxy.ax", &[
        "advapi32", "combase", "crypt32", "d3d9", "dwmapi", "dxcore", "gdi32", "gdi32full", "imm32", "ksuser", "msvcp_win", "msvcrt",
        "ole32", "oleaut32", "rpcrt4", "sechost", "setupapi", "shcore", "ucrtbase", "user32", "version", "win32u",
    ]),
    ("ksuser", &["combase", "rpcrt4", "sechost", "ucrtbase"]),
    ("mfplat", &["bcryptprimitives", "combase", "msvcp_win", "rpcrt4", "rtworkq", "shcore", "ucrtbase"]),
    ("mpr", &[]),
    ("msacm32", &["ucrtbase"]),
    ("msdmo", &["advapi32", "combase", "msvcrt", "rpcrt4", "sechost", "ucrtbase"]),
    ("msimg32", &["gdi32", "gdi32full", "imm32", "msvcp_win", "ucrtbase", "user32", "win32u"]),
    ("msvcrt", &[]),
    ("msvfw32", &[
        "advapi32", "comctl32", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "rpcrt4", "sechost", "shell32", "ucrtbase",
        "user32", "win32u", "winmm",
    ]),
    ("mswsock", &["rpcrt4", "ucrtbase", "ws2_32"]),
    ("ncrypt", &["ntasn1", "sechost"]),
    ("netapi32", &["msvcrt"]),
    ("ole32", &["combase", "gdi32", "gdi32full", "imm32", "msvcp_win", "rpcrt4", "ucrtbase", "user32", "win32u"]),
    ("oleaut32", &["combase", "msvcp_win", "rpcrt4", "ucrtbase"]),
    ("oledlg", &[
        "advapi32", "combase", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "ole32", "rpcrt4", "sechost", "ucrtbase", "user32",
        "win32u",
    ]),
    ("olepro32", &[
        "advapi32", "combase", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "ole32", "oleaut32", "rpcrt4", "sechost", "ucrtbase",
        "user32", "win32u",
    ]),
    ("opengl32", &[
        "advapi32", "combase", "dxcore", "gdi32", "gdi32full", "glu32", "imm32", "msvcp_win", "msvcrt", "rpcrt4", "sechost",
        "ucrtbase", "user32", "win32u",
    ]),
    ("psapi", &[]),
    ("quartz", &[
        "advapi32", "bcrypt", "combase", "gdi32", "gdi32full", "imm32", "mfperfhelper", "msvcp_win", "msvcrt", "ole32", "oleaut32",
        "rpcrt4", "sechost", "shcore", "shlwapi", "ucrtbase", "user32", "win32u", "winmm", "ws2_32",
    ]),
    ("riched20", &[
        "advapi32", "gdi32", "gdi32full", "imm32", "msls31", "msvcp_win", "msvcrt", "rpcrt4", "sechost", "ucrtbase", "user32", "usp10",
        "win32u",
    ]),
    ("riched32", &[
        "advapi32", "gdi32", "gdi32full", "imm32", "msls31", "msvcp_win", "msvcrt", "riched20", "rpcrt4", "sechost", "ucrtbase", "user32",
        "usp10", "win32u",
    ]),
    ("rpcrt4", &[]),
    ("rsaenh", &[]),
    ("setupapi", &["msvcrt"]),
    ("shcore", &["ucrtbase"]),
    ("shell32", &["gdi32", "gdi32full", "imm32", "msvcp_win", "ucrtbase", "user32", "win32u"]),
    ("shlwapi", &["ucrtbase"]),
    ("urlmon", &[
        "advapi32", "combase", "gdi32", "gdi32full", "iertutil", "imm32", "msvcp_win", "msvcrt", "netutils", "rpcrt4", "sechost", "shell32",
        "srvcli", "ucrtbase", "user32", "win32u", "windows.storage",
    ]),
    ("user32", &["gdi32", "gdi32full", "imm32", "msvcp_win", "ucrtbase", "win32u"]),
    ("usp10", &[]),
    ("uxtheme", &["combase", "gdi32", "gdi32full", "imm32", "msvcp_win", "rpcrt4", "ucrtbase", "user32", "win32u"]),
    ("version", &["msvcrt"]),
    ("wbemcomn", &["msvcrt"]),
    ("windowscodecs", &["combase", "rpcrt4", "ucrtbase"]),
    ("winhttp", &["sechost", "ucrtbase"]),
    ("wininet", &["ucrtbase"]),
    ("winmm", &["ucrtbase"]),
    ("winspool.drv", &["cfgmgr32", "combase", "rpcrt4", "shcore", "ucrtbase"]),
    ("wintrust", &["crypt32", "msasn1", "msvcrt", "rpcrt4", "ucrtbase"]),
    ("ws2_32", &["rpcrt4", "ucrtbase"]),
    ("wsock32", &["msvcrt", "rpcrt4", "ucrtbase", "ws2_32"]),
    ("wtsapi32", &["combase", "crypt32", "msvcrt", "rpcrt4", "sspicli", "ucrtbase"]),
    ("x3daudio1_7", &["gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "ucrtbase", "user32", "win32u"]),
    ("xaudio2_7", &[
        "advapi32", "combase", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "ole32", "rpcrt4", "sechost", "ucrtbase", "user32",
        "win32u", "winmm",
    ]),
    ("xaudio2_8", &[]),
    ("xaudio2_9", &["avrt", "combase", "mmdevapi", "msvcp_win", "rpcrt4", "sechost", "shcore", "ucrtbase"]),
    ("xinput1_3", &["advapi32", "msvcrt", "rpcrt4", "sechost", "setupapi"]),
    ("xinput1_4", &["cfgmgr32", "combase", "devobj", "gdi32", "gdi32full", "imm32", "msvcp_win", "msvcrt", "rpcrt4", "ucrtbase", "user32", "win32u"]),
    ("xinput9_1_0", &["msvcrt"]),
];

/// 表の DLL `stem` と一緒に読み込まれる DLL。
///
/// # 契約
/// - 拒む: 測っていない DLL は `None`
/// - 後: 測った集まり @test(the_closures_are_sorted_and_name_real_modules)
#[must_use]
pub fn closure(stem: &str) -> Option<&'static [&'static str]> {
    let at = CLOSURES.binary_search_by_key(&stem, |(name, _)| *name).ok()?;
    CLOSURES.get(at).map(|(_, loads)| *loads)
}
