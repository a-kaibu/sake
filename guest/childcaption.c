/*
 * 題名の欄と大きさの枠とシステムメニューと縦のバーのある子のウィンドウ (user32)。
 *
 * Castle of the Winds がゲームの始めに作る本体の中の窓の形 (様式 0x46EC0000: WS_CHILD・WS_CLIPSIBLINGS・WS_CLIPCHILDREN・
 * WS_CAPTION・WS_VSCROLL・WS_SYSMENU・WS_THICKFRAME)。隠れた子を作り、届くメッセージ、長方形、システムメニューの項目、
 * 非クライアントの点の WM_NCHITTEST を書き、見せて届くメッセージと子の長方形の画素を行ごとに書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "winlog.h"

typedef struct {
    DWORD size;
    LONG width;
    LONG height;
    unsigned short planes;
    unsigned short bits;
    DWORD compression;
    DWORD image_size;
    LONG x_per_meter;
    LONG y_per_meter;
    DWORD used;
    DWORD important;
    DWORD colors[1];
} BITMAPINFO1;

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI SetScrollRange(HWND hwnd, int bar, int min, int max, BOOL redraw);
IMPORT int WINAPI SetScrollPos(HWND hwnd, int bar, int pos, BOOL redraw);
IMPORT int WINAPI GetScrollPos(HWND hwnd, int bar);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI SetWindowTextA(HWND hwnd, LPCSTR text);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT HANDLE WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HANDLE dc);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT HANDLE WINAPI CreateDIBSection(HANDLE dc, const BITMAPINFO1 *info, UINT usage, void **bits, HANDLE section, DWORD offset);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE object);
IMPORT BOOL WINAPI DeleteObject(HANDLE object);
IMPORT BOOL WINAPI DeleteDC(HANDLE dc);
IMPORT BOOL WINAPI BitBlt(HANDLE to, int x, int y, int cx, int cy, HANDLE from, int from_x, int from_y, DWORD rop);
IMPORT BOOL WINAPI GdiFlush(void);
IMPORT DWORD WINAPI GetTextColor(HANDLE dc);
IMPORT DWORD WINAPI GetBkColor(HANDLE dc);
IMPORT DWORD WINAPI SetTextColor(HANDLE dc, DWORD color);
IMPORT DWORD WINAPI SetBkColor(HANDLE dc, DWORD color);
IMPORT int WINAPI GetBkMode(HANDLE dc);
IMPORT HANDLE WINAPI GetCurrentObject(HANDLE dc, UINT kind);

IMPORT HMENU WINAPI GetSystemMenu(HWND hwnd, BOOL revert);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);

#define WIDTH 320

typedef struct {
    int x;
    int y;
    int cx;
    int cy;
} Item;

static const Item ITEM = {10, 10, 200, 120};

static void put_number(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_dec(int value) {
    char digits[12];
    int at = 11;
    digits[at] = 0;
    do {
        digits[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value != 0);
    put(&digits[at]);
}

/* 窓のクライアントの画素を写し、子の長方形を書く。 */
static void draw(HWND window) {
    static DWORD *bits;
    static HANDLE memory;
    static DWORD last[WIDTH];
    const Item *item = &ITEM;
    HANDLE dc = GetDC(window);
    int x;
    int y;
    if (memory == NULL) {
        BITMAPINFO1 info = {40, WIDTH, -170, 1, 32, 0, 0, 0, 0, 0, 0, {0}};
        memory = CreateCompatibleDC(dc);
        SelectObject(memory, CreateDIBSection(NULL, &info, 0, (void **)&bits, NULL, 0));
    }
    BitBlt(memory, 0, 0, WIDTH, 170, dc, 0, 0, 0x00CC0020u);
    GdiFlush();
    ReleaseDC(window, dc);
    put("draw\r\n");
    for (y = 0; y < item->cy; y++) {
        const DWORD *row = &bits[(item->y + y) * WIDTH + item->x];
        int equal = y != 0;
        for (x = 0; equal && x < item->cx; x++) {
            equal = (row[x] & 0xFFFFFFu) == last[x];
        }
        if (equal) {
            put("=\r\n");
            continue;
        }
        for (x = 0; x < item->cx;) {
            DWORD color = row[x] & 0xFFFFFFu;
            int run = 0;
            while (x < item->cx && (row[x] & 0xFFFFFFu) == color) {
                last[x] = color;
                x++;
                run++;
            }
            put(color == 0xF0F0F0u ? "." : color == 0 ? "#" : color == 0xFFFFFFu ? "W" : color == 0xE3E3E3u ? "l" : color == 0xA0A0A0u ? "s" : color == 0x696969u ? "d" : "?");
            if (color != 0xF0F0F0u && color != 0 && color != 0xFFFFFFu && color != 0xE3E3E3u && color != 0xA0A0A0u && color != 0x696969u) {
                put_hex(color);
            }
            put_dec(run);
            put(" ");
        }
        put("\r\n");
    }
}

