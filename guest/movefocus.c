/*
 * フォーカスのある孫を持つ見える子の大きさと位置を替える (7-Zip File Manager は、一覧にフォーカスのあるパネルを MoveWindow で
 * 置き直す)。届くメッセージ (guest/winlog.h) と、後から取り出す描画と、フォーカスのウィンドウを書く。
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

/* 描き直しを待つ長方形 (クライアントの座標)。 */
static void update(const char *name, HWND hwnd) {
    RECT rect = {0, 0, 0, 0};
    BOOL dirty = GetUpdateRect(hwnd, &rect, 0);
    put(name);
    put_value(" dirty", (DWORD)dirty);
    put_value(" left", (DWORD)rect.left);
    put_value(" top", (DWORD)rect.top);
    put_value(" right", (DWORD)rect.right);
    put_value(" bottom", (DWORD)rect.bottom);
    put("\r\n");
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

static HWND sibling;

/* 親に描き直し待ちを残してから置き直すか。 */
static int waiting;

static void move(const char *name, HWND hwnd, int x, int y, int width, int height) {
    if (waiting) {
        InvalidateRect(GetParent(hwnd), NULL, 1);
    }
    call_begin(name);
    call_end(name, (DWORD)MoveWindow(hwnd, x, y, width, height, 1));
    put(name);
    put_window(" focus", GetFocus());
    put("\r\n");
    if (sibling == NULL) {
        update("parent", GetParent(hwnd));
        update("moved", hwnd);
    } else {
        region("parent.rgn", GetParent(hwnd));
        region("moved.rgn", hwnd);
        region("other.rgn", sibling);
    }
    drain();
}

/* `style` の重なるウィンドウの中の子と孫を作り、`held` の番号の子か孫にフォーカスを当てて、子を置き直す。 */
static void family(const char *name, DWORD style, int held) {
    HWND top, bar, one, two;
    put(name);
    put("\r\n");
    top = make("top", 0, NULL, style, 60, 60, 400, 260);
    /* WS_CLIPCHILDREN の親は、子の無いうちに見せる。 */
    if (style & 0x02000000u) {
        ShowWindow(top, 5);
    }
    bar = make("bar", 1, top, 0x50000000u, 0, 0, 300, 60);
    one = make("one", 2, bar, 0x50000000u, 10, 10, 80, 30);
    two = make("two", 3, bar, 0x50000000u, 100, 10, 80, 30);
    if (!(style & 0x02000000u)) {
        ShowWindow(top, 5);
    }
    SetFocus(held == 1 ? bar : one);
    drain();
    logging = 1;
    move("grow", bar, 0, 52, 340, 90);
    move("shrink", bar, 0, 52, 260, 50);
    move("slide", bar, 5, 6, 260, 50);
    move("resize", bar, 5, 6, 300, 60);
    move("apart", bar, 30, 120, 200, 40);
    move("back", bar, 0, 0, 300, 60);
    logging = 0;
    (void)two;
    DestroyWindow(top);
    drain();
}

/* 動かす子と重なる兄弟 (`at` の長方形) を、重なりの上 (先に作る) か下 (後に作る) に置いて、子を兄弟の下から外へ出す。 */
static void crowded(const char *name, int above, const RECT *at, int width, int height) {
    HWND top, bar;
    put(name);
    put("\r\n");
    top = make("top", 0, NULL, 0x00CF0000u, 60, 60, 400, 260);
    if (above) {
        sibling = make("other", 2, top, 0x50000000u, at->left, at->top, at->right - at->left, at->bottom - at->top);
    }
    bar = make("bar", 1, top, 0x50000000u, 0, 0, 300, 160);
    if (!above) {
        sibling = make("other", 2, top, 0x50000000u, at->left, at->top, at->right - at->left, at->bottom - at->top);
    }
    ShowWindow(top, 5);
    SetFocus(bar);
    drain();
    logging = 1;
    move("away", bar, 0, at->bottom, width, height);
    logging = 0;
    sibling = NULL;
    DestroyWindow(top);
    drain();
}

/* 大きくした子が兄弟の上に重なる (7-Zip File Manager は一覧を状態の帯の上へ伸ばしてから帯を置き直す)。`above` は兄弟が子の上か、
   `style` は子の様式、`other` は兄弟の様式。重ねた後で兄弟を子の下へ外す。 */
static void onto(const char *name, int above, DWORD style, DWORD other) {
    HWND top, bar;
    put(name);
    put("\r\n");
    top = make("top", 0, NULL, 0x00CF0000u, 60, 60, 400, 260);
    if (above) {
        sibling = make("other", 2, top, other, 0, 100, 300, 23);
    }
    bar = make("bar", 1, top, style, 0, 20, 300, 80);
    if (!above) {
        sibling = make("other", 2, top, other, 0, 100, 300, 23);
    }
    ShowWindow(top, 5);
    SetFocus(bar);
    drain();
    logging = 1;
    move("grow", bar, 0, 20, 304, 140);
    move("push", sibling, 0, 160, 300, 23);
    logging = 0;
    sibling = NULL;
    DestroyWindow(top);
    drain();
}

void entry(void) {
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("movefocus: start\r\n");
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
    family("grandchild", 0x00CF0000u, 2);
    family("child", 0x00CF0000u, 1);
    family("clipping", 0x02CF0000u, 2);
    {
        static const RECT band = {0, 0, 400, 52};
        static const RECT corner = {200, 0, 260, 52};
        /* 子の前の長方形に重ならない兄弟。 */
        static const RECT aside = {320, 0, 380, 52};
        crowded("under", 1, &band, 340, 120);
        crowded("over", 0, &band, 340, 120);
        crowded("under.slide", 1, &band, 300, 160);
        crowded("under.corner", 1, &corner, 340, 120);
        crowded("over.corner", 0, &corner, 300, 160);
        waiting = 1;
        crowded("waiting.under", 1, &band, 340, 120);
        crowded("waiting.over.slide", 0, &band, 300, 160);
        crowded("waiting.apart", 1, &aside, 340, 120);
        waiting = 0;
    }
    onto("onto.over", 1, 0x50000000u, 0x50000000u);
    onto("onto.under", 0, 0x50000000u, 0x50000000u);
    onto("onto.over.clip", 1, 0x54000000u, 0x50000000u);
    onto("onto.under.clip", 0, 0x54000000u, 0x50000000u);
    onto("onto.over.both", 1, 0x56000000u, 0x54000000u);
    ExitProcess(42);
}
