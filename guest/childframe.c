/*
 * 縁と横のスクロールバーのある子のウィンドウ (user32)。
 *
 * Castle of the Winds の本体の地図の窓 (WS_CHILD・WS_BORDER・WS_HSCROLL・WS_CLIPSIBLINGS・WS_CLIPCHILDREN) の形。
 * 隠れた子を作り、届くメッセージと長方形を書き、範囲を決めて見せて、子の長方形の画素を行ごとに色と続く数で書く (前の行と同じなら =)。
 * 続けて、縁だけを持つ子を見える形で作り、同じように画素を書く。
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

static const Item ITEM = {10, 10, 80, 64};
/* 棒の無い、縁だけの見える子。 */
static const Item PLAIN = {100, 10, 60, 40};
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
    const Item *item = index == 0 ? &ITEM : index == 1 ? &PLAIN : &PANE;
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

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND owner;
    HWND child;
    RECT window_rect;
    RECT client;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childframe: start\r\n");
    wc.proc = naming_proc;
    wc.instance = module;
    wc.background = (HBRUSH)6;
    wc.class_name = "SakeChildFrame";
    RegisterClassA(&wc);
    name_next(0, "owner");
    owner = CreateWindowExA(0, "SakeChildFrame", "owner", 0x00CF0000u, 40, 40, 320, 240, NULL, NULL, module, NULL);
    ShowWindow(owner, 5);
    drain();
    on_screen = 1;
    logging = 1;
    call_begin("child");
    name_next(1, "child");
    child = CreateWindowExA(0, "SakeChildFrame", "child", 0x46B00000u, 10, 10, 80, 64, owner, (HMENU)7, module, NULL);
    call_end("child", child != NULL);
    /* 本体は先に、縦の棒へ空の範囲を置いて外す。 */
    call_begin("vertical");
    call_end("vertical", SetScrollRange(child, 1, 0, 0, FALSE));
    call_begin("vertical.again");
    call_end("vertical.again", SetScrollRange(child, 1, 0, 0, FALSE));
    call_begin("horizontal");
    call_end("horizontal", SetScrollRange(child, 0, 0, 100, FALSE));
    put_value("style", (DWORD)GetWindowLongA(child, GWL_STYLE));
    put("\r\n");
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
    draw(owner, 0);
    logging = 1;
    call_begin("plain");
    name_next(2, "plain");
    child = CreateWindowExA(0, "SakeChildFrame", "plain", 0x56800000u, PLAIN.x, PLAIN.y, PLAIN.cx, PLAIN.cy, owner, (HMENU)8, module, NULL);
    call_end("plain", child != NULL);
    drain();
    logging = 0;
    draw(owner, 1);
    /* 本体の下のメッセージ欄の形: 隠れた縦のバーの子に、範囲と位置を置く。 */
    name_next(3, "pane");
    child = CreateWindowExA(0, "SakeChildFrame", "pane", 0x44200000u, 10, 100, 80, 64, owner, (HMENU)9, module, NULL);
    logging = 1;
    call_begin("pane.range");
    call_end("pane.range", SetScrollRange(child, 1, 0, 25, FALSE));
    call_begin("pane.position");
    call_end("pane.position", (DWORD)SetScrollPos(child, 1, 25, FALSE));
    put_value("pane.position.kept", (DWORD)GetScrollPos(child, 1));
    put("\r\n");
    call_begin("pane.show");
    ShowWindow(child, 5);
    call_end("pane.show", 1);
    drain();
    logging = 0;
    draw(owner, 2);
    put("childframe: end\r\n");
    ExitProcess(42);
}
