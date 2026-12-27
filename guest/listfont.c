/*
 * 列のある一覧 (comctl32 の SysListView32、LVS_REPORT) の行の高さ、文字の矩形、点の当たりをフォントごとに問うゲスト。
 *
 * 隠れた一覧に列と項目を足し、フォントを替えて、1 行の矩形、ページの行の数、文字の幅と LVM_HITTEST の境目を書く。絵は描かない。
 */
#include "out.h"
#include "user.h"

typedef void *HDC;
IMPORT BOOL WINAPI InitCommonControlsEx(const DWORD *init);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT void *WINAPI SelectObject(HDC dc, void *object);
IMPORT void *WINAPI GetStockObject(int index);
IMPORT BOOL WINAPI DeleteObject(void *object);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, void *metrics);
IMPORT int WINAPI GetTextFaceA(HDC dc, int count, char *face);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, const char *text, int len, POINT *size);
IMPORT void *WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);

#define WS_CHILD 0x40000000u
#define LVS_REPORT 0x0001u

typedef struct {
    UINT mask;
    int fmt;
    int cx;
    const char *text;
    int text_max;
    int subitem;
} Column;

typedef struct {
    UINT mask;
    int item;
    int subitem;
    UINT state;
    UINT state_mask;
    char *text;
    int text_max;
    int image;
    LPARAM param;
} Item;

typedef struct {
    int left;
    int top;
    int right;
    int bottom;
} Box;

typedef struct {
    POINT point;
    UINT flags;
    int item;
    int subitem;
} Hit;

static HWND list;

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static const char *const TEXTS[] = {"row00", "i", "WWWWWWWWWWWW", "Name", "file name.txt", ""};

static void column(int index, const char *text, int width) {
    Column column = {0x0001u | 0x0002u | 0x0004u, 0, 0, NULL, 0, 0};
    column.cx = width;
    column.text = text;
    SendMessageA(list, 0x101Bu, (WPARAM)index, (LPARAM)&column);
}

static void open(HWND parent, int height) {
    int at;
    list = CreateWindowExA(0, "SysListView32", "", WS_CHILD | LVS_REPORT, 0, 0, 300, height, parent, (HMENU)7, GetModuleHandleA(NULL), NULL);
    column(0, "Name", 120);
    column(1, "Size", 50);
    for (at = 0; at < 6; at++) {
        Item item = {0x0001u, 0, 0, 0, 0, NULL, 0, 0, 0};
        item.item = at;
        item.text = (char *)TEXTS[at];
        SendMessageA(list, 0x1007u, 0, (LPARAM)&item);
    }
}

/* LVM_GETITEMRECT の code (0 bounds, 1 icon, 2 label, 3 selectbounds)。 */
static void rect(const char *name, int item, int code) {
    Box value = {0, 0, 0, 0};
    value.left = code;
    put(name);
    field("item", (DWORD)item);
    field("answer", (DWORD)SendMessageA(list, 0x100Eu, (WPARAM)item, (LPARAM)&value));
    field("left", (DWORD)value.left);
    field("top", (DWORD)value.top);
    field("right", (DWORD)value.right);
    field("bottom", (DWORD)value.bottom);
    put("\r\n");
}

/* LVM_HITTEST の答えが変わる所を、x か y を動かして書く。 */
static void sweep(const char *name, int x, int y, int dx, int dy, int count) {
    int at;
    DWORD last[4] = {0, 0, 0, 0};
    put(name);
    put(":\r\n");
    for (at = 0; at < count; at++) {
        Hit hit = {{0, 0}, 0, -9, -9};
        DWORD now[4];
        hit.point.x = x + dx * at;
        hit.point.y = y + dy * at;
        now[0] = (DWORD)SendMessageA(list, 0x1012u, 0, (LPARAM)&hit);
        now[1] = hit.flags;
        now[2] = (DWORD)hit.item;
        now[3] = (DWORD)hit.subitem;
        if (at == 0 || now[0] != last[0] || now[1] != last[1] || now[2] != last[2] || now[3] != last[3]) {
            put("  at");
            field("n", (DWORD)at);
            field("answer", now[0]);
            field("flags", now[1]);
            field("item", now[2]);
            field("subitem", now[3]);
            put("\r\n");
            last[0] = now[0];
            last[1] = now[1];
            last[2] = now[2];
            last[3] = now[3];
        }
    }
}

