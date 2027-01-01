/*
 * CS_HREDRAW・CS_VREDRAW の有無が違うクラスの見える子 (7-Zip File Manager の状態の帯は CS_VREDRAW) を MoveWindow で広げ、
 * 伸ばし、動かし、縮める。届くメッセージ (guest/winlog.h) と、子と親の描き直しを待つ領域を書く。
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

static LRESULT CALLBACK watched_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    name_first(hwnd);
    if (msg == WM_NCACTIVATE) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    return log_proc(hwnd, msg, wparam, lparam);
}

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

static void register_class(const char *name, UINT style) {
    WNDCLASSA wc;
    wc.style = style;
    wc.proc = watched_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = GetStockObject(0);
    wc.menu_name = NULL;
    wc.class_name = name;
    put_value(name, RegisterClassA(&wc) != 0);
    put("\r\n");
}

/* drain のうち WM_TIMER より前のメッセージだけを配る (一覧は描いた後に時計を使い、その描き直しは来る時が実行ごとに変わる)。 */
static void painted(void) {
    MSG msg;
    int i;
    for (i = 0; i < 40 && PeekMessageA(&msg, NULL, 0, 0x0112u, PM_REMOVE); i++) {
        if (is_watched(msg.hwnd) && !unlogged(msg.message, msg.lparam)) {
            put_window("peek", msg.hwnd);
            put_value(" msg", msg.message);
            put("\r\n");
        }
        DispatchMessageA(&msg);
    }
    put_value("painted_all", i < 40);
    put("\r\n");
}

static void move(const char *name, HWND top, HWND child, int x, int y, int width, int height) {
    call_begin(name);
    call_end(name, (DWORD)MoveWindow(child, x, y, width, height, 1));
    region("top.rgn", top);
    region("child.rgn", child);
    painted();
}

static void family(const char *label, const char *class_name, DWORD top_style, DWORD child_style) {
    HWND top, child;
    put(label);
    put("\r\n");
    name_next(0, "top");
    top = CreateWindowExA(0, "SakeResizeTop", "", top_style, 60, 60, 400, 300, NULL, NULL, module, NULL);
    ShowWindow(top, 5);
    painted();
    name_next(1, "child");
    child = CreateWindowExA(0, class_name, "", child_style, 10, 20, 200, 60, top, NULL, module, NULL);
    painted();
    logging = 1;
    move("wider", top, child, 10, 20, 230, 60);
    move("taller", top, child, 10, 20, 230, 90);
    move("moved", top, child, 30, 50, 230, 90);
    move("moved.wider", top, child, 40, 60, 250, 90);
    move("narrower", top, child, 40, 60, 210, 90);
    move("shorter", top, child, 40, 60, 210, 50);
    move("both", top, child, 40, 60, 240, 80);
    logging = 0;
    DestroyWindow(top);
    drain();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("resizeclass: start\r\n");
    module = GetModuleHandleA(NULL);
    register_class("SakeResizeTop", 0);
    register_class("SakeResizeNone", 0);
    register_class("SakeResizeH", 0x0002u);
    register_class("SakeResizeV", 0x0001u);
    register_class("SakeResizeHV", 0x0003u);
    on_screen = 1;
    watched_by_others = 1;
    family("none", "SakeResizeNone", 0x00CF0000u, 0x50000000u);
    family("h", "SakeResizeH", 0x00CF0000u, 0x50000000u);
    family("v", "SakeResizeV", 0x00CF0000u, 0x50000000u);
    family("hv", "SakeResizeHV", 0x00CF0000u, 0x50000000u);
    family("clip.none", "SakeResizeNone", 0x02CF0000u, 0x50000000u);
    family("clip.v", "SakeResizeV", 0x02CF0000u, 0x50000000u);
    family("clip.hv", "SakeResizeHV", 0x02CF0000u, 0x50000000u);
    ExitProcess(42);
}
