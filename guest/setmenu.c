/*
 * ウィンドウのメニューを替える縦断シナリオ (user32 の SetMenu と DrawMenuBar)。NScripter はメニューつきで作った
 * ウィンドウの WM_CREATE で、項目の印を変えた後に SetMenu(ウィンドウ, 同じメニュー) を呼ぶ。
 *
 * 資源は guest/setmenu.rc (体験版の IDR_MENU と同じ形の表と、短い ASCII の 2 項目の SAKEBAR)。
 * - NScripter と同じ様式と長方形でメニューつきのウィンドウを作り、WM_CREATE の中で SetMenu(同じメニュー) を呼ぶ。
 * - 作った後に、同じメニュー・別のメニュー・NULL・無いハンドルへ SetMenu。メニューの無いウィンドウへメニューを付ける。
 * - DrawMenuBar (メニューのあるウィンドウと無いウィンドウ)。
 * それぞれの間に手続きへ来るメッセージを (入れ子の深さをつけて) 全て書く。WM_NCCALCSIZE は wParam と、既定の処理の
 * 前と後の最初の長方形と答え (wParam 1 なら NCCALCSIZE_PARAMS の 2 つ目と 3 つ目の長方形と WINDOWPOS も)、WM_WINDOWPOSCHANGING・WM_WINDOWPOSCHANGED は WINDOWPOS の位置と大きさと旗、
 * WM_MOVE・WM_SIZE は wParam と lParam を書く。後にウィンドウとクライアントの長方形、GetMenu が渡したメニューか、
 * 外したメニューがまだ生きているかを書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"

typedef struct {
    HWND hwnd;
    HWND after;
    int x;
    int y;
    int cx;
    int cy;
    UINT flags;
} WINDOWPOS;

IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT HMENU WINAPI GetMenu(HWND hwnd);
IMPORT BOOL WINAPI SetMenu(HWND hwnd, HMENU menu);
IMPORT BOOL WINAPI DrawMenuBar(HWND hwnd);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT BOOL WINAPI AdjustWindowRect(RECT *rect, DWORD style, BOOL menu);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);

#define WS_NSCRIPTER 0x02CA0000u
#define MARK 1234u
#define WM_WINDOWPOSCHANGING 0x0046u
#define WM_WINDOWPOSCHANGED 0x0047u

static int depth;
static int in_create;
static HMENU created;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void error_line(void) {
    put_value(" error", GetLastError());
    put("\r\n");
}

static void put_rect(const char *name, const RECT *rect) {
    put(name);
    put("=");
    put_hex((DWORD)rect->left);
    put(",");
    put_hex((DWORD)rect->top);
    put(",");
    put_hex((DWORD)rect->right);
    put(",");
    put_hex((DWORD)rect->bottom);
}

static void indent(void) {
    int i;
    for (i = 0; i < depth; i++) {
        put("  ");
    }
}

static void set_menu(const char *name, HWND window, HMENU menu) {
    BOOL done;
    indent();
    put(name);
    put(".call\r\n");
    SetLastError(MARK);
    depth++;
    done = SetMenu(window, menu);
    depth--;
    indent();
    put(name);
    put_value(" result", (DWORD)done);
    error_line();
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (msg == 0x007Fu || msg >= 0xC000u) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    indent();
    put("proc");
    put_value(" msg", msg);
    put_value(" wparam", wparam);
    switch (msg) {
    case WM_NCCALCSIZE: {
        RECT *rect = (RECT *)lparam;
        put_rect(" before", rect);
        if (wparam == 1) {
            const WINDOWPOS *pos = *(const WINDOWPOS *const *)(rect + 3);
            put_rect(" old_window", rect + 1);
            put_rect(" old_client", rect + 2);
            put_value(" pos_same_window", pos->hwnd == hwnd);
            put_value(" pos_after", (DWORD)pos->after);
            put_value(" pos", (DWORD)pos->x);
            put(",");
            put_hex((DWORD)pos->y);
            put(",");
            put_hex((DWORD)pos->cx);
            put(",");
            put_hex((DWORD)pos->cy);
            put_value(" pos_flags", pos->flags);
        }
        depth++;
        put("\r\n");
        result = DefWindowProcA(hwnd, msg, wparam, lparam);
        depth--;
        indent();
        put("proc.nccalcsize");
        put_rect(" after", rect);
        put_value(" result", (DWORD)result);
        put("\r\n");
        return result;
    }
    case WM_WINDOWPOSCHANGING:
    case WM_WINDOWPOSCHANGED: {
        const WINDOWPOS *pos = (const WINDOWPOS *)lparam;
        put_value(" pos", (DWORD)pos->x);
        put(",");
        put_hex((DWORD)pos->y);
        put(",");
        put_hex((DWORD)pos->cx);
        put(",");
        put_hex((DWORD)pos->cy);
        put_value(" flags", pos->flags);
        put_value(" after", (DWORD)pos->after);
        break;
    }
    case WM_MOVE:
    case WM_SIZE:
        put_value(" lparam", (DWORD)lparam);
        break;
    default:
        break;
    }
    put("\r\n");
    depth++;
    if (msg == WM_CREATE && in_create) {
        set_menu("create.same", hwnd, created);
    }
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    depth--;
    return result;
}

static void rects(const char *name, HWND window, HMENU menu) {
    RECT got;
    put(name);
    GetWindowRect(window, &got);
    put_rect(" window", &got);
    GetClientRect(window, &got);
    put_rect(" client", &got);
    put_value(" get_menu_same", GetMenu(window) == menu);
    put("\r\n");
}

static void draw(const char *name, HWND window) {
    BOOL done;
    put(name);
    put(".call\r\n");
    SetLastError(MARK);
    depth++;
    done = DrawMenuBar(window);
    depth--;
    put(name);
    put_value(" result", (DWORD)done);
    error_line();
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    RECT rect = {20, 50, 659, 529};
    HWND window;
    HMENU bar;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("setmenu: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeSetMenu";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");

    created = LoadMenuA(module, "IDR_MENU");
    AdjustWindowRect(&rect, WS_NSCRIPTER, TRUE);
    in_create = 1;
    put("create.call\r\n");
    depth++;
    window = CreateWindowExA(0, "SakeSetMenu", "menu", WS_NSCRIPTER, rect.left, rect.top, rect.right - rect.left + 1,
                             rect.bottom - rect.top + 1, NULL, created, module, NULL);
    depth--;
    in_create = 0;
    put_value("create.window", window != NULL);
    put("\r\n");
    rects("create.rects", window, created);

    set_menu("same", window, created);
    rects("same.rects", window, created);
    bar = LoadMenuA(module, "SAKEBAR");
    set_menu("other", window, bar);
    rects("other.rects", window, bar);
    put_value("other.old_count", (DWORD)GetMenuItemCount(created));
    put("\r\n");
    draw("draw.menu", window);
    set_menu("null", window, NULL);
    rects("null.rects", window, NULL);
    put_value("null.old_count", (DWORD)GetMenuItemCount(bar));
    put("\r\n");
    draw("draw.none", window);
    set_menu("bad", window, (HMENU)0x1234);
    rects("bad.rects", window, NULL);
    set_menu("attach", window, created);
    rects("attach.rects", window, created);
    DestroyWindow(window);
    put_value("destroyed.created", (DWORD)GetMenuItemCount(created));
    put_value(" bar", (DWORD)GetMenuItemCount(bar));
    put("\r\n");
    put("setmenu: end\r\n");
    ExitProcess(42);
}
