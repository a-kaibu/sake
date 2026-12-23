/*
 * 遅れて DLL を読み込む関数を、その関数の DLL だけを名前で読み込んでから初めて呼んだ後の、最後のエラーと読み込まれている DLL
 * (guest/madeset.h)。最後のエラーを 1234 にしてから呼び、made はその後の最後のエラー。
 *
 * stream は SHCreateMemStream、walk は PathRemoveFileSpecA で、streamcom は combase を、walkuser は user32 を先に読み込む。
 * title と empty は名前のある道筋と空の道筋の GetFileTitleW、page は CreatePropertySheetPageA と DestroyPropertySheetPage。
 * dialog は comctl32 と combase の後の comdlg32 の読み込み。
 */
#include "out.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef long HRESULT;
typedef void *(WINAPI *STREAMFN)(const void *from, DWORD size);
typedef BOOL(WINAPI *WALKFN)(char *path);
typedef short(WINAPI *TITLEFN)(const unsigned short *file, unsigned short *title, unsigned short size);
typedef void *(WINAPI *PAGEFN)(const DWORD *page);
typedef BOOL(WINAPI *DONEFN)(void *page);

#define COUNT_OF(list) (sizeof(list) / sizeof(list)[0])

enum { STREAM, STREAMCOM, WALK, WALKUSER, TITLE, EMPTY, PAGE, DIALOG };
static const char *const LABELS[] = {"stream", "streamcom", "walk", "walkuser", "title", "empty", "page", "dialog"};
#define RELEASES(which) 0
#define ENDING "delaymods: end\r\n"

static const char *const NAMES[] = {
    "advapi32.dll", "bcrypt.dll", "bcryptprimitives.dll", "cfgmgr32.dll", "clbcatq.dll", "combase.dll", "comctl32.dll", "comdlg32.dll",
    "coremessaging.dll", "crypt32.dll", "cryptbase.dll", "devobj.dll", "dwmapi.dll", "edputil.dll", "gdi32.dll", "gdi32full.dll", "iertutil.dll",
    "imm32.dll", "kernel.appcore.dll", "mpr.dll", "msasn1.dll", "msctf.dll", "msvcp_win.dll", "msvcrt.dll", "netutils.dll", "ntmarta.dll",
    "ole32.dll", "oleaut32.dll", "powrprof.dll", "profapi.dll", "propsys.dll", "rpcrt4.dll", "sechost.dll", "setupapi.dll", "shcore.dll",
    "shell32.dll", "shlwapi.dll", "srvcli.dll", "sspicli.dll", "textinputframework.dll", "textshaping.dll", "twinapi.appcore.dll", "ucrtbase.dll",
    "umpdc.dll", "urlmon.dll", "user32.dll", "uxtheme.dll", "version.dll", "virtdisk.dll", "win32u.dll", "windows.storage.dll",
    "windowscodecs.dll", "wintrust.dll", "wintypes.dll", "wldp.dll",
};

static void *function(LPCSTR module, LPCSTR name) {
    return GetProcAddress(LoadLibraryA(module), name);
}

static HRESULT make(DWORD which, void **object) {
    static const unsigned short NAME[] = {'C', ':', '\\', 'd', '\\', 'a', '.', 't', 'x', 't', 0};
    static const unsigned short NOTHING[] = {0};
    static char path[] = "C:\\d\\a.txt";
    static unsigned short title[16];
    static DWORD page[14];
    void *call;
    (void)object;
    switch (which) {
    case STREAM:
    case STREAMCOM:
        if (which == STREAMCOM) {
            LoadLibraryA("combase.dll");
        }
        call = function("shlwapi.dll", "SHCreateMemStream");
        SetLastError(1234);
        ((STREAMFN)call)("ab", 2);
        break;
    case WALK:
    case WALKUSER:
        if (which == WALKUSER) {
            LoadLibraryA("user32.dll");
        }
        call = function("shlwapi.dll", "PathRemoveFileSpecA");
        SetLastError(1234);
        ((WALKFN)call)(path);
        break;
    case TITLE:
    case EMPTY:
        call = function("comdlg32.dll", "GetFileTitleW");
        SetLastError(1234);
        ((TITLEFN)call)(which == TITLE ? NAME : NOTHING, title, 16);
        break;
    case DIALOG:
        LoadLibraryA("comctl32.dll");
        LoadLibraryA("combase.dll");
        SetLastError(1234);
        LoadLibraryA("comdlg32.dll");
        break;
    default:
        call = function("comctl32.dll", "CreatePropertySheetPageA");
        page[0] = 40;
        page[1] = 8;
        page[4] = (DWORD)"icon";
        page[5] = (DWORD)"title";
        SetLastError(1234);
        ((DONEFN)function("comctl32.dll", "DestroyPropertySheetPage"))(((PAGEFN)call)(page));
        break;
    }
    return (HRESULT)GetLastError();
}

static void finish(void) {
}

#include "madeset.h"
