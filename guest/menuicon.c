/*
 * メニューの行を並べ直すときの WM_GETICON と最後のエラーを分ける縦断シナリオ (user32 の DrawMenuBar・SetMenu)。
 * guest/killmenu.golden では、プロセスで最初の DrawMenuBar (SetMenu より前) が WM_GETICON を三つ (ICON_SMALL2・
 * ICON_SMALL・ICON_BIG) 送り、最後のエラーを 0 にした。後の DrawMenuBar は送らず、エラーも変えなかった。
 *
 * NScripter と同じ様式のメニューつきの隠れたウィンドウを作り、
 * - W1 (アイコンの無いクラス): プロセスで最初の DrawMenuBar、もう一度。
 * - W2 (アイコンの無いクラス): そのウィンドウで最初の DrawMenuBar。
 * - W3 (IDI_APPLICATION のアイコンのクラス): そのウィンドウで最初の DrawMenuBar、もう一度。
 * - W4 (アイコンの無いクラス): そのウィンドウで最初の、プロセスで最初の SetMenu (同じメニュー)、もう一度。
 * - W1: 最上段の項目の印を変えた後の DrawMenuBar。最上段の項目を位置で消した後の DrawMenuBar。
 * - W5 (メニューの無いウィンドウ): 計っていないメニューを付ける SetMenu、外す、同じメニューを付け直す。
 * それぞれの答え・最後のエラーと、作る間も含めて手続きへ来たメッセージ (番号、登録したものは 0xC000) と入ったときの
 * 最後のエラー。WM_GETICON は
 * wParam・既定の処理の答え (0 か、クラスのアイコンか)・その後の最後のエラー。
 * WM_UAHINITMENU は UAHMENU の旗。最後に全てを壊す。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"

IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI SetMenu(HWND hwnd, HMENU menu);
IMPORT BOOL WINAPI DrawMenuBar(HWND hwnd);
IMPORT BOOL WINAPI DeleteMenu(HMENU menu, UINT position, UINT flags);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);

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
#define MF_BYPOSITION 0x0400u
#define WM_GETICON 0x007Fu
#define WM_UAHINITMENU 0x0093u

static HICON class_icon;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    DWORD entered = GetLastError();
    put_value("  msg", msg < 0xC000u ? msg : 0xC000u);
    put_value(" entered", entered);
    if (msg == WM_UAHINITMENU && lparam != 0) {
        put_value(" flags", ((const DWORD *)lparam)[2]);
    }
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    if (msg == WM_GETICON) {
        put_value(" wparam", wparam);
        put_value(" result_zero", result == 0);
        put_value(" result_class", class_icon != NULL && (HICON)result == class_icon);
        put_value(" left", GetLastError());
    }
    put("\r\n");
    return result;
}

static void result_line(const char *name, BOOL done) {
    put_value(name, (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
}

static void draw(const char *name, HWND window) {
    put(name);
    put(".call\r\n");
    SetLastError(MARK);
    result_line(name, DrawMenuBar(window));
}

static void set_menu(const char *name, HWND window, HMENU menu) {
    put(name);
    put(".call\r\n");
    SetLastError(MARK);
    result_line(name, SetMenu(window, menu));
}

static void destroy(const char *name, HWND window) {
    put(name);
    put(".destroy\r\n");
    SetLastError(MARK);
    result_line(name, DestroyWindow(window));
}

static HWND make(const char *name, const char *class_name, HINSTANCE module, HMENU menu) {
    HWND window;
    put(name);
    put(".create\r\n");
    window = CreateWindowExA(0, class_name, "menu", WS_NSCRIPTER, 0, 0, 656, 539, NULL, menu, module, NULL);
    put_value(name, window != NULL);
    put("\r\n");
    return window;
}

static void register_class(const char *name, HINSTANCE module, HICON icon) {
    WNDCLASSA wc;
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = icon;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = name;
    put_value(name, RegisterClassA(&wc) != 0);
    put("\r\n");
}

void entry(void) {
    HINSTANCE module;
    HWND w1;
    HWND w2;
    HWND w3;
    HWND w4;
    HWND w5;
    HMENU m1;
    HMENU m4;
    HMENU fresh;
    HICON icon;
    MENUITEMINFOA info;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("menuicon: start\r\n");
    module = GetModuleHandleA(NULL);
    register_class("SakeMenuPlain", module, NULL);
    icon = LoadIconA(NULL, (LPCSTR)32512);
    register_class("SakeMenuIcon", module, icon);

    m1 = LoadMenuA(module, "IDR_MENU");
    w1 = make("w1", "SakeMenuPlain", module, m1);
    draw("w1.first", w1);
    draw("w1.again", w1);

    w2 = make("w2", "SakeMenuPlain", module, LoadMenuA(module, "IDR_MENU"));
    draw("w2.first", w2);

    class_icon = icon;
    w3 = make("w3", "SakeMenuIcon", module, LoadMenuA(module, "IDR_MENU"));
    draw("w3.first", w3);
    draw("w3.again", w3);
    class_icon = NULL;

    m4 = LoadMenuA(module, "IDR_MENU");
    w4 = make("w4", "SakeMenuPlain", module, m4);
    set_menu("w4.set", w4, m4);
    set_menu("w4.again", w4, m4);

    info.size = sizeof info;
    info.mask = 1;
    info.type = 0;
    info.state = 8;
    info.id = 0;
    info.sub = NULL;
    info.checked = NULL;
    info.unchecked = NULL;
    info.data = 0;
    info.text = NULL;
    info.text_length = 0;
    put_value("w1.check", (DWORD)SetMenuItemInfoA(m1, 0, TRUE, &info));
    put("\r\n");
    draw("w1.measure", w1);
    put_value("w1.delete", (DWORD)DeleteMenu(m1, 0, MF_BYPOSITION));
    put("\r\n");
    draw("w1.deleted", w1);

    w5 = make("w5", "SakeMenuPlain", module, NULL);
    fresh = LoadMenuA(module, "IDR_MENU");
    set_menu("w5.fresh", w5, fresh);
    set_menu("w5.null", w5, NULL);
    set_menu("w5.back", w5, fresh);

    destroy("w1", w1);
    destroy("w2", w2);
    destroy("w3", w3);
    destroy("w4", w4);
    destroy("w5", w5);
    put("menuicon: end\r\n");
    ExitProcess(42);
}
