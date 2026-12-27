/*
 * 見えている Static の文字を SetWindowTextA で書き換えたときの、親が受ける問い合わせと、画素がその場で描き直されるか
 * (7-Zip の 7zG.exe の展開の窓の、右寄せの欄)。画素の値はフォントのラスタで変わるので、「描き直す前と違う」と「全部描き直した後と
 * 同じ」だけを書く。
 */
#include "winlog.h"
#include "gdi.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);
IMPORT BOOL WINAPI GetUpdateRect(HWND hwnd, RECT *rect, BOOL erase);
IMPORT BOOL WINAPI SetWindowTextA(HWND hwnd, const char *text);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT COLORREF WINAPI GetPixel(HDC dc, int x, int y);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);

#define WM_CTLCOLORSTATIC 0x0138u
#define WIDE 90
#define TALL 20

static HINSTANCE module;
static HWND parent;

static LRESULT CALLBACK parent_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    name_first(hwnd);
    if (unlogged(msg, lparam)) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    if (msg == WM_CTLCOLORSTATIC) {
        indent();
        put_window("proc", hwnd);
        put_value(" msg", msg);
        put_value(" dc", wparam != 0);
        put_value(" control", (DWORD)GetDlgCtrlID((HWND)lparam));
        put("\r\n");
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    enter(hwnd, msg, wparam, lparam);
    leave(hwnd, msg, lparam, 0);
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void capture(HWND window, DWORD *pixels) {
    HDC dc = GetDC(window);
    int x, y;
    for (y = 0; y < TALL; y++) {
        for (x = 0; x < WIDE; x++) {
            pixels[y * WIDE + x] = GetPixel(dc, x, y);
        }
    }
    ReleaseDC(window, dc);
}

static int same(const DWORD *a, const DWORD *b) {
    int i;
    for (i = 0; i < WIDE * TALL; i++) {
        if (a[i] != b[i]) {
            return 0;
        }
    }
    return 1;
}

static void changed(const char *name, HWND window, const char *text) {
    static DWORD before[WIDE * TALL], at_once[WIDE * TALL], repainted[WIDE * TALL];
    RECT update;
    capture(window, before);
    logging = 1;
    call_begin(name);
    call_end(name, (DWORD)SetWindowTextA(window, text));
    logging = 0;
    put_value("pending", (DWORD)GetUpdateRect(window, &update, FALSE));
    put("\r\n");
    capture(window, at_once);
    put_value("differs", !same(before, at_once));
    put("\r\n");
    logging = 1;
    drain();
    logging = 0;
    InvalidateRect(window, NULL, TRUE);
    UpdateWindow(window);
    capture(window, repainted);
    put_value("repainted_same", same(at_once, repainted));
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc;
    HWND labels[3];
    static const DWORD STYLES[3] = {0x50000000u, 0x50000001u, 0x50020082u};
    static const char *NAMES[3] = {"left", "center", "right"};
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("staticset: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = parent_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = (HBRUSH)16;
    wc.menu_name = NULL;
    wc.class_name = "SakeStaticParent";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    parent = CreateWindowExA(0, "SakeStaticParent", "SakeStaticParent", 0x80000000u, 100, 60, 200, 150, NULL, NULL, module, NULL);
    watch(0, parent, "parent");
    watched_by_others = 1;
    for (i = 0; i < 3; i++) {
        labels[i] = CreateWindowExA(0, "STATIC", "Name", STYLES[i], 10, 10 + i * 30, WIDE, TALL, parent, (HMENU)(i + 1), module, NULL);
    }
    ShowWindow(parent, 5);
    UpdateWindow(parent);
    drain();
    for (i = 0; i < 3; i++) {
        changed(NAMES[i], labels[i], "Extracting");
        changed("shorter", labels[i], "ab");
        changed("same", labels[i], "ab");
        changed("empty", labels[i], "");
    }
    DestroyWindow(parent);
    put("staticset: end\r\n");
    ExitProcess(42);
}