static void measure(void) {
    static DWORD words[20];
    static char face[64];
    HDC dc = GetDC(list);
    void *font = (void *)SendMessageA(list, 0x0031u, 0, 0);
    void *old = NULL;
    int at;
    line("font.set", font != NULL);
    if (font != NULL) {
        old = SelectObject(dc, font);
    }
    GetTextFaceA(dc, 64, face);
    put("face=");
    put(face);
    put("\r\n");
    GetTextMetricsA(dc, words);
    /* tmHeight, tmAscent, tmDescent, tmInternalLeading, tmExternalLeading, tmAveCharWidth。 */
    for (at = 0; at < 6; at++) {
        field("tm", words[at]);
    }
    put("\r\n");
    for (at = 0; at < 6; at++) {
        POINT size = {0, 0};
        int len = 0;
        while (TEXTS[at][len] != 0) {
            len++;
        }
        GetTextExtentPoint32A(dc, TEXTS[at], len, &size);
        put("text");
        field("n", (DWORD)at);
        field("extent", (DWORD)size.x);
        field("string", (DWORD)SendMessageA(list, 0x1011u, 0, (LPARAM)TEXTS[at]));
        put("\r\n");
    }
    if (old != NULL) {
        SelectObject(dc, old);
    }
    ReleaseDC(list, dc);
}

static void probe(void) {
    int item;
    measure();
    line("page", (DWORD)SendMessageA(list, 0x1028u, 0, 0));
    rect("bounds", 0, 0);
    rect("bounds", 2, 0);
    for (item = 0; item < 6; item++) {
        rect("icon", item, 1);
        rect("label", item, 2);
        rect("select", item, 3);
    }
    sweep("across.row0", 0, 4, 1, 0, 300);
    sweep("across.row2", 0, 40, 1, 0, 300);
    sweep("down", 8, 0, 0, 1, 130);
}

static void with_font(const char *name, HWND parent, int height, const char *face, int size) {
    void *font = NULL;
    put("== ");
    put(name);
    put("\r\n");
    open(parent, height);
    if (face != NULL) {
        font = CreateFontA(size, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, face);
        SendMessageA(list, 0x0030u, (WPARAM)font, 0);
    }
    probe();
    DestroyWindow(list);
    if (font != NULL) {
        DeleteObject(font);
    }
}

static void stock(const char *name, HWND parent, int index) {
    put("== ");
    put(name);
    put("\r\n");
    open(parent, 150);
    SendMessageA(list, 0x0030u, (WPARAM)GetStockObject(index), 0);
    probe();
    DestroyWindow(list);
}

void entry(void) {
    static const DWORD init[2] = {8, 1};
    HINSTANCE module = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    HWND parent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listfont: start\r\n");
    line("init", (DWORD)InitCommonControlsEx(init));
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeFontParent";
    RegisterClassA(&wc);
    parent = CreateWindowExA(0, "SakeFontParent", "parent", 0x00CF0000u, 0, 0, 400, 300, NULL, NULL, module, NULL);
    with_font("default", parent, 150, NULL, 0);
    stock("system", parent, 13);
    stock("default.gui", parent, 17);
    with_font("shell.dlg", parent, 150, "MS Shell Dlg", -11);
    with_font("shell.dlg2", parent, 150, "MS Shell Dlg 2", -11);
    with_font("segoe.9", parent, 150, "Segoe UI", -12);
    with_font("segoe.24", parent, 150, "Segoe UI", -32);
    with_font("tahoma.8", parent, 150, "Tahoma", -11);
    with_font("tahoma.cell20", parent, 150, "Tahoma", 20);
    with_font("gothic.9", parent, 150, "MS UI Gothic", -12);
    with_font("arial.small", parent, 150, "Arial", -7);
    put("listfont: end\r\n");
    ExitProcess(42);
}
