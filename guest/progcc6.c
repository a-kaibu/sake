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

/* 棒の光 (部品 8) と明るくする絵 (部品 7) を、高さ 19 と 16 で、黒と白の地に描いた画素。 */
static void parts(void) {
    static const unsigned short PROGRESS[] = {'P', 'r', 'o', 'g', 'r', 'e', 's', 's', 0};
    static const int TALL[] = {19, 16};
    static const DWORD GROUNDS[] = {0u, 0xFFFFFFu};
    static const struct {
        const char *name;
        int part, width;
    } PARTS[] = {{"light", 8, 127}, {"pulse", 7, 137}};
    BITMAPINFOHEADER info = {40, 160, -24, 1, 32, 0, 0, 0, 0, 0, 0};
    DWORD *bits = NULL;
    HDC memory = CreateCompatibleDC(NULL);
    HANDLE theme = OpenThemeData(NULL, PROGRESS);
    int p, t, g, i;
    SelectObject(memory, CreateDIBSection(NULL, &info, 0, (LPVOID *)&bits, NULL, 0));
    for (p = 0; p < 2; p++) {
        for (t = 0; t < 2; t++) {
            for (g = 0; g < 2; g++) {
                RECT rect = {0, 0, PARTS[p].width, TALL[t]};
                GdiFlush();
                for (i = 0; i < 160 * 24; i++) {
                    bits[i] = GROUNDS[g];
                }
                line(PARTS[p].name, (DWORD)DrawThemeBackground(theme, memory, PARTS[p].part, 1, &rect, NULL));
                line("tall", (DWORD)TALL[t]);
                line("ground", GROUNDS[g]);
                GdiFlush();
                rows(PARTS[p].name, bits, 160, PARTS[p].width, TALL[t]);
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
