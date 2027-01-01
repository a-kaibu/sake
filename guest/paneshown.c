/*
 * 見える、縦のバーだけのある子の SetScrollRange と SetScrollPos (user32)。
 *
 * Castle of the Winds の本体の知らせの欄の形。隠して作り、範囲と位置を置いて見せた後に、範囲と位置を置き直す。それぞれの呼び出しの
 * 答え、覚えた位置、届くメッセージと、子の長方形の画素を書く。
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

#define WIDTH 200

typedef struct {
    int x;
    int y;
    int cx;
    int cy;
} Item;

/* 縦のバーだけのメッセージ欄。 */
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

static void range(HWND child, HWND owner, const char *name, int min, int max, BOOL redraw) {
    call_begin(name);
    call_end(name, SetScrollRange(child, 1, min, max, redraw));
    drain();
    put_value("kept", (DWORD)GetScrollPos(child, 1));
    put("\r\n");
    draw(owner, 0);
}

static void position(HWND child, HWND owner, const char *name, int pos, BOOL redraw) {
    call_begin(name);
    call_end(name, (DWORD)SetScrollPos(child, 1, pos, redraw));
    drain();
    put_value("kept", (DWORD)GetScrollPos(child, 1));
    put("\r\n");
    draw(owner, 0);
}

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND owner;
    HWND child;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("paneshown: start\r\n");
    wc.proc = naming_proc;
    wc.instance = module;
    wc.background = (HBRUSH)6;
    wc.class_name = "SakePaneShown";
    RegisterClassA(&wc);
    name_next(0, "owner");
    owner = CreateWindowExA(0, "SakePaneShown", "owner", 0x00CF0000u, 40, 40, 320, 240, NULL, NULL, module, NULL);
    ShowWindow(owner, 5);
    drain();
    on_screen = 1;
    name_next(1, "pane");
    child = CreateWindowExA(0, "SakePaneShown", "pane", 0x44200000u, 10, 100, 80, 64, owner, (HMENU)9, module, NULL);
    SetScrollRange(child, 1, 0, 25, FALSE);
    SetScrollPos(child, 1, 25, FALSE);
    ShowWindow(child, 5);
    drain();
    put_value("style", (DWORD)GetWindowLongA(child, GWL_STYLE));
    put("\r\n");
    draw(owner, 0);
    logging = 1;
    position(child, owner, "position", 5, TRUE);
    position(child, owner, "position.quiet", 12, FALSE);
    position(child, owner, "position.same", 12, TRUE);
    range(child, owner, "range", 0, 40, TRUE);
    range(child, owner, "range.quiet", 0, 60, FALSE);
    position(child, owner, "position.end", 60, TRUE);
    position(child, owner, "position.over", 90, TRUE);
    put("paneshown: end\r\n");
    ExitProcess(42);
}
