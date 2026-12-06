/*
 * 実行ファイルの資源のメニューとメニューつきのウィンドウの縦断シナリオ (user32 の LoadMenuA・GetMenuItemCount・GetSubMenu・
 * GetMenuItemID・GetMenu・GetMenuItemRect と、メニューを渡した CreateWindowExA)。NScripter は起動で
 * AdjustWindowRect({20,50,659,529}, 0x2CA0000, TRUE) の大きさのウィンドウを LoadMenuA(実行ファイル, "IDR_MENU") の
 * メニューつきで作る。
 *
 * 資源は guest/menu.rc (体験版の IDR_MENU と同じ形と文字の表と、短い ASCII の SAKEBAR)。
 * - 名前 (大文字と小文字を変えて)・二度目・無い名前・NULL のモジュールで読む。ハンドルの数値は書かず、NULL か、
 *   最初のものと同じかだけを書く。
 * - 項目の数、各項目の ID とサブメニューの有無を入れ子まで辿る。範囲の外の位置と、無いハンドル。
 * - NScripter と同じ様式と長方形でメニューつきのウィンドウを作り、メッセージ・ウィンドウとクライアントの長方形・
 *   最上段の各項目の長方形 (メニューの行が折り返すか) を書く。SAKEBAR と、一文字ずつの項目の SAKECHARS (文字の幅と
 *   行の折り返し) でも同じ。
 * - ウィンドウを壊した後のメニューとサブメニュー。
 * - メニューの行を計る WM_UAHINITMENU (0x93)・WM_UAHMEASUREMENUITEM (0x94) の引数と既定の処理が書くもの。
 *   0x94 の lParam の 23 語のうちハンドルの語 (2 の項目のサブメニュー、6 のメニュー、7 の DC) は、どれと同じかだけを書く
 *   (item=5 はその位置のサブメニュー)。
 * - NScripter のメニューのウィンドウの幅を 1 ずつ変え、最上段が折り返す幅。
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"

IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT HMENU WINAPI GetSubMenu(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);
IMPORT HMENU WINAPI GetMenu(HWND hwnd);
IMPORT BOOL WINAPI GetMenuItemRect(HWND hwnd, HMENU menu, UINT item, RECT *rect);
IMPORT BOOL WINAPI AdjustWindowRect(RECT *rect, DWORD style, BOOL menu);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);

#define WS_NSCRIPTER 0x02CA0000u
#define MARK 1234u
#define ID(n) ((LPCSTR)(DWORD)(n))

static HMENU first;
/* 1 なら手続きは何も書かない (幅を変えて何度も作るとき)。 */
static int quiet;
/* 最後の WM_UAHINITMENU の DC と、計っているメニュー。 */
static DWORD init_dc;
static HMENU measured;

#define WM_UAHINITMENU 0x0093u
#define WM_UAHMEASUREMENUITEM 0x0094u

/* WM_UAHMEASUREMENUITEM の 23 語のうち、ハンドルでない語 (0..5、8..22) を書く。 */
#define MEASURE_WORDS 23
static void put_measure(const char *name, const DWORD *words) {
    int i;
    put(name);
    put("=");
    for (i = 0; i < MEASURE_WORDS; i++) {
        if (i == 2 || i == 6 || i == 7) {
            continue;
        }
        put_hex(words[i]);
        put(i + 1 < MEASURE_WORDS ? "," : "");
    }
}

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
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

static void error_line(void) {
    put_value(" error", GetLastError());
    put("\r\n");
}

static HMENU loaded(const char *name, HINSTANCE instance, LPCSTR id) {
    HMENU menu;
    SetLastError(MARK);
    menu = LoadMenuA(instance, id);
    put(name);
    put("=");
    put_hex(menu != NULL);
    put_value(" same", first != NULL && menu == first);
    error_line();
    return menu;
}

