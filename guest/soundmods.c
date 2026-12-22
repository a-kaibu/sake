/*
 * DirectSoundCreate・DirectSoundCreate8 で物を作った後に読み込まれている DLL (体験版 a3fd は DirectSoundCreate の後に ddraw を名前で読み込む)。
 *
 * 子は dsound を名前で読み込んでから作り、released の行では Release もする (guest/madeset.h)。COM は初期化しない。
 */
#include "out.h"
#include "user.h"
#include "ddraw.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef HRESULT(WINAPI *CREATEFN)(const GUID *device, void **object, void *outer);

#define COUNT_OF(list) (sizeof(list) / sizeof(list)[0])

static const char *const LABELS[] = {"DirectSoundCreate", "DirectSoundCreate8"};
#define RELEASES(which) 1
#define ENDING "soundmods: end\r\n"

static const char *const NAMES[] = {
    "advapi32.dll", "audioses.dll", "avrt.dll", "bcrypt.dll", "bcryptprimitives.dll", "cfgmgr32.dll", "clbcatq.dll", "combase.dll",
    "comctl32.dll", "coremessaging.dll", "crypt32.dll", "cryptbase.dll", "ddraw.dll", "devobj.dll", "dsound.dll", "dwmapi.dll",
    "dxcore.dll", "dxgi.dll", "gdi32.dll", "gdi32full.dll", "imm32.dll", "kernel.appcore.dll", "ksuser.dll", "mmdevapi.dll",
    "msacm32.dll", "msasn1.dll", "msctf.dll", "msdmo.dll", "msvcp_win.dll", "msvcrt.dll", "mswsock.dll", "ntmarta.dll", "ole32.dll",
    "oleaut32.dll", "powrprof.dll", "profapi.dll", "propsys.dll", "resampledmo.dll", "resourcepolicyclient.dll", "rmclient.dll",
    "rpcrt4.dll", "sechost.dll", "setupapi.dll", "shcore.dll", "shell32.dll", "shlwapi.dll", "textinputframework.dll",
    "twinapi.appcore.dll", "ucrtbase.dll", "umpdc.dll", "user32.dll", "uxtheme.dll", "version.dll", "win32u.dll",
    "windows.storage.dll", "winmm.dll", "winmmbase.dll", "winsta.dll", "wintrust.dll", "wintypes.dll", "wldp.dll",
};

static HRESULT make(DWORD which, void **object) {
    CREATEFN create = (CREATEFN)GetProcAddress(LoadLibraryA("dsound.dll"), LABELS[which]);
    return create(NULL, object, NULL);
}

static void finish(void) {
}

#include "madeset.h"
