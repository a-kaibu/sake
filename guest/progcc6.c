/*
 * Common-Controls 6 の manifest があり comctl32 を import しない実行ファイルの、ダイアログの msctls_progress32 (7-Zip の
 * アンインストーラーとインストーラー)。comctl32 が読み込まれる時、子の様式と大きさ、位置 0 と 50 の棒の画素を書く。
 */
#include "out.h"
#include "user.h"
#include "gdi.h"
#include "rows.h"

typedef long(WINAPI *DLGPROC)(HWND, UINT, WPARAM, LPARAM);
IMPORT HWND WINAPI CreateDialogParamA(HANDLE instance, LPCSTR name, HWND parent, DLGPROC proc, LPARAM param);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *name, int room);
IMPORT HWND WINAPI GetDlgItem(HWND dialog, int id);
IMPORT COLORREF WINAPI GetPixel(HDC dc, int x, int y);

IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);

#define PBM_SETPOS 0x402u
#define PBM_GETPOS 0x408u

static long WINAPI proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    (void)hwnd;
    (void)wparam;
    (void)lparam;
    return message == 0x110;
}

static void pixels(const char *name, HWND bar) {
    static DWORD buffer[400 * 24];
    RECT client;
    HDC dc;
    int x, y;
    GetClientRect(bar, &client);
    UpdateWindow(bar);
    dc = GetDC(bar);
    for (y = 0; y < client.bottom && y < 24; y++) {
        for (x = 0; x < client.right && x < 400; x++) {
            buffer[y * client.right + x] = GetPixel(dc, x, y);
        }
    }
    ReleaseDC(bar, dc);
    line(name, (DWORD)client.right);
    line("height", (DWORD)client.bottom);
    rows(name, buffer, client.right, client.right < 400 ? client.right : 400, client.bottom < 24 ? client.bottom : 24);
}

void entry(void) {
    HWND dialog, bar;
    char name[64];
    RECT window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("before", GetModuleHandleA("comctl32.dll") != NULL);
    dialog = CreateDialogParamA(GetModuleHandleA(NULL), (LPCSTR)100, NULL, proc, 0);
    line("dialog", dialog != NULL);
    line("after", GetModuleHandleA("comctl32.dll") != NULL);
    bar = GetDlgItem(dialog, 101);
    line("bar", bar != NULL);
    if (bar == NULL) {
        ExitProcess(42);
    }
    name[0] = 0;
    GetClassNameA(bar, name, sizeof name);
    put("class=");
    put(name);
    put("\r\n");
    line("style", (DWORD)GetWindowLongA(bar, -16));
    line("ex", (DWORD)GetWindowLongA(bar, -20));
    GetWindowRect(bar, &window);
    line("width", (DWORD)(window.right - window.left));
    ShowWindow(dialog, 5);
    UpdateWindow(dialog);
    pixels("empty", bar);
    SendMessageA(bar, PBM_SETPOS, 50, 0);
    line("pos", (DWORD)SendMessageA(bar, PBM_GETPOS, 0, 0));
    pixels("half", bar);
    ExitProcess(42);
}
