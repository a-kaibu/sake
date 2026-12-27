/*
 * 自分のクラスのダイアログの上のラジオボタン (BS_RADIOBUTTON・BS_AUTORADIOBUTTON) の描き方と、印と様式とフォーカスの変わり方
 * (user32 の CreateWindowExA の子・WM_PAINT・WM_CTLCOLOR*・SetFocus・BM_SETCHECK・BM_CLICK とマウスとキーのメッセージ)。
 *
 * - make: 子を作った後の WM_GETDLGCODE と様式。
 * - msg: 手続きが受けた色と知らせのメッセージ。
 * - marks: 子の順の BM_GETCHECK の印と、WS_TABSTOP の有る子の印。
 * - draw: 子の長方形の画素。行ごとに色と続く数、前の行と同じなら = だけ。
 */
#include "out.h"
#include "user.h"

typedef struct {
    LONG height;
    LONG width;
    LONG escapement;
    LONG orientation;
    LONG weight;
    unsigned char italic;
    unsigned char underline;
    unsigned char strike;
    unsigned char charset;
    unsigned char out_precision;
    unsigned char clip_precision;
    unsigned char quality;
    unsigned char pitch;
    char face[32];
} LOGFONTA;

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
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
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
IMPORT HANDLE WINAPI CreateFontIndirectA(const LOGFONTA *font);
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

#define MARK 1234u
#define CLASS_NAME "SakeCtlPaint"
#define WM_SETFONT 0x0030u
#define BM_GETCHECK 0x00F0u
#define BM_SETCHECK 0x00F1u
#define BM_CLICK 0x00F5u
#define WIDTH 420
#define CONTROLS 13
#define DRAWN 10

typedef struct {
    LPCSTR class_name;
    DWORD style;
    int x;
    int y;
    int cx;
    int cy;
    int large;
    LPCSTR text;
} Item;

/* 初めの組は自動のラジオボタン、次の組は自分で印を替えないラジオボタン、後は使えないものと大きさの違うもの。 */
static const Item ITEMS[CONTROLS] = {
    {"BUTTON", 0x50030009u, 4, 4, 80, 20, 0, "Abc"},
    {"BUTTON", 0x50000009u, 91, 5, 81, 19, 0, "Abc"},
    {"BUTTON", 0x50000009u, 180, 4, 80, 13, 0, "Abc"},
    {"BUTTON", 0x50030004u, 4, 30, 80, 20, 0, "Abc"},
    {"BUTTON", 0x50010004u, 91, 30, 81, 21, 1, "Abc"},
    {"BUTTON", 0x58030009u, 4, 60, 80, 20, 0, "Off"},
    {"BUTTON", 0x58030009u, 91, 60, 80, 20, 0, "On"},
    {"BUTTON", 0x50030009u, 180, 60, 80, 29, 1, "Two"},
    {"BUTTON", 0x50030009u, 270, 4, 60, 30, 0, ""},
    {"BUTTON", 0x50010000u, 270, 60, 60, 30, 0, "OK"},
    /* 使えるものと、使えないものと見えないものが同じ組。 */
    {"BUTTON", 0x50020009u, 4, 100, 80, 20, 0, "Abc"},
    {"BUTTON", 0x58000009u, 91, 100, 80, 20, 0, "Off"},
    {"BUTTON", 0x40000009u, 180, 100, 80, 20, 0, "Gone"},
};
#define ON 6
#define PUSH 9

static HWND window;
static HWND items[CONTROLS];
static HANDLE fonts[2];
static int logging;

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

static void put_item(const char *name, HWND hwnd) {
    int i;
    put(name);
    put("=");
    if (hwnd == NULL) {
        put("null");
        return;
    }
    if (hwnd == window) {
        put("win");
        return;
    }
    for (i = 0; i < CONTROLS; i++) {
        if (items[i] == hwnd) {
            put_hex((DWORD)i);
            return;
        }
    }
    put("other");
}

static void step(const char *name, DWORD result) {
    DWORD error = GetLastError();
    put(name);
    put_value(" result", result);
    put_value(" error", error);
    put_item(" focus", GetFocus());
    put("\r\n");
    SetLastError(MARK);
}

/* DC の文字と背景の色・背景の描き方・フォント (0 と 1 は子のフォント、2 は他)。 */
static void put_dc(HANDLE dc) {
    HANDLE font = GetCurrentObject(dc, 6);
    put_value(" text", GetTextColor(dc));
    put_value(" back", GetBkColor(dc));
    put_value(" mode", (DWORD)GetBkMode(dc));
    put_value(" font", font == fonts[0] ? 0u : font == fonts[1] ? 1u : 2u);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    DWORD error = GetLastError();
    if (logging && ((msg >= 0x0132u && msg <= 0x0138u) || msg == 0x0111u || msg == 0x000Fu || msg == 0x0014u || msg == 0x0215u)) {
        put_value("  msg", msg);
        put_value(" error", error);
        if (msg == 0x0111u) {
            put_value(" wparam", wparam);
        }
        if (msg != 0x000Fu && msg != 0x0014u) {
            put_item(" lparam", (HWND)lparam);
        }
        if (msg >= 0x0132u && msg <= 0x0138u) {
            put_dc((HANDLE)wparam);
        }
        put("\r\n");
    }
    SetLastError(error);
    if (msg == 0x0111u) {
        return 0;
    }
    return DefDlgProcA(hwnd, msg, wparam, lparam);
}

