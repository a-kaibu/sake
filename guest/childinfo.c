/*
 * 見える、枠線だけのある子に SetScrollInfo (SIF_ALL) と SetScrollPos でバーを足し、動かし、消す (user32)。
 *
 * 様式は WS_CHILD | WS_VISIBLE | WS_BORDER。それぞれの呼び出しの答え、覚えた位置、届くメッセージと、
 * 様式と子の画面の長方形とクライアントの長方形と、子の長方形の画素を書く。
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
typedef struct {
    UINT size;
    UINT mask;
    int min;
    int max;
    UINT page;
    int position;
    int track;
} Scroll;
IMPORT int WINAPI SetScrollInfo(HWND hwnd, int bar, const Scroll *info, BOOL redraw);
IMPORT BOOL WINAPI GetScrollInfo(HWND hwnd, int bar, Scroll *info);
IMPORT DWORD WINAPI GetPixel(void *dc, int x, int y);
IMPORT int WINAPI SetScrollPos(HWND hwnd, int bar, int pos, BOOL redraw);
IMPORT int WINAPI GetScrollPos(HWND hwnd, int bar);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);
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

#define WIDTH 200

typedef struct {
    int x;
    int y;
    int cx;
    int cy;
} Item;

/* 地図の欄。 */
static const Item PANE = {10, 100, 80, 64};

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
static void draw(HWND window, int index) {
    static DWORD *bits;
    static HANDLE memory;
    static DWORD last[WIDTH];
    const Item *item = &PANE;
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
    put_number("draw", (DWORD)index);
    put("\r\n");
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

static void shape(HWND child) {
    RECT window;
    RECT client;
    POINT at = {0, 0};
    GetWindowRect(child, &window);
    GetClientRect(child, &client);
    ClientToScreen(child, &at);
    put_number("style", (DWORD)GetWindowLongA(child, GWL_STYLE));
    put_number(" insetx", (DWORD)(at.x - window.left));
    put_number(" insety", (DWORD)(at.y - window.top));
    put_number(" wide", (DWORD)(window.right - window.left));
    put_number(" high", (DWORD)(window.bottom - window.top));
    put_number(" clientx", (DWORD)client.right);
    put_number(" clienty", (DWORD)client.bottom);
    put("\r\n");
}

static void kept(HWND child, int bar) {
    Scroll info = {sizeof info, 0x17u, -1, -1, 7, -1, -1};
    put_value("got", (DWORD)GetScrollInfo(child, bar, &info));
    put_value("min", (DWORD)info.min);
    put_value("max", (DWORD)info.max);
    put_value("page", info.page);
    put_value("pos", (DWORD)info.position);
    put("\r\n");
}

static void range(HWND child, HWND owner, const char *name, int bar, int max, UINT page, int pos, BOOL redraw) {
    Scroll info = {sizeof info, 0x17u, 0, 0, 0, 0, 0};
    info.max = max;
    info.page = page;
    info.position = pos;
    call_begin(name);
    call_end(name, SetScrollInfo(child, bar, &info, redraw));
    drain();
    kept(child, bar);
    shape(child);
    draw(owner, 0);
}

/* 子の中の一列か一行の画素の続き。縦の棒の中ほどの列と、横の棒の中ほどの行。 */
static void strip(HWND owner, int vertical) {
    HANDLE dc = GetDC(owner);
    int at = 0;
    DWORD last = 0xFFFFFFFFu;
    int run = 0;
    int length = vertical ? 64 : 80;
    put(vertical ? "column" : "row");
    for (at = 0; at <= length; at++) {
        DWORD color = at == length ? 0xFFFFFFFFu : GetPixel(dc, PANE.x + (vertical ? 71 : at), PANE.y + (vertical ? at : 55));
        if (color == last) {
            run++;
            continue;
        }
        if (run != 0) {
            put(" ");
            put_hex(last);
            put(":");
            put_dec(run);
        }
        last = color;
        run = 1;
    }
    put("\r\n");
    ReleaseDC(owner, dc);
}

static void swept(HWND child, HWND owner, int bar, int max, UINT page, int pos) {
    Scroll info = {sizeof info, 0x17u, 0, 0, 0, 0, 0};
    info.max = max;
    info.page = page;
    info.position = pos;
    put_value("max", (DWORD)max);
    put_value(" page", page);
    put_value(" pos", (DWORD)SetScrollInfo(child, bar, &info, TRUE));
    put("\r\n");
    drain();
    strip(owner, bar);
}

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND owner;
    HWND child;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childinfo: start\r\n");
    wc.proc = naming_proc;
    wc.instance = module;
    wc.background = (HBRUSH)6;
    wc.class_name = "SakeChildInfo";
    RegisterClassA(&wc);
    name_next(0, "owner");
    owner = CreateWindowExA(0, "SakeChildInfo", "owner", 0x00CF0000u, 40, 40, 320, 240, NULL, NULL, module, NULL);
    ShowWindow(owner, 5);
    drain();
    on_screen = 1;
    name_next(1, "pane");
    child = CreateWindowExA(0, "SakeChildInfo", "pane", 0x54800000u, 10, 100, 80, 64, owner, (HMENU)9, module, NULL);
    drain();
    shape(child);
    draw(owner, 0);
    logging = 1;
    range(child, owner, "vert", 1, 8, 3, 0, TRUE);
    range(child, owner, "vert.again", 1, 8, 3, 0, TRUE);
    range(child, owner, "vert.moved", 1, 8, 3, 6, TRUE);
    range(child, owner, "vert.quiet", 1, 8, 3, 2, FALSE);
    range(child, owner, "horz", 0, 239, 63, 0, TRUE);
    call_begin("update");
    call_end("update", UpdateWindow(child));
    drain();
    draw(owner, 0);
    range(child, owner, "horz.paged", 0, 239, 240, 0, TRUE);
    range(child, owner, "vert.off", 1, 0, 1, 0, TRUE);
    range(child, owner, "vert.on", 1, 5, 2, 9, FALSE);
    call_begin("pos");
    call_end("pos", SetScrollPos(child, 1, 1, TRUE));
    drain();
    kept(child, 1);
    draw(owner, 0);
    logging = 0;
    {
        static const int cases[][3] = {{8, 3, 1}, {8, 3, 2}, {8, 3, 3}, {8, 3, 4}, {8, 3, 5}, {20, 4, 3}, {20, 4, 7}, {100, 7, 1}, {100, 7, 33}, {100, 7, 50}, {100, 7, 93}, {1000, 100, 450}, {9, 5, 2}, {12, 11, 1}};
        int i;
        for (i = 0; i < 14; i++) swept(child, owner, 1, cases[i][0], (UINT)cases[i][1], cases[i][2]);
        for (i = 0; i < 14; i++) swept(child, owner, 0, cases[i][0], (UINT)cases[i][1], cases[i][2]);
    }
    put("childinfo: end\r\n");
    ExitProcess(42);
}