static void items(HWND child) {
    HMENU menu = GetSystemMenu(child, FALSE);
    int i;
    int count;
    put_number("menu", menu != NULL);
    count = menu != NULL ? GetMenuItemCount(menu) : 0;
    put_number(" count", (DWORD)count);
    put("\r\n");
    for (i = 0; i < count; i++) {
        put_number("  id", GetMenuItemID(menu, i));
        put_number(" state", GetMenuState(menu, (UINT)i, 0x400u));
        put("\r\n");
    }
}

static void hits(HWND child, const RECT *window) {
    static const int across[] = {0, 3, 8, 12, 60, 150, 165, 180, 195, 199};
    static const int down[] = {0, 3, 10, 24, 30, 60, 115, 119};
    int x;
    int y;
    for (y = 0; y < (int)(sizeof down / sizeof down[0]); y++) {
        put_number("hit", (DWORD)down[y]);
        for (x = 0; x < (int)(sizeof across / sizeof across[0]); x++) {
            LPARAM at = (LPARAM)((DWORD)(unsigned short)(window->left + across[x]) | ((DWORD)(unsigned short)(window->top + down[y]) << 16));
            put(" ");
            put_hex((DWORD)DefWindowProcA(child, WM_NCHITTEST, 0, at));
        }
        put("\r\n");
    }
}

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND owner;
    HWND child;
    RECT window_rect;
    RECT client;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childcaption: start\r\n");
    wc.proc = naming_proc;
    wc.instance = module;
    wc.background = (HBRUSH)6;
    wc.class_name = "SakeChildCaption";
    RegisterClassA(&wc);
    name_next(0, "owner");
    owner = CreateWindowExA(0, "SakeChildCaption", "owner", 0x00CF0000u, 40, 40, 400, 300, NULL, NULL, module, NULL);
    ShowWindow(owner, 5);
    drain();
    on_screen = 1;
    logging = 1;
    call_begin("child");
    name_next(1, "child");
    child = CreateWindowExA(0, "SakeChildCaption", "Map", 0x46EC0000u, ITEM.x, ITEM.y, ITEM.cx, ITEM.cy, owner, (HMENU)7, module, NULL);
    call_end("child", child != NULL);
    logging = 0;
    GetWindowRect(child, &window_rect);
    GetClientRect(child, &client);
    put_value("style", (DWORD)GetWindowLongA(child, GWL_STYLE));
    put_value(" ex", (DWORD)GetWindowLongA(child, GWL_EXSTYLE));
    put("\r\n");
    put_screen_rect("window", &window_rect);
    put_rect(" client", &client);
    put("\r\n");
    items(child);
    logging = 1;
    call_begin("show");
    ShowWindow(child, 5);
    call_end("show", 1);
    drain();
    logging = 0;
    GetWindowRect(child, &window_rect);
    GetClientRect(child, &client);
    put_screen_rect("window", &window_rect);
    put_rect(" client", &client);
    put("\r\n");
    hits(child, &window_rect);
    draw(owner);
    put("childcaption: end\r\n");
    ExitProcess(42);
}
