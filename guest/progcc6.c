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

IMPORT DWORD WINAPI GetTickCount(void);
IMPORT void WINAPI Sleep(DWORD ms);

IMPORT HANDLE WINAPI OpenThemeData(HWND hwnd, const unsigned short *classes);
IMPORT LONG WINAPI CloseThemeData(HANDLE theme);
IMPORT LONG WINAPI DrawThemeBackground(HANDLE theme, HDC dc, int part, int state, const RECT *rect, const RECT *clip);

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

/* 版 6 の棒は 500 ms かけて伸びる。伸び終わって光が流れ始める前 (伸び終わりから 1 秒) まで、届くメッセージを配る。 */
static void settle(void) {
    DWORD start = GetTickCount();
    MSG msg;
    while (GetTickCount() - start < 700) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&msg);
        }
        Sleep(10);
    }
}

/* 棒の枠 (部品 1)・塗り (5)・光 (8)・明るくする絵 (7) を高さ 10 から 24 と、それより高い 25・26・28・32・40・48 で黒の地に描き、行ごとの要約 (FNV-1a) を書く。 */
static void parts(void) {
    static const unsigned short PROGRESS[] = {'P', 'r', 'o', 'g', 'r', 'e', 's', 's', 0};
    static const struct {
        const char *name;
        int part, width;
    } PARTS[] = {{"light", 8, 127}, {"pulse", 7, 137}, {"frame", 1, 137}, {"fill", 5, 137}};
    BITMAPINFOHEADER info = {40, 160, -48, 1, 32, 0, 0, 0, 0, 0, 0};
    DWORD *bits = NULL;
    HDC memory = CreateCompatibleDC(NULL);
    HANDLE theme = OpenThemeData(NULL, PROGRESS);
    static const int TALL[] = {25, 26, 28, 32, 40, 48};
    int p, at, tall, x, y;
    SelectObject(memory, CreateDIBSection(NULL, &info, 0, (LPVOID *)&bits, NULL, 0));
    for (p = 0; p < 4; p++) {
        for (at = 0; at < 15 + 6; at++) {
            tall = at < 15 ? 10 + at : TALL[at - 15];
            RECT rect = {0, 0, PARTS[p].width, tall};
            GdiFlush();
            for (x = 0; x < 160 * 48; x++) {
                bits[x] = 0;
            }
            line(PARTS[p].name, (DWORD)DrawThemeBackground(theme, memory, PARTS[p].part, 1, &rect, NULL));
            line("tall", (DWORD)tall);
            GdiFlush();
            for (y = 0; y < tall; y++) {
                DWORD hash = 0x811C9DC5u;
                for (x = 0; x < PARTS[p].width; x++) {
                    hash = (hash ^ (bits[y * 160 + x] & 0xFFFFFFu)) * 0x01000193u;
                }
                line(PARTS[p].name, hash);
            }
        }
    }
    CloseThemeData(theme);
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
    settle();
    line("pos", (DWORD)SendMessageA(bar, PBM_GETPOS, 0, 0));
    pixels("half", bar);
    parts();
    ExitProcess(42);
}
