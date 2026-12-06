/*
 * SetMenu が最後のエラーを 0 にする場合を分ける縦断シナリオ (guest/setmenu.c の続き)。setmenu.golden では、WM_CREATE の
 * 中の最初の SetMenu (項目を計り直さない) と、計っていないメニューへの SetMenu が最後のエラーを 0 にし、他は変えなかった。
 * - メニューつきで作ったウィンドウ W1 (WM_CREATE で何もしない) へ、作った後に同じメニューで SetMenu (プロセスで最初)、
 *   もう一度同じメニュー。
 * - メニューつきで作る二つ目のウィンドウ W2 の WM_CREATE の中で同じメニューへ SetMenu。
 * - W1 のメニューを外し、計っていないメニューを付け、もう一度同じメニュー。
 * - メニューの無いウィンドウ W3 へ計っていないメニューを付け、外す。
 * - W1 の DrawMenuBar。
 * - W1 のメニューの項目の印を SetMenuItemInfoA で変えた後 (ポップアップの中の項目、最上段の項目) の SetMenu と
 *   DrawMenuBar が項目を計り直すか。
 * それぞれの答え・最後のエラー・その間の WM_UAHMEASUREMENUITEM (0x94) の数を書く。各呼び出しの前に最後のエラーを
 * 1234 にする。
 */
#include "out.h"
#include "user.h"

IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI SetMenu(HWND hwnd, HMENU menu);
IMPORT BOOL WINAPI DrawMenuBar(HWND hwnd);

typedef struct {
    UINT size;
    UINT mask;
    UINT type;
    UINT state;
    UINT id;
    HMENU sub;
    void *checked;
    void *unchecked;
    DWORD data;
    char *text;
    UINT text_length;
} MENUITEMINFOA;

IMPORT BOOL WINAPI SetMenuItemInfoA(HMENU menu, UINT item, BOOL by_position, const MENUITEMINFOA *info);

#define WS_NSCRIPTER 0x02CA0000u
#define MARK 1234u

static DWORD measures;
static HMENU create_menu;
static int in_create;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void set_menu(const char *name, HWND window, HMENU menu) {
    BOOL done;
    measures = 0;
    SetLastError(MARK);
    done = SetMenu(window, menu);
    put_value(name, (DWORD)done);
    put_value(" error", GetLastError());
    put_value(" measures", measures);
    put("\r\n");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x0094u) {
        measures++;
    }
    if (msg == WM_CREATE && in_create) {
        in_create = 0;
        set_menu("w2.create.same", hwnd, create_menu);
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void check(const char *name, HMENU menu, UINT id, UINT state) {
    MENUITEMINFOA info;
    info.size = sizeof info;
    info.mask = 1;
    info.type = 0;
    info.state = state;
    info.id = 0;
    info.sub = NULL;
    info.checked = NULL;
    info.unchecked = NULL;
    info.data = 0;
    info.text = NULL;
    info.text_length = 0;
    put_value(name, (DWORD)SetMenuItemInfoA(menu, id, FALSE, &info));
    put("\r\n");
}

static void draw(const char *name, HWND window) {
    BOOL done;
    measures = 0;
    SetLastError(MARK);
    done = DrawMenuBar(window);
    put_value(name, (DWORD)done);
    put_value(" error", GetLastError());
    put_value(" measures", measures);
    put("\r\n");
}

static HWND make(HINSTANCE module, HMENU menu) {
    return CreateWindowExA(0, "SakeSetMenuErr", "menu", WS_NSCRIPTER, 0, 0, 656, 539, NULL, menu, module, NULL);
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    HWND w1;
    HWND w2;
    HWND w3;
    HMENU m1;
    HMENU fresh;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("setmenuerr: start\r\n");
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
    wc.class_name = "SakeSetMenuErr";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");

    m1 = LoadMenuA(module, "IDR_MENU");
    w1 = make(module, m1);
    set_menu("w1.first", w1, m1);
    set_menu("w1.again", w1, m1);

    create_menu = LoadMenuA(module, "IDR_MENU");
    in_create = 1;
    w2 = make(module, create_menu);
    put_value("w2.window", w2 != NULL);
    put("\r\n");
    set_menu("w2.after", w2, create_menu);

    set_menu("w1.null", w1, NULL);
    fresh = LoadMenuA(module, "SAKEBAR");
    set_menu("w1.fresh", w1, fresh);
    set_menu("w1.fresh.again", w1, fresh);
    set_menu("w1.back", w1, m1);

    w3 = make(module, NULL);
    set_menu("w3.fresh", w3, LoadMenuA(module, "SAKEBAR"));
    set_menu("w3.null", w3, NULL);
    set_menu("w3.null.again", w3, NULL);

    draw("w1.draw", w1);

    check("w1.check.nested", m1, 40004, 8);
    set_menu("w1.nested.same", w1, m1);
    check("w1.check.top", m1, 40006, 8);
    set_menu("w1.top.same", w1, m1);
    check("w1.uncheck.top", m1, 40006, 0);
    draw("w1.top.draw", w1);

    DestroyWindow(w3);
    DestroyWindow(w2);
    DestroyWindow(w1);
    put("setmenuerr: end\r\n");
    ExitProcess(42);
}