static void marks(void) {
    int i;
    put("marks checked=");
    for (i = 0; i < CONTROLS; i++) {
        put(SendMessageA(items[i], BM_GETCHECK, 0, 0) != 0 ? "1" : "0");
    }
    put(" tab=");
    for (i = 0; i < CONTROLS; i++) {
        put((GetWindowLongA(items[i], -16) & 0x00010000) != 0 ? "1" : "0");
    }
    put("\r\n");
    SetLastError(MARK);
}

/* 子 index に message を送り、答えと印と様式を書く。 */
static void tell(const char *name, int index, UINT msg, WPARAM wparam, LPARAM lparam) {
    step(name, (DWORD)SendMessageA(items[index], msg, wparam, lparam));
    marks();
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
    LOGFONTA face = {12, 0, 0, 0, 400, 0, 0, 0, 0x80, 4, 0, 0, 0, "MS Gothic"};
    WNDCLASSA wc;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("radio: start\r\n");
    wc.style = 3;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 30;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = GetStockObject(5);
    wc.menu_name = NULL;
    wc.class_name = CLASS_NAME;
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    fonts[0] = CreateFontIndirectA(&face);
    face.height = 16;
    fonts[1] = CreateFontIndirectA(&face);
    window = CreateWindowExA(8, CLASS_NAME, CLASS_NAME, 0x00400000u, 41, 40, WIDTH + 16, 209, NULL, NULL, module, NULL);
    SetLastError(MARK);
    for (i = 0; i < CONTROLS; i++) {
        const Item *item = &ITEMS[i];
        items[i] = CreateWindowExA(0, item->class_name, (i & 1) != 0 ? item->text : NULL, item->style, item->x, item->y, item->cx, item->cy, window, (HMENU)(DWORD)(100 + i), module, NULL);
        put_value("make", (DWORD)i);
        step("", items[i] != NULL);
        SendMessageA(items[i], WM_SETFONT, (WPARAM)fonts[item->large], 0);
        if ((i & 1) == 0) {
            SetWindowTextA(items[i], item->text);
        }
        put_value("  code", (DWORD)SendMessageA(items[i], 0x0087u, 0, 0));
        put_value(" style", (DWORD)GetWindowLongA(items[i], -16));
        put_value(" error", GetLastError());
        put("\r\n");
        SetLastError(MARK);
    }
    tell("on.set", ON, BM_SETCHECK, 1, 0);
    SetFocus(items[PUSH]);
    step("focus.first", 0);
    ShowWindow(window, 5);
    step("show", 0);
    logging = 1;
    UpdateWindow(window);
    step("update", 0);
    for (i = 0; i < DRAWN; i++) {
        draw(i);
    }
    tell("set.one", 1, BM_SETCHECK, 1, 0);
    draw(1);
    tell("set.zero", 0, BM_SETCHECK, 1, 0);
    tell("unset.one", 1, BM_SETCHECK, 0, 0);
    tell("plain.set", 4, BM_SETCHECK, 1, 0);
    draw(4);
    tell("click.two", 2, BM_CLICK, 0, 0);
    UpdateWindow(window);
    step("painted", 0);
    draw(0);
    draw(1);
    draw(2);
    tell("click.same", 2, BM_CLICK, 0, 0);
    tell("click.plain", 3, BM_CLICK, 0, 0);
    tell("click.large", 7, BM_CLICK, 0, 0);
    UpdateWindow(window);
    draw(7);
    tell("click.blank", 8, BM_CLICK, 0, 0);
    UpdateWindow(window);
    draw(8);
    put_item("focus.old", SetFocus(items[0]));
    step("", 0);
    marks();
    UpdateWindow(window);
    draw(0);
    put_item("focus.old", SetFocus(items[3]));
    step("", 0);
    marks();
    UpdateWindow(window);
    draw(3);
    tell("down", 0, 0x0201u, 1, 0x00050005);
    draw(0);
    tell("up", 0, 0x0202u, 0, 0x00050005);
    draw(0);
    tell("down.out", 1, 0x0201u, 1, 0x00050005);
    tell("move.out", 1, 0x0200u, 1, 0x00400040);
    draw(1);
    tell("up.out", 1, 0x0202u, 0, 0x00400040);
    draw(1);
    tell("key.down", 1, 0x0100u, 0x20, 0x00390001);
    draw(1);
    tell("key.up", 1, 0x0101u, 0x20, (LPARAM)0xC0390001u);
    UpdateWindow(window);
    draw(1);
    SetFocus(items[PUSH]);
    step("focus.push", 0);
    tell("unset.same", 3, BM_SETCHECK, 0, 0);
    tell("on.disabled", 11, BM_SETCHECK, 1, 0);
    tell("on.hidden", 12, BM_SETCHECK, 1, 0);
    tell("click.beside", 10, BM_CLICK, 0, 0);
    put_value("destroy", (DWORD)DestroyWindow(window));
    put("\r\nradio: exit\r\n");
    ExitProcess(42);
}
