/*
 * メニューの行の項目の灰色 (MF_GRAYED) と選べない (MF_DISABLED) の一方だけの状態を問うゲスト。
 *
 * 同じ名前の項目を四つ並べ、WM_UAHDRAWMENUITEM の状態の語と、項目の長方形の画素がどの項目と同じかを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

#define CLASS_NAME "SakeMenuGray"
#define ITEMS 4
#define ACROSS 80
#define DOWN 24

typedef struct {
    DWORD size;
    int cx;
    int cy;
    unsigned short planes;
    unsigned short bits;
    DWORD compression;
    DWORD image;
    int xppm;
    int yppm;
    DWORD used;
    DWORD important;
    DWORD colors[1];
} BITMAPINFO1;

IMPORT HMENU WINAPI CreateMenu(void);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, LPCSTR text);
IMPORT BOOL WINAPI GetMenuItemRect(HWND hwnd, HMENU menu, UINT item, RECT *rect);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT HANDLE WINAPI GetWindowDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HANDLE dc);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT HANDLE WINAPI CreateDIBSection(HANDLE dc, const BITMAPINFO1 *info, UINT usage, void **bits, HANDLE section, DWORD offset);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE object);
IMPORT BOOL WINAPI BitBlt(HANDLE to, int x, int y, int cx, int cy, HANDLE from, int from_x, int from_y, DWORD rop);
IMPORT BOOL WINAPI GdiFlush(void);

static int drawn;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static LRESULT WINAPI proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    if (message == 0x0092u && !drawn) {
        const DWORD *words = (const DWORD *)lparam;
        put_value("draw position", words[15]);
        put_value(" state", words[4]);
        put("\r\n");
    }
    return DefWindowProcA(hwnd, message, wparam, lparam);
}

void entry(void) {
    static const UINT FLAGS[ITEMS] = {0, 1, 3, 2};
    static DWORD shot[ITEMS][DOWN * ACROSS];
    HINSTANCE module = GetModuleHandleA(NULL);
    static WNDCLASSA wc;
    static DWORD *bits;
    static BITMAPINFO1 info = {40, ACROSS, -DOWN, 1, 32, 0, 0, 0, 0, 0, 0, {0}};
    HMENU bar;
    HWND window;
    HANDLE dc;
    HANDLE memory;
    int i;
    int j;
    int k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("menugray: start\r\n");
    wc.proc = proc;
    wc.instance = module;
    wc.background = (HANDLE)16;
    wc.class_name = CLASS_NAME;
    RegisterClassA(&wc);
    bar = CreateMenu();
    for (i = 0; i < ITEMS; i++) {
        AppendMenuA(bar, FLAGS[i], 100u + (UINT)i, "Gray");
    }
    for (i = 0; i < ITEMS; i++) {
        put_value("state", GetMenuState(bar, (UINT)i, 0x400u));
        put("\r\n");
    }
    window = CreateWindowExA(8, CLASS_NAME, "Menu", 0x00CF0000u, 40, 40, 420, 200, NULL, bar, module, NULL);
    ShowWindow(window, 10);
    UpdateWindow(window);
    drawn = 1;
    dc = GetWindowDC(window);
    memory = CreateCompatibleDC(dc);
    SelectObject(memory, CreateDIBSection(NULL, &info, 0, (void **)&bits, NULL, 0));
    for (i = 0; i < ITEMS; i++) {
        RECT item;
        RECT whole;
        GetMenuItemRect(window, bar, (UINT)i, &item);
        GetWindowRect(window, &whole);
        put_value("item width", (DWORD)(item.right - item.left));
        put_value(" height", (DWORD)(item.bottom - item.top));
        put("\r\n");
        BitBlt(memory, 0, 0, ACROSS, DOWN, dc, item.left - whole.left, item.top - whole.top, 0x00CC0020u);
        GdiFlush();
        for (k = 0; k < DOWN * ACROSS; k++) {
            int x = k % ACROSS;
            int y = k / ACROSS;
            shot[i][k] = x < item.right - item.left && y < item.bottom - item.top ? bits[k] & 0xFFFFFFu : 0;
        }
    }
    ReleaseDC(window, dc);
    for (i = 0; i < ITEMS; i++) {
        for (j = i + 1; j < ITEMS; j++) {
            int same = 1;
            for (k = 0; same && k < DOWN * ACROSS; k++) {
                same = shot[i][k] == shot[j][k];
            }
            put_value("pair", (DWORD)(i * 16 + j));
            put_value(" same", (DWORD)same);
            put("\r\n");
        }
    }
    put("menugray: end\r\n");
    ExitProcess(42);
}