static void walk(const char *name, HMENU menu, int depth) {
    int count;
    int i;
    SetLastError(MARK);
    count = GetMenuItemCount(menu);
    put(name);
    put_value(".count", (DWORD)count);
    error_line();
    for (i = 0; i <= count && depth < 3; i++) {
        UINT id;
        HMENU sub;
        SetLastError(MARK);
        id = GetMenuItemID(menu, i);
        put(name);
        put_value(".item", (DWORD)i);
        put_value(" id", id);
        put_value(" id_error", GetLastError());
        SetLastError(MARK);
        sub = GetSubMenu(menu, i);
        put_value(" sub", sub != NULL);
        error_line();
        if (sub != NULL) {
            walk("  sub", sub, depth + 1);
        }
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (quiet || msg == 0x007Fu || msg >= 0xC000u) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    put("proc");
    put_value(" msg", msg);
    switch (msg) {
    case WM_NCCREATE:
    case WM_CREATE: {
        const CREATESTRUCTA *cs = (const CREATESTRUCTA *)lparam;
        put_value(" menu_same", cs->menu == first);
        put_value(" error", GetLastError());
        put_value(" cx", (DWORD)cs->cx);
        put_value(" cy", (DWORD)cs->cy);
        break;
    }
    case WM_NCCALCSIZE: {
        RECT *rect = (RECT *)lparam;
        RECT before = *rect;
        put_value(" wparam", wparam);
        put_value(" error", GetLastError());
        put("\r\n");
        result = DefWindowProcA(hwnd, msg, wparam, lparam);
        put("proc.nccalcsize");
        put_value(" error", GetLastError());
        put_value(" result", (DWORD)result);
        put_value(" inset", (DWORD)(rect->left - before.left));
        put(",");
        put_hex((DWORD)(rect->top - before.top));
        put(",");
        put_hex((DWORD)(before.right - rect->right));
        put(",");
        put_hex((DWORD)(before.bottom - rect->bottom));
        put("\r\n");
        return result;
    }
    case WM_UAHINITMENU: {
        const DWORD *words = (const DWORD *)lparam;
        put_value(" error", GetLastError());
        put_value(" wparam", wparam);
        put_value(" lparam_null", lparam == 0);
        if (lparam != 0) {
            measured = (HMENU)words[0];
            init_dc = words[1];
            put_value(" menu_same", measured == first);
            put_value(" dc", words[1] != 0);
            put_value(" flags", words[2]);
        }
        result = DefWindowProcA(hwnd, msg, wparam, lparam);
        put_value(" result", (DWORD)result);
        put("\r\n");
        return result;
    }
    case WM_UAHMEASUREMENUITEM: {
        DWORD *words = (DWORD *)lparam;
        put_value(" wparam", wparam);
        put_value(" lparam_null", lparam == 0);
        if (lparam != 0) {
            HMENU sub = GetSubMenu(measured, (int)words[9]);
            put_value(" item", sub != NULL ? (words[2] == (DWORD)sub ? 0x5u : 0xBADu) : words[2]);
            put_value(" menu_same", (HMENU)words[6] == measured);
            put_value(" dc_same", words[7] == init_dc);
            put_measure(" before", words);
            result = DefWindowProcA(hwnd, msg, wparam, lparam);
            put_value(" item_after", sub != NULL ? (words[2] == (DWORD)sub ? 0x5u : 0xBADu) : words[2]);
            put_value(" menu_after", (HMENU)words[6] == measured);
            put_value(" dc_after", words[7] == init_dc);
            put_measure(" after", words);
        } else {
            result = DefWindowProcA(hwnd, msg, wparam, lparam);
        }
        put_value(" result", (DWORD)result);
        put("\r\n");
        return result;
    }
    case WM_SIZE:
        put_value(" wparam", wparam);
        put_value(" lparam", (DWORD)lparam);
        break;
    default:
        break;
    }
    put("\r\n");
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void window_with(const char *name, HINSTANCE instance, HMENU menu) {
    RECT rect = {20, 50, 659, 529};
    RECT got;
    HWND window;
    int count;
    int i;
    put(name);
    put_value(".adjust", (DWORD)AdjustWindowRect(&rect, WS_NSCRIPTER, TRUE));
    put_rect(" rect", &rect);
    put("\r\n");
    first = menu;
    SetLastError(MARK);
    window = CreateWindowExA(0, "SakeMenu", "menu", WS_NSCRIPTER, rect.left, rect.top, rect.right - rect.left + 1,
                             rect.bottom - rect.top + 1, NULL, menu, instance, NULL);
    put(name);
    put_value(".window", window != NULL);
    error_line();
    put(name);
    put_value(".get_menu_same", GetMenu(window) == menu);
    GetWindowRect(window, &got);
    put_rect(" window", &got);
    GetClientRect(window, &got);
    put_rect(" client", &got);
    put("\r\n");
    count = GetMenuItemCount(menu);
    for (i = 0; i < count; i++) {
        SetLastError(MARK);
        put(name);
        put_value(".item", (DWORD)i);
        put_value(" ok", (DWORD)GetMenuItemRect(window, menu, (UINT)i, &got));
        put_rect(" rect", &got);
        error_line();
    }
    {
        BOOL destroyed = DestroyWindow(window);
        put(name);
        put_value(".destroy", (DWORD)destroyed);
    }
    SetLastError(MARK);
    put_value(" count_after", (DWORD)GetMenuItemCount(menu));
    error_line();
}

/* NScripter の IDR_MENU (最上段の右端はウィンドウの左から 608) のウィンドウを、幅 cx で作り、上の枠の幅と最後の項目の長方形を書く。 */
static void wrap_at(HINSTANCE instance, int cx) {
    RECT got;
    HWND window;
    HMENU menu = LoadMenuA(instance, "IDR_MENU");
    quiet = 1;
    window = CreateWindowExA(0, "SakeMenu", "menu", WS_NSCRIPTER, 0, 0, cx, 300, NULL, menu, instance, NULL);
    quiet = 0;
    put_value("wrap.cx", (DWORD)cx);
    GetWindowRect(window, &got);
    put_value(" window_cx", (DWORD)(got.right - got.left));
    GetMenuItemRect(window, menu, 9, &got);
    put_rect(" last", &got);
    GetClientRect(window, &got);
    put_rect(" client", &got);
    put("\r\n");
    DestroyWindow(window);
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    HMENU menu;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("menu: start\r\n");
    module = GetModuleHandleA(NULL);

    first = NULL;
    first = loaded("load.named", module, "IDR_MENU");
    loaded("load.lower", module, "idr_menu");
    loaded("load.null_module", NULL, "IDR_MENU");
    loaded("load.missing", module, "NOMENU");
    loaded("load.number", module, ID(7));
    walk("top", first, 0);
    SetLastError(MARK);
    put_value("bad.count", (DWORD)GetMenuItemCount((HMENU)0x1234));
    error_line();
    SetLastError(MARK);
    put_value("bad.sub", GetSubMenu((HMENU)0x1234, 0) != NULL);
    error_line();
    SetLastError(MARK);
    put_value("bad.id", GetMenuItemID((HMENU)0x1234, 0));
    error_line();
    SetLastError(MARK);
    put_value("negative.sub", GetSubMenu(first, -1) != NULL);
    error_line();

    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeMenu";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    window_with("nscripter", module, first);
    window_with("plain", module, NULL);
    menu = LoadMenuA(module, "SAKEBAR");
    walk("bar", menu, 0);
    window_with("bar", module, menu);
    {
        int cx;
        for (cx = 621; cx <= 624; cx++) {
            wrap_at(module, cx);
        }
    }
    {
        HMENU top = LoadMenuA(module, "IDR_MENU");
        HMENU sub = GetSubMenu(top, 7);
        HMENU nested = GetSubMenu(sub, 1);
        HWND window;
        quiet = 1;
        window = CreateWindowExA(0, "SakeMenu", "menu", WS_NSCRIPTER, 0, 0, 656, 300, NULL, top, module, NULL);
        quiet = 0;
        DestroyWindow(window);
        SetLastError(MARK);
        put_value("destroyed.sub", (DWORD)GetMenuItemCount(sub));
        put_value(" error", GetLastError());
        SetLastError(MARK);
        put_value(" nested", (DWORD)GetMenuItemCount(nested));
        error_line();
    }
    menu = LoadMenuA(module, "SAKECHARS");
    window_with("chars", module, menu);
    put("menu: end\r\n");
    ExitProcess(42);
}
