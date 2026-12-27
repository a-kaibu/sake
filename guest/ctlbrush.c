/*
 * 親の手続きが WM_CTLCOLORBTN に灰色のブラシ (LTGRAY_BRUSH) を答える押しボタンの描き方 (user32)。
 *
 * Castle of the Winds の本体のボタンがこの形。既定のボタンと普通のボタンを、フォーカスの有無と押した状態で描いて、長方形の画素を
 * 行ごとに色と続く数で書く (前の行と同じなら =)。
 */
#include "out.h"
#include "user.h"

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

IMPORT LRESULT WINAPI DefDlgProcA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI SetWindowTextA(HWND hwnd, LPCSTR text);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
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
#define CONTROLS 3
#define BM_SETSTATE 0x00F3u

typedef struct {
    int x;
    int y;
    int cx;
    int cy;
} Item;

static const Item ITEMS[CONTROLS] = {{5, 5, 61, 25}, {80, 5, 60, 24}, {5, 40, 60, 24}};
static HWND window;
static HWND items[CONTROLS];

static void put_value(const char *name, DWORD value) {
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

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x0135u) {
        /* 三つ目は DC の文字と背景の色も替える。 */
        if (GetWindowLongA((HWND)lparam, -12) == 102) {
            SetTextColor((HANDLE)wparam, 0x000000FFu);
            SetBkColor((HANDLE)wparam, 0x0000FF00u);
        }
        return (LRESULT)GetStockObject(1);
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 窓のクライアントの画素を写し、子の長方形を書く。 */
static void draw(int index) {
    static DWORD *bits;
    static HANDLE memory;
    static DWORD last[WIDTH];
    const Item *item = &ITEMS[index];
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
    put_value("draw", (DWORD)index);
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
    HINSTANCE module = GetModuleHandleA(NULL);
    static WNDCLASSA wc;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ctlbrush: start\r\n");
    wc.proc = proc;
    wc.instance = module;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = GetStockObject(0);
    wc.class_name = "SakeCtlBrush";
    RegisterClassA(&wc);
    window = CreateWindowExA(8, "SakeCtlBrush", "brush", 0x00400000u, 41, 40, WIDTH + 16, 209, NULL, NULL, module, NULL);
    for (i = 0; i < CONTROLS; i++) {
        items[i] = CreateWindowExA(0, "BUTTON", "OK", i == 0 ? 0x50010001u : 0x50010000u, ITEMS[i].x, ITEMS[i].y, ITEMS[i].cx, ITEMS[i].cy, window, (HMENU)(DWORD)(100 + i), module, NULL);
    }
    ShowWindow(window, 5);
    UpdateWindow(window);
    draw(0);
    draw(1);
    draw(2);
    SetFocus(items[1]);
    UpdateWindow(window);
    draw(0);
    draw(1);
    SendMessageA(items[1], BM_SETSTATE, 1, 0);
    draw(1);
    DestroyWindow(window);
    put("ctlbrush: exit\r\n");
    ExitProcess(42);
}
