/*
 * 見出しのある一覧 (7-Zip File Manager の一覧は縁と、下の状態の帯の兄弟を持つ) の大きさを、描く前と描いた後に替える。一覧と見出しと
 * 帯に届くメッセージと、それぞれの描き直しを待つ領域を書く (guest/winlog.h)。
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

#define GWL_WNDPROC (-4)
#define LVM_FIRST 0x1000u
IMPORT LRESULT WINAPI CallWindowProcA(WNDPROC proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT void WINAPI InitCommonControls(void);

typedef struct { DWORD mask; int fmt; int cx; const char *text; int chars; int subitem; int image; int order; } Column;

typedef struct { RECT *rect; WINDOWPOS *pos; } Layout;

static HINSTANCE module;
static WNDPROC list_old, header_old;

static LRESULT passed(WNDPROC old, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (msg == WM_NCACTIVATE || unlogged(msg, lparam)) {
        return CallWindowProcA(old, hwnd, msg, wparam, lparam);
    }
    enter(hwnd, msg, wparam, msg == 0x1205u || msg == 0x004Eu ? 0 : lparam);
    if (msg == 0x1205u) {
        /* HDM_LAYOUT: 手続きに渡る長方形と、返る長方形と WINDOWPOS。 */
        const Layout *layout = (const Layout *)lparam;
        put_rect("  asked", layout->rect);
        put("\r\n");
        result = CallWindowProcA(old, hwnd, msg, wparam, lparam);
        put_rect("  answered", layout->rect);
        put_window(" hwnd", layout->pos->hwnd);
        put_after(" after", layout->pos->after);
        put_four(" pos", layout->pos->x, layout->pos->y, layout->pos->cx, layout->pos->cy);
        put_value(" flags", layout->pos->flags);
        put("\r\n");
    } else {
        if (msg == 0x004Eu) {
            /* 見出しが一覧へ送る NM_CUSTOMDRAW の NMCUSTOMDRAW (番地と DC の値は書かない)。 */
            const DWORD *words = (const DWORD *)lparam;
            put_window("  from", (HWND)words[0]);
            put_value(" id", words[1]);
            put_value(" code", words[2]);
            put_value(" stage", words[3]);
            put_value(" dc", words[4] != 0);
            put_four(" rc", (int)words[5], (int)words[6], (int)words[7], (int)words[8]);
            put_value(" state", words[10]);
            put_value(" param", words[11]);
            put("\r\n");
        }
        result = CallWindowProcA(old, hwnd, msg, wparam, lparam);
    }
    leave(hwnd, msg, lparam, result);
    return result;
}

static LRESULT CALLBACK list_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return passed(list_old, hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK header_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return passed(header_old, hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK panel_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    name_first(hwnd);
    if (msg == 0x004Eu && !unlogged(msg, lparam)) {
        /* WM_NOTIFY の lParam は番地なので書かない。 */
        LRESULT result;
        enter(hwnd, msg, wparam, 0);
        result = DefWindowProcA(hwnd, msg, wparam, lparam);
        leave(hwnd, msg, 0, result);
        return result;
    }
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

static HWND make(const char *name, int slot, const char *class_name, HWND parent, DWORD ex, DWORD style, int x, int y, int width, int height) {
    HWND window;
    name_next(slot, name);
    window = CreateWindowExA(ex, class_name, "", style, x, y, width, height, parent, NULL, module, NULL);
    put_value(name, window != NULL);
    put("\r\n");
    return window;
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

/* `ex` の拡張様式の一覧を描く前に大きくし、下の帯に重ねて、帯を下へ置き直す (7-Zip File Manager の順)。 */
static void family(const char *name, DWORD ex, int width, int height) {
    HWND top, panel, list, header, bar;
    Column column = {0};
    put(name);
    put("\r\n");
    top = make("top", 0, "SakeListGrow", NULL, 0, 0x00CF0000u, 60, 60, 400, 300);
    panel = make("panel", 1, "SakeListGrow", top, 0, 0x50000000u, 0, 0, 360, 220);
    list = make("list", 2, "SysListView32", panel, ex, 0x56010241u, 0, 20, 300, 80);
    watch(2, list, "list");
    bar = make("bar", 3, "SakeListGrow", panel, 0, 0x50000000u, 0, 100, 300, 23);
    column.mask = 0x0007u;
    column.cx = 100;
    column.text = "Name";
    SendMessageA(list, LVM_FIRST + 27u, 0, (LPARAM)&column);
    header = (HWND)SendMessageA(list, LVM_FIRST + 31u, 0, 0);
    watch(4, header, "header");
    list_old = (WNDPROC)SetWindowLongA(list, GWL_WNDPROC, (LONG)list_proc);
    header_old = (WNDPROC)SetWindowLongA(header, GWL_WNDPROC, (LONG)header_proc);
    ShowWindow(top, 5);
    logging = 1;
    call_begin("grow");
    call_end("grow", (DWORD)MoveWindow(list, 0, 20, width, height, 1));
    region("panel.rgn", panel);
    region("list.rgn", list);
    region("header.rgn", header);
    region("bar.rgn", bar);
    call_begin("push");
    call_end("push", (DWORD)MoveWindow(bar, 0, 20 + height, width, 23, 1));
    region("panel.rgn", panel);
    region("list.rgn", list);
    region("bar.rgn", bar);
    {
        RECT rect;
        GetWindowRect(header, &rect);
        put_value("header width", (DWORD)(rect.right - rect.left));
        put_value(" height", (DWORD)(rect.bottom - rect.top));
        put("\r\n");
    }
    painted();
    logging = 0;
    DestroyWindow(top);
    drain();
}

void entry(void) {
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listgrow: start\r\n");
    module = GetModuleHandleA(NULL);
    InitCommonControls();
    wc.style = 0;
    wc.proc = panel_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = GetStockObject(0);
    wc.menu_name = NULL;
    wc.class_name = "SakeListGrow";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    on_screen = 1;
    watched_by_others = 1;
    family("plain.dirty", 0, 304, 140);
    family("edged.dirty", 0x200u, 304, 140);
    ExitProcess(42);
}
