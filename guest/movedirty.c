/*
 * 描き直し待ちのある、見える子を持つ子ウィンドウの大きさを替える (7-Zip File Manager は、パスの帯を高さ 0 にする)。届くメッセージと、
 * 描き直しを待つ領域の長方形を書く (guest/winlog.h)。
 */
#include "winlog.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int width, int height, BOOL repaint);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT BOOL WINAPI GetUpdateRect(HWND hwnd, RECT *rect, BOOL erase);
IMPORT int WINAPI GetUpdateRgn(HWND hwnd, void *region, BOOL erase);
IMPORT void *WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT DWORD WINAPI GetRegionData(void *region, DWORD bytes, void *data);
IMPORT BOOL WINAPI DeleteObject(void *object);

static HINSTANCE module;

/* WM_NCACTIVATE の引数は、起こしたプロセスがその時に前面かで変わる (大きさ替えの動きではない) ので書かない。 */
static LRESULT CALLBACK focus_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    name_first(hwnd);
    if (msg == WM_NCACTIVATE) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    return log_proc(hwnd, msg, wparam, lparam);
}

static HWND make(const char *name, int slot, HWND parent, DWORD style, int x, int y, int width, int height) {
    HWND window;
    name_next(slot, name);
    window = CreateWindowExA(0, "SakeMoveFocus", name, style, x, y, width, height, parent, NULL, module, NULL);
    put_value(name, window != NULL);
    put("\r\n");
    return window;
}

/* 描き直しを待つ領域の長方形を全て書く。 */
static void region(const char *name, HWND hwnd) {
    struct { DWORD size, type, count, bytes; RECT bound; RECT rects[16]; } data;
    void *rgn = CreateRectRgn(0, 0, 0, 0);
    DWORD i;
    GetUpdateRgn(hwnd, rgn, 0);
    data.count = 0;
    GetRegionData(rgn, sizeof(data), &data);
    put(name);
    put_value(" rects", data.count);
    put("\r\n");
    for (i = 0; i < data.count && i < 16; i++) {
        put_value("  left", (DWORD)data.rects[i].left);
        put_value(" top", (DWORD)data.rects[i].top);
        put_value(" right", (DWORD)data.rects[i].right);
        put_value(" bottom", (DWORD)data.rects[i].bottom);
        put("\r\n");
    }
    DeleteObject(rgn);
}

/* `style` の子 `bar` と二つの孫を作り、bar (と invalid なら孫) を描き直し待ちにして width x height にする。 */
static void family(const char *name, DWORD style, int invalid, int width, int height, int start) {
    HWND top, bar, one, two;
    put(name);
    put("\r\n");
    top = make("top", 0, NULL, 0x00CF0000u, 60, 60, 400, 260);
    bar = make("bar", 1, top, style, 0, 0, 300, start);
    one = make("one", 2, bar, 0x50000000u, 32, 0, 268, 24);
    two = make("two", 3, bar, 0x50000000u, 2, 0, 23, 24);
    ShowWindow(top, 5);
    drain();
    if (invalid) {
        InvalidateRect(bar, NULL, 1);
    }
    logging = 1;
    call_begin("size");
    call_end("size", (DWORD)MoveWindow(bar, 0, 0, width, height, 1));
    region("top.rgn", top);
    region("bar.rgn", bar);
    region("one.rgn", one);
    region("two.rgn", two);
    drain();
    logging = 0;
    DestroyWindow(top);
    drain();
}

/* 重なるウィンドウの中の帯 panel の中の `style` の子 bar (と孫 one) を大きくする。`dirty` は描き直し待ちを残すウィンドウ (0 は無し、
   1 は top、2 は panel、3 は bar、4 は一度も描かない)。 */
static void nested(const char *name, DWORD style, int dirty) {
    HWND top, panel, bar, one;
    put(name);
    put("\r\n");
    top = make("top", 0, NULL, 0x00CF0000u, 60, 60, 400, 260);
    panel = make("panel", 1, top, 0x50000000u, 0, 0, 360, 200);
    bar = make("bar", 2, panel, style, 0, 20, 300, 60);
    one = make("one", 3, bar, 0x50000000u, 0, 0, 300, 20);
    ShowWindow(top, 5);
    if (dirty != 4) {
        drain();
    }
    if (dirty >= 1 && dirty <= 3) {
        InvalidateRect(dirty == 1 ? top : dirty == 2 ? panel : bar, NULL, 1);
    }
    logging = 1;
    call_begin("size");
    call_end("size", (DWORD)MoveWindow(bar, 0, 20, 304, 100, 1));
    region("panel.rgn", panel);
    region("bar.rgn", bar);
    region("one.rgn", one);
    call_begin("child");
    call_end("child", (DWORD)MoveWindow(one, 0, 0, 304, 20, 1));
    region("bar.rgn", bar);
    region("one.rgn", one);
    drain();
    logging = 0;
    DestroyWindow(top);
    drain();
}

void entry(void) {
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("movedirty: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = focus_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = GetStockObject(0);
    wc.menu_name = NULL;
    wc.class_name = "SakeMoveFocus";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    on_screen = 1;
    watched_by_others = 1;
    family("flat", 0x56000000u, 1, 304, 0, 24);
    family("flat.clean", 0x56000000u, 0, 304, 0, 24);
    family("short", 0x56000000u, 1, 304, 12, 24);
    family("tall", 0x56000000u, 1, 304, 40, 24);
    family("narrow", 0x56000000u, 1, 200, 24, 24);
    family("short.clean", 0x56000000u, 0, 304, 12, 24);
    family("tall.clean", 0x56000000u, 0, 304, 40, 24);
    family("narrow.clean", 0x56000000u, 0, 200, 24, 24);
    family("plain.tall.clean", 0x50000000u, 0, 304, 40, 24);
    family("plain.flat", 0x50000000u, 1, 304, 0, 24);
    family("plain.tall", 0x50000000u, 1, 304, 40, 24);
    family("grown", 0x56000000u, 0, 300, 24, 0);
    family("grown.dirty", 0x56000000u, 1, 300, 24, 0);
    family("grown.wider", 0x56000000u, 0, 400, 24, 0);
    family("grown.plain", 0x50000000u, 0, 300, 24, 0);
    nested("nested.clean", 0x50000000u, 0);
    nested("nested.top", 0x50000000u, 1);
    nested("nested.panel", 0x50000000u, 2);
    nested("nested.bar", 0x50000000u, 3);
    nested("nested.fresh", 0x50000000u, 4);
    nested("nested.clip.clean", 0x56000000u, 0);
    nested("nested.clip.top", 0x56000000u, 1);
    nested("nested.clip.panel", 0x56000000u, 2);
    nested("nested.clip.bar", 0x56000000u, 3);
    nested("nested.clip.fresh", 0x56000000u, 4);
    ExitProcess(42);
}
