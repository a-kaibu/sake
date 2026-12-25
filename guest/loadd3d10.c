/*
 * d3d10.dll と d3d10_1.dll を名前で読み込んだ直後の最後のエラーと、一緒に読み込まれる DLL。測り方と行の読み方は guest/loadset.h。
 */
#include "out.h"

/* 初めの二つが測る DLL、後は guest/loaddx.c の一覧。 */
static const char *const NAMES[] = {
    "d3d10.dll", "d3d10_1.dll", "d2d1.dll", "dwrite.dll", "d3d8.dll", "d3dx9_35.dll", "d3dx9_43.dll", "ksproxy.ax", "ksuser.dll", "msdmo.dll", "olepro32.dll", "advapi32.dll",
    "avrt.dll", "combase.dll", "comctl32.dll", "d3d11.dll", "d3d9.dll", "ddraw.dll", "dinput.dll", "dinput8.dll", "dsound.dll", "dxgi.dll",
    "gdi32.dll", "gdiplus.dll", "hid.dll", "imm32.dll", "kernel.appcore.dll", "kernel32.dll", "mpr.dll", "msacm32.dll", "msvfw32.dll", "ole32.dll",
    "oleaut32.dll", "psapi.dll", "quartz.dll", "shcore.dll", "shell32.dll", "shlwapi.dll", "user32.dll", "usp10.dll", "uxtheme.dll", "version.dll",
    "winhttp.dll", "winmm.dll", "ws2_32.dll", "wtsapi32.dll",
};
#define MEASURED 2u
#define ENDING "loadd3d10: end\r\n"

static const char *const BESIDE[] = {
    "advapi32.dll", "avrt.dll", "bcrypt.dll", "bcryptprimitives.dll", "cfgmgr32.dll", "combase.dll", "coremessaging.dll", "crypt32.dll",
    "cryptbase.dll", "d2d1.dll", "d3d10.dll", "d3d10_1.dll", "d3d10_1core.dll", "d3d10core.dll", "d3d10warp.dll", "d3d11.dll", "d3d8.dll", "d3d8thk.dll", "d3dcompiler_47.dll", "d3dscache.dll", "d3dx9_35.dll", "d3dx9_43.dll",
    "devobj.dll", "dwmapi.dll", "dwrite.dll", "dxcore.dll", "dxgi.dll", "gdi32.dll", "gdi32full.dll", "imm32.dll", "kernel.appcore.dll", "ksproxy.ax",
    "ksuser.dll", "msdmo.dll", "msvcp_win.dll", "msvcrt.dll", "ole32.dll", "oleaut32.dll", "olepro32.dll", "powrprof.dll", "profapi.dll", "psapi.dll",
    "rpcrt4.dll", "sechost.dll", "setupapi.dll", "shcore.dll", "shell32.dll", "shlwapi.dll", "ucrtbase.dll", "umpdc.dll", "user32.dll", "uxtheme.dll",
    "version.dll", "win32u.dll", "windows.storage.dll", "windowscodecs.dll", "winmm.dll", "wintrust.dll", "wldp.dll",
};

#include "loadset.h"
