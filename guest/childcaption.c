/*
 * 題名の欄と大きさの枠とシステムメニューと縦のバーのある子のウィンドウ (user32)。
 *
 * Castle of the Winds がゲームの始めに作る本体の中の窓の形 (様式 0x46EC0000: WS_CHILD・WS_CLIPSIBLINGS・WS_CLIPCHILDREN・
 * WS_CAPTION・WS_VSCROLL・WS_SYSMENU・WS_THICKFRAME)。隠れた子を作り、届くメッセージ、長方形、システムメニューの項目、
 * 見せて届くメッセージと非クライアントの点の WM_NCHITTEST を書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "winlog.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT HMENU WINAPI GetSystemMenu(HWND hwnd, BOOL revert);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);

typedef struct {
    int x;
    int y;
    int cx;
    int cy;
} Item;

static const Item ITEM = {10, 10, 200, 120};

static void put_number(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

typedef struct {
    POINT reserved;
    POINT max_size;
    POINT max_position;
    POINT min_track;
    POINT max_track;
} MinMax;

static void put_pair(const char *name, const POINT *at) {
    put_number(name, (DWORD)at->x);
    put_value(",", (DWORD)at->y);
}

/* The child's WM_GETMINMAXINFO also prints what the system filled in. */
static LRESULT CALLBACK limits_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x24u && logging) {
        const MinMax *info = (const MinMax *)lparam;
        put_pair("  max_size", &info->max_size);
        put_pair(" max_position", &info->max_position);
        put_pair(" min_track", &info->min_track);
        put_pair(" max_track", &info->max_track);
        put("\r\n");
    }
    return naming_proc(hwnd, msg, wparam, lparam);
}

static void items(HWND child) {
    HMENU menu = GetSystemMenu(child, FALSE);
    int i;
    int count;
    put_number("menu", menu != NULL);
    count = menu != NULL ? GetMenuItemCount(menu) : 0;
    put_number(" count", (DWORD)count);
    put("\r\n");
    for (i = 0; i < count; i++) {
        put_number("  id", GetMenuItemID(menu, i));
        put_number(" state", GetMenuState(menu, (UINT)i, 0x400u));
        put("\r\n");
    }
}

/* One row of hits as runs "x:code", for every pixel of the window. */
typedef struct {
    int count;
    int from[32];
    DWORD code[32];
} Runs;

static void row(HWND child, const RECT *window, int y, Runs *runs) {
    int x;
    runs->count = 0;
    for (x = 0; x < window->right - window->left; x++) {
        LPARAM at = (LPARAM)((DWORD)(unsigned short)(window->left + x) | ((DWORD)(unsigned short)(window->top + y) << 16));
        DWORD code = (DWORD)DefWindowProcA(child, WM_NCHITTEST, 0, at);
        if ((runs->count == 0 || runs->code[runs->count - 1] != code) && runs->count < 32) {
            runs->from[runs->count] = x;
            runs->code[runs->count] = code;
            runs->count++;
        }
    }
}

static int same(const Runs *a, const Runs *b) {
    int i;
    if (a->count != b->count) {
        return 0;
    }
    for (i = 0; i < a->count; i++) {
        if (a->from[i] != b->from[i] || a->code[i] != b->code[i]) {
            return 0;
        }
    }
    return 1;
}

/* Equal neighbouring rows are printed once with their first y. */
static void hits(HWND child, const RECT *window) {
    static Runs last;
    static Runs next;
    int y;
    int i;
    for (y = 0; y < window->bottom - window->top; y++) {
        row(child, window, y, &next);
        if (y > 0 && same(&last, &next)) {
            continue;
        }
        put_number("hit y", (DWORD)y);
        for (i = 0; i < next.count; i++) {
            put_number(" x", (DWORD)next.from[i]);
            put_value("=", next.code[i]);
        }
        put("\r\n");
        last = next;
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
    put("childcaption: start\r\n");
    wc.proc = limits_proc;
    wc.instance = module;
    wc.background = (HBRUSH)6;
    wc.class_name = "SakeChildCaption";
    RegisterClassA(&wc);
    name_next(0, "owner");
    owner = CreateWindowExA(0, "SakeChildCaption", "owner", 0x00CF0000u, 40, 40, 400, 300, NULL, NULL, module, NULL);
    ShowWindow(owner, 5);
    drain();
    on_screen = 1;
    logging = 1;
    call_begin("child");
    name_next(1, "child");
    child = CreateWindowExA(0, "SakeChildCaption", "Map", 0x46EC0000u, ITEM.x, ITEM.y, ITEM.cx, ITEM.cy, owner, (HMENU)7, module, NULL);
    call_end("child", child != NULL);
    logging = 0;
    GetWindowRect(child, &window_rect);
    GetClientRect(child, &client);
    put_value("style", (DWORD)GetWindowLongA(child, GWL_STYLE));
    put_value(" ex", (DWORD)GetWindowLongA(child, GWL_EXSTYLE));
    put("\r\n");
    put_screen_rect("window", &window_rect);
    put_rect(" client", &client);
    put("\r\n");
    items(child);
    logging = 1;
    call_begin("show");
    ShowWindow(child, 5);
    call_end("show", 1);
    logging = 0;
    GetWindowRect(child, &window_rect);
    GetClientRect(child, &client);
    put_screen_rect("window", &window_rect);
    put_rect(" client", &client);
    put("\r\n");
    hits(child, &window_rect);
    /* A second size without the scroll bar, so the rule is not tied to one window. */
    name_next(2, "plain");
    logging = 1;
    call_begin("plain");
    child = CreateWindowExA(0, "SakeChildCaption", "Map", 0x46CC0000u, 5, 5, 300, 160, owner, (HMENU)8, module, NULL);
    call_end("plain", child != NULL);
    call_begin("show");
    ShowWindow(child, 5);
    call_end("show", 1);
    logging = 0;
    GetWindowRect(child, &window_rect);
    GetClientRect(child, &client);
    put_screen_rect("window", &window_rect);
    put_rect(" client", &client);
    put("\r\n");
    hits(child, &window_rect);
    put("childcaption: end\r\n");
    ExitProcess(42);
}
