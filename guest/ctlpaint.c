/*
 * 自分のクラスのダイアログの上の Static・チェックボックス・押しボタンの描き方と、フォーカスとチェックの変わり方
 * (user32 の CreateWindowExA の子・WM_PAINT・WM_CTLCOLOR*・SetFocus・BM_SETCHECK・BM_CLICK とマウスのメッセージ)。
 * guest/bootdlg.c の窓は大きさもフォントも一組なので、文字と箱の置き方・点線の位相・最後のエラーが何で決まるかを、幅と高さと位置の
 * 偶奇と二つのフォントの大きさで確かめる。
 *
 * - make: 子を作った後の最後のエラー (作る前に MARK を置く)。
 * - msg: 手続きが受けた色と知らせのメッセージ。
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
#define CONTROLS 20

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

/* 位置と大きさの偶奇を変えた子。FOCUS の押しボタンにフォーカスを置いて見せる。 */
static const Item ITEMS[CONTROLS] = {
    {"STATIC", 0x50000001u, 3, 2, 101, 13, 0, "Static text"},
    {"STATIC", 0x50000001u, 110, 3, 100, 20, 1, "Go figure"},
    {"STATIC", 0x50000000u, 220, 4, 61, 14, 0, "Left"},
    {"STATIC", 0x50000002u, 290, 5, 60, 13, 0, "Right"},
    {"BUTTON", 0x50030003u, 4, 30, 80, 20, 0, "Abc"},
    {"BUTTON", 0x50010003u, 91, 31, 81, 19, 0, "Abc"},
    {"BUTTON", 0x50010003u, 180, 30, 80, 13, 0, "Abc"},
    {"BUTTON", 0x50010003u, 270, 30, 80, 20, 1, "Abc"},
    {"BUTTON", 0x50010003u, 4, 60, 81, 21, 1, "Abc"},
    {"BUTTON", 0x50010003u, 91, 60, 80, 20, 0, "A"},
    {"BUTTON", 0x50010002u, 180, 60, 80, 20, 0, "Two"},
    {"BUTTON", 0x50010000u, 4, 90, 60, 30, 0, "OK"},
    {"BUTTON", 0x50010000u, 71, 90, 61, 31, 0, "OK"},
    {"BUTTON", 0x50010000u, 140, 90, 60, 30, 1, "OK"},
    {"BUTTON", 0x50010000u, 211, 90, 60, 29, 1, "OK"},
    {"BUTTON", 0x50010001u, 280, 90, 60, 30, 0, "OK"},
    {"BUTTON", 0x50010000u, 5, 130, 41, 24, 0, "OK"},
    {"BUTTON", 0x50010000u, 60, 130, 60, 24, 0, "Quit"},
    {"BUTTON", 0x50010000u, 130, 130, 60, 24, 0, ""},
    {"STATIC", 0x50000001u, 200, 130, 60, 13, 0, ""},
};
#define FOCUS 16
#define CHECK 4
#define OTHER 5
#define PUSH 11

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

/* 色のメッセージ (WM_CTLCOLORSCROLLBAR の点の模様のブラシを除く) の既定の処理が DC に置く色と、返すブラシ (同じ物か、消せるか)。 */
static void defaults(void) {
    static HANDLE first;
    HANDLE dc = CreateCompatibleDC(NULL);
    UINT msg;
    for (msg = 0x0132u; msg <= 0x0138u; msg++) {
        HANDLE brush;
        if (msg == 0x0137u) {
            continue;
        }
        SetTextColor(dc, 0x00123456u);
        SetBkColor(dc, 0x00654321u);
        SetLastError(MARK);
        brush = (HANDLE)DefDlgProcA(window, msg, (WPARAM)dc, (LPARAM)window);
        put_value("default", msg);
        put_value(" error", GetLastError());
        put_dc(dc);
        if (msg == 0x0135u) {
            first = brush;
        }
        put_value(" brush", brush == NULL ? 0u : brush == first ? 1u : 2u);
        if (msg == 0x0138u) {
            SetLastError(MARK);
            put_value(" delete", (DWORD)DeleteObject(brush));
            put_value(" error", GetLastError());
            put_value(" again", (HANDLE)DefDlgProcA(window, msg, (WPARAM)dc, (LPARAM)window) == brush);
        }
        put("\r\n");
    }
    DeleteDC(dc);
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
    put("ctlpaint: start\r\n");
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
    step("check.set", (DWORD)SendMessageA(items[OTHER], BM_SETCHECK, 1, 0));
    step("check.get", (DWORD)SendMessageA(items[OTHER], BM_GETCHECK, 0, 0));
    SetFocus(items[FOCUS]);
    step("focus.first", 0);
    ShowWindow(window, 5);
    step("show", 0);
    logging = 1;
    UpdateWindow(window);
    step("update", 0);
    for (i = 0; i < CONTROLS; i++) {
        draw(i);
    }
    put_item("focus.old", SetFocus(items[PUSH]));
    step("", 0);
    draw(FOCUS);
    draw(PUSH);
    put_item("focus.old", SetFocus(items[CHECK]));
    step("", 0);
    UpdateWindow(window);
    draw(PUSH);
    draw(CHECK);
    step("check.on", (DWORD)SendMessageA(items[CHECK], BM_SETCHECK, 1, 0));
    draw(CHECK);
    step("check.off", (DWORD)SendMessageA(items[OTHER], BM_SETCHECK, 0, 0));
    draw(OTHER);
    step("check.same", (DWORD)SendMessageA(items[OTHER], BM_SETCHECK, 0, 0));
    step("click.check", (DWORD)SendMessageA(items[CHECK], BM_CLICK, 0, 0));
    step("click.get", (DWORD)SendMessageA(items[CHECK], BM_GETCHECK, 0, 0));
    draw(CHECK);
    step("down", (DWORD)SendMessageA(items[PUSH], 0x0201u, 1, 0x00050005));
    draw(PUSH);
    step("up", (DWORD)SendMessageA(items[PUSH], 0x0202u, 0, 0x00050005));
    draw(PUSH);
    step("down.check", (DWORD)SendMessageA(items[CHECK], 0x0201u, 1, 0x00050005));
    draw(CHECK);
    step("up.check", (DWORD)SendMessageA(items[CHECK], 0x0202u, 0, 0x00050005));
    draw(CHECK);
    step("click.push", (DWORD)SendMessageA(items[PUSH], BM_CLICK, 0, 0));
    draw(PUSH);
    defaults();
    put_value("destroy", (DWORD)DestroyWindow(window));
    put("\r\nctlpaint: exit\r\n");
    ExitProcess(42);
}
