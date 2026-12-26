/*
 * ncrypt を名前で読み込んだ直後の最後のエラーと、一緒に読み込まれる DLL。測り方と行の読み方は
 * guest/loadset.h。
 */
#include "out.h"

/* 初めの一つが測る DLL、後は guest/loadpairs.c と guest/loaddx.c と guest/loadd2d.c の一覧のうち、crypt32 か rpcrt4 を一緒に
   読み込むかが Windows の版で違うもの (d3d8・d3d9・ddraw・ksproxy.ax・shell32) を除いたもの。 */
static const char *const NAMES[] = {
    "ncrypt.dll",
    "crypt32.dll", "imagehlp.dll", "rpcrt4.dll",
    "advapi32.dll", "avrt.dll", "combase.dll", "comctl32.dll", "d2d1.dll", "d3d11.dll",
    "dinput.dll", "dinput8.dll", "dsound.dll", "dwrite.dll", "dxgi.dll", "gdi32.dll", "gdiplus.dll", "hid.dll", "imm32.dll",
    "kernel.appcore.dll", "kernel32.dll", "ksuser.dll", "mpr.dll", "msacm32.dll", "msdmo.dll", "msvfw32.dll", "ole32.dll",
    "oleaut32.dll", "olepro32.dll", "psapi.dll", "quartz.dll", "shcore.dll", "shlwapi.dll", "user32.dll", "usp10.dll",
    "uxtheme.dll", "version.dll", "winhttp.dll", "winmm.dll", "ws2_32.dll", "wtsapi32.dll",
};
#define MEASURED 1u
#define ENDING "loadncrypt: end\r\n"

static const char *const BESIDE[] = {
    "advapi32.dll", "bcrypt.dll", "bcryptprimitives.dll", "cfgmgr32.dll", "combase.dll", "crypt32.dll", "cryptbase.dll", "dbgcore.dll",
    "dbghelp.dll", "dhcpcsvc.dll", "dnsapi.dll", "dsparse.dll", "gdi32.dll", "gdi32full.dll", "imagehlp.dll", "imm32.dll", "iphlpapi.dll",
    "kernel.appcore.dll", "msasn1.dll", "msvcp_win.dll", "msvcrt.dll", "netutils.dll", "nsi.dll", "ntasn1.dll", "psapi.dll", "rpcrt4.dll",
    "sechost.dll", "sspicli.dll", "ucrtbase.dll", "user32.dll", "win32u.dll", "winnsi.dll", "wintrust.dll", "ws2_32.dll",
};

#include "loadset.h"
