/*
 * 他の DLL の後に dnsapi を名前で読み込んだ直後の最後のエラー。行の読み方は guest/loadset.h の after。一緒に読み込まれる DLL は Windows の
 * 版で違うので、ここでは尋ねない (sake の集まりは docs/measured/psapi.md の 808 のもの)。
 */
#include "out.h"

static const char *const NAMES[] = {
    "dnsapi.dll", "crypt32.dll", "imagehlp.dll", "rpcrt4.dll",
    "advapi32.dll", "avrt.dll", "combase.dll", "comctl32.dll", "d2d1.dll", "d3d11.dll", "d3d8.dll", "d3d9.dll",
    "ddraw.dll", "dinput.dll", "dinput8.dll", "dsound.dll", "dwrite.dll", "dxgi.dll", "gdi32.dll", "gdiplus.dll", "hid.dll", "imm32.dll",
    "kernel.appcore.dll", "kernel32.dll", "ksproxy.ax", "ksuser.dll", "mpr.dll", "msacm32.dll", "msdmo.dll", "msvfw32.dll", "ole32.dll",
    "oleaut32.dll", "olepro32.dll", "psapi.dll", "quartz.dll", "shcore.dll", "shell32.dll", "shlwapi.dll", "user32.dll", "usp10.dll",
    "uxtheme.dll", "version.dll", "winhttp.dll", "winmm.dll", "ws2_32.dll", "wtsapi32.dll",
};
#define MEASURED 1u
#define ENDING "loaddns: end\r\n"
#define AFTER_ONLY

#include "loadset.h"
