/*
 * CoCreateInstance で DirectSound・DirectSound8・FilterGraph を作った後に読み込まれている DLL (体験版 a3fd は FilterGraph を作った後に
 * DLL を名前で読み込む)。
 *
 * 子は CoInitialize の後にクラスを作り、released の行では Release と CoUninitialize もする (guest/madeset.h)。
 *
 * FilterGraph の released は書かない。実機では CoUninitialize から戻った後も別のスレッドが quartz などを降ろし続け、見る時で変わる。
 */
#include "out.h"
#include "user.h"
#include "ddraw.h"

IMPORT HRESULT WINAPI CoInitialize(LPVOID reserved);
IMPORT void WINAPI CoUninitialize(void);
IMPORT HRESULT WINAPI CoCreateInstance(const GUID *clsid, void *outer, DWORD context, const GUID *iid, void **object);

#define COUNT_OF(list) (sizeof(list) / sizeof(list)[0])

static const GUID IID_UNKNOWN = {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID CLASSES[] = {
    {0x47d4d946, 0x62e8, 0x11cf, {0x93, 0xbc, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}},
    {0x3901cc3f, 0x84b5, 0x4fa4, {0xba, 0x35, 0xaa, 0x81, 0x72, 0xb8, 0xa0, 0x9b}},
    {0xe436ebb3, 0x524f, 0x11ce, {0x9f, 0x53, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}},
};
static const char *const LABELS[] = {"dsound", "dsound8", "graph"};
#define RELEASES(which) ((which) != 2u)
#define ENDING "commods: end\r\n"

static const char *const NAMES[] = {
    "advapi32.dll", "avrt.dll", "bcrypt.dll", "bcryptprimitives.dll", "cfgmgr32.dll", "clbcatq.dll", "combase.dll", "comctl32.dll",
    "coremessaging.dll", "crypt32.dll", "cryptbase.dll", "d3d9.dll", "ddraw.dll", "devenum.dll", "devobj.dll", "dsound.dll", "dwmapi.dll",
    "dxcore.dll", "dxgi.dll", "gdi32.dll", "gdi32full.dll", "imm32.dll", "kernel.appcore.dll", "mfperfhelper.dll", "mmdevapi.dll", "msacm32.dll",
    "msctf.dll", "msdmo.dll", "msvcp_win.dll", "msvcrt.dll", "msvfw32.dll", "ntmarta.dll", "ole32.dll", "oleaut32.dll", "powrprof.dll", "propsys.dll",
    "psapi.dll", "quartz.dll", "resampledmo.dll", "rpcrt4.dll", "sechost.dll", "setupapi.dll", "shcore.dll", "shell32.dll", "shlwapi.dll",
    "textinputframework.dll", "ucrtbase.dll", "umpdc.dll", "user32.dll", "uxtheme.dll", "version.dll", "win32u.dll", "windows.storage.dll",
    "winmm.dll", "winmmbase.dll", "wintrust.dll", "wldp.dll", "ws2_32.dll",
};

static HRESULT make(DWORD which, void **object) {
    CoInitialize(NULL);
    return CoCreateInstance(&CLASSES[which], NULL, 1, &IID_UNKNOWN, object);
}

static void finish(void) {
    CoUninitialize();
}

#include "madeset.h"
