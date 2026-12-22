/*
 * 関数を一つ呼んだ後に読み込まれている DLL (体験版 9ecf は ImageList_Read と DragAcceptFiles の後に ddraw を名前で読み込む)。
 *
 * 子は、呼ぶ関数の DLL だけを名前で読み込んでから呼ぶ (guest/madeset.h)。window は隠れたウィンドウを作るだけで、DragAcceptFiles は
 * 同じウィンドウに TRUE で呼ぶ。ImageList_Read の流れは guest/liststream.h の小さな並び。made は答えが 0 でないか (OleInitialize と
 * CreateStreamOnHGlobal は HRESULT)。
 */
#include "out.h"
#include "user.h"
#include "ddraw.h"
#include "liststream.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT HANDLE WINAPI GlobalAlloc(UINT flags, DWORD size);

typedef HANDLE(WINAPI *READFN)(Stream *stream);
typedef void(WINAPI *CONTROLSFN)(void);
typedef HRESULT(WINAPI *OLEFN)(void *reserved);
typedef HRESULT(WINAPI *STREAMFN)(HANDLE memory, BOOL release, void **made);
typedef ATOM(WINAPI *CLASSFN)(const WNDCLASSA *wc);
typedef HWND(WINAPI *WINDOWFN)(DWORD ex, LPCSTR name, LPCSTR title, DWORD style, int x, int y, int width, int height, HWND parent, HMENU menu, HINSTANCE module, LPVOID data);
typedef void(WINAPI *DRAGFN)(HWND hwnd, BOOL accept);

#define COUNT_OF(list) (sizeof(list) / sizeof(list)[0])

enum { READ_LIST, CONTROLS, OLE, STREAM, WINDOW, DRAG };
static const char *const LABELS[] = {"ImageList_Read", "InitCommonControls", "OleInitialize", "CreateStreamOnHGlobal", "window", "DragAcceptFiles"};
#define RELEASES(which) 0
#define ENDING "deedmods: end\r\n"

static const char *const NAMES[] = {
    "advapi32.dll", "bcrypt.dll", "bcryptprimitives.dll", "cfgmgr32.dll", "clbcatq.dll", "combase.dll", "comctl32.dll",
    "coremessaging.dll", "crypt32.dll", "cryptbase.dll", "ddraw.dll", "devobj.dll", "dui70.dll", "duser.dll", "dwmapi.dll", "dxcore.dll",
    "dxgi.dll", "gdi32.dll", "gdi32full.dll", "gdiplus.dll", "imm32.dll", "kernel.appcore.dll", "msasn1.dll", "msctf.dll",
    "msvcp_win.dll", "msvcrt.dll", "ntmarta.dll", "oleacc.dll", "ole32.dll", "oleaut32.dll", "powrprof.dll", "profapi.dll", "propsys.dll",
    "rpcrt4.dll", "sechost.dll", "setupapi.dll", "shcore.dll", "shell32.dll", "shlwapi.dll", "sspicli.dll", "textinputframework.dll",
    "textshaping.dll", "twinapi.appcore.dll", "ucrtbase.dll", "umpdc.dll", "user32.dll", "uxtheme.dll", "version.dll", "win32u.dll",
    "windows.storage.dll", "windowscodecs.dll", "winmm.dll", "wintrust.dll", "wintypes.dll", "wldp.dll",
};

static HWND window(void) {
    HANDLE user = LoadLibraryA("user32.dll");
    WNDCLASSA wc = {0};
    wc.proc = (WNDPROC)GetProcAddress(user, "DefWindowProcA");
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeDeedMods";
    ((CLASSFN)GetProcAddress(user, "RegisterClassA"))(&wc);
    return ((WINDOWFN)GetProcAddress(user, "CreateWindowExA"))(0, "SakeDeedMods", "SakeDeedMods", 0x02CF0000u, -448, -180, 640, 480, NULL, NULL, wc.instance, NULL);
}

static HRESULT make(DWORD which, void **object) {
    HWND hwnd;
    HANDLE shell;
    switch (which) {
    case READ_LIST:
        whole(&SMALL, 32);
        return ((READFN)GetProcAddress(LoadLibraryA("comctl32.dll"), "ImageList_Read"))(&stream) != NULL;
    case CONTROLS:
        ((CONTROLSFN)GetProcAddress(LoadLibraryA("comctl32.dll"), "InitCommonControls"))();
        return TRUE;
    case OLE:
        return ((OLEFN)GetProcAddress(LoadLibraryA("ole32.dll"), "OleInitialize"))(NULL);
    case STREAM:
        return ((STREAMFN)GetProcAddress(LoadLibraryA("ole32.dll"), "CreateStreamOnHGlobal"))(GlobalAlloc(2, 64), TRUE, object);
    case WINDOW:
        return window() != NULL;
    default:
        shell = LoadLibraryA("shell32.dll");
        hwnd = window();
        ((DRAGFN)GetProcAddress(shell, "DragAcceptFiles"))(hwnd, TRUE);
        return hwnd != NULL;
    }
}

static void finish(void) {
}

#include "madeset.h"
