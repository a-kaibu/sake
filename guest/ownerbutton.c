/*
 * BS_OWNERDRAW の押しボタンを隠れた WS_CLIPCHILDREN の子の中に作り、見せるときの知らせと描画を書く縦断シナリオ (user32)。
 * Castle of the Winds のツールバーの形。
 *
 * 持ち主とツールバーに届くメッセージ (guest/winlog.h) と、WM_DRAWITEM の DRAWITEMSTRUCT の中身を書き、ツールバーを見せて、
 * その長方形の画素を行ごとに色と続く数で書く (前の行と同じなら =)。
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
    UINT type;
    UINT id;
    UINT item;
    UINT action;
    UINT state;
    HWND window;
    HANDLE dc;
    RECT rect;
    DWORD data;
} DRAWITEM;

IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);

typedef struct {
    DWORD type;
    unsigned short vk;
    unsigned short scan;
    DWORD flags;
    DWORD time;
    DWORD extra;
    DWORD union_rest[2];
} KEY_INPUT;

IMPORT UINT WINAPI SendInput(UINT count, const void *inputs, int size);

/* このプロセスが最後の入力を受けたことにする (Shift の押しと離し。Windows 実機はそうしないと SetForegroundWindow を拒む)。 */
static void take_last_input(void) {
    static KEY_INPUT inputs[2];
    inputs[0].type = 1;
    inputs[0].vk = 0x10;
    inputs[1].type = 1;
    inputs[1].vk = 0x10;
    inputs[1].flags = 2;
    SendInput(2, inputs, sizeof(KEY_INPUT));
}

IMPORT HANDLE WINAPI CreateSolidBrush(DWORD color);
IMPORT int WINAPI FillRect(HANDLE dc, const RECT *rect, HANDLE brush);

typedef struct {
    int x;
    int y;
    int cx;
    int cy;
} Item;

static const Item BAR = {10, 10, 120, 32};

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
    const Item *item = &BAR;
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

static LRESULT WINAPI draw_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    static HANDLE asked;
    if (msg == 0x0135u) {
        name_first(hwnd);
        asked = (HANDLE)wparam;
        put_window("ctlcolor", hwnd);
        put_window(" button", (HWND)lparam);
        put("\r\n");
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    if (msg == 0x0111u) {
        put_window("command", hwnd);
        put_value(" wparam", (DWORD)wparam);
        put_window(" button", (HWND)lparam);
        put("\r\n");
        return 0;
    }
    if (msg == 0x002Bu) {
        const DRAWITEM *item = (const DRAWITEM *)lparam;
        put_window("drawitem", hwnd);
        put_value(" wparam", (DWORD)wparam);
        put_value(" type", item->type);
        put_value(" id", item->id);
        put_value(" action", item->action);
        put_value(" state", item->state);
        put_value(" data", item->data);
        put_rect(" rect", &item->rect);
        put_window(" window", item->window);
        put_value(" samedc", item->dc == asked);
        put("\r\n");
        FillRect(item->dc, &item->rect, CreateSolidBrush(0x0000C000u));
        return 1;
    }
    return naming_proc(hwnd, msg, wparam, lparam);
}

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND owner;
    HWND bar;
    HWND button;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ownerbutton: start\r\n");
    wc.proc = draw_proc;
    wc.instance = module;
    wc.background = (HBRUSH)6;
    wc.class_name = "SakeOwnerButton";
    RegisterClassA(&wc);
    name_next(0, "owner");
    owner = CreateWindowExA(0, "SakeOwnerButton", "owner", 0x00CF0000u, 40, 40, 320, 240, NULL, NULL, module, NULL);
    take_last_input();
    ShowWindow(owner, 5);
    SetForegroundWindow(owner);
    drain();
    name_next(1, "bar");
    bar = CreateWindowExA(0, "SakeOwnerButton", "bar", 0x46000000u, BAR.x, BAR.y, BAR.cx, BAR.cy, owner, (HMENU)7, module, NULL);
    drain();
    /* 実際のマウスの場所はこのボタンの描画・フォーカスの試験には含めない。owner の離脱も同じ。 */
    incidental_nc_leave = owner;
    if (unlogged_nc_leave(owner, WM_NCMOUSELEAVE, 0, 0)) ExitProcess(97);
    on_screen = 1;
    if (!unlogged_nc_leave(owner, WM_NCMOUSELEAVE, 0, 0) || unlogged_nc_leave(bar, WM_NCMOUSELEAVE, 0, 0)
        || unlogged_nc_leave(owner, WM_NCMOUSELEAVE, 1, 0) || unlogged_nc_leave(owner, WM_NCMOUSELEAVE, 0, 1)
        || unlogged_nc_leave(owner, WM_MOUSEMOVE, 0, 0)) ExitProcess(97);
    logging = 1;
    call_begin("button");
    button = CreateWindowExA(0, "BUTTON", "", 0x5000000Bu, 10, 3, 36, 26, bar, (HMENU)8, module, NULL);
    call_end("button", button != NULL);
    watch(2, button, "button");
    drain();
    call_begin("show");
    ShowWindow(bar, 5);
    call_end("show", 1);
    drain();
    draw(owner, 0);
    call_begin("press");
    SendMessageA(button, 0x00F3u, 1, 0);
    call_end("press", 1);
    drain();
    call_begin("release");
    SendMessageA(button, 0x00F3u, 0, 0);
    call_end("release", 1);
    drain();
    call_begin("focus");
    SetFocus(button);
    call_end("focus", 1);
    drain();
    call_begin("blur");
    SetFocus(owner);
    call_end("blur", 1);
    drain();
    call_begin("click");
    SendMessageA(button, 0x00F5u, 0, 0);
    call_end("click", 1);
    drain();
    SetFocus(owner);
    drain();
    call_begin("disable");
    EnableWindow(button, FALSE);
    call_end("disable", 1);
    drain();
    logging = 0;
    put("ownerbutton: end\r\n");
    ExitProcess(42);
}
