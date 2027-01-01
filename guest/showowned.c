/*
 * ShowOwnedPopups。持ち主の持つ見えるポップアップ・隠したポップアップ・ポップアップでない持たれたウィンドウ・持たれた側がさらに
 * 持つウィンドウを並べ、隠すときと見せるときに届くメッセージ (guest/winlog.h)、戻り値、最後のエラー、見え方、活性のウィンドウを書く。
 * アプリが間に ShowWindow で変えた後の呼び出しと、持つウィンドウの無い相手・壊したウィンドウ・NULL も問う。
 */
#include "winlog.h"

IMPORT BOOL WINAPI ShowOwnedPopups(HWND owner, BOOL show);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT HWND WINAPI GetActiveWindow(void);

static HINSTANCE module;

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);

static HWND make(const char *name, int slot, HWND owner, DWORD style, int x) {
    HWND window;
    name_next(slot, name);
    window = CreateWindowExA(0, "SakeOwned", name, style & ~0x10000000u, x, 10, 120, 90, owner, NULL, module, NULL);
    ShowWindow(window, style & 0x10000000u ? 5 : 0);
    put_value(name, window != NULL);
    put("\r\n");
    return window;
}

static HWND windows[5];
static const char *names[5] = {"owner", "popup", "hidden", "plain", "grand"};

static void state(void) {
    int i;
    put("state");
    for (i = 0; i < 5; i++) {
        put_value(" v", (DWORD)IsWindowVisible(windows[i]));
    }
    put_window(" active", GetActiveWindow());
    put("\r\n");
}

static void owned(const char *label, HWND owner, BOOL show) {
    call_begin(label);
    call_end(label, (DWORD)ShowOwnedPopups(owner, show));
    drain();
    state();
}

static void shown(const char *label, HWND window, int command) {
    call_begin(label);
    call_end(label, (DWORD)ShowWindow(window, command));
    drain();
    state();
}

void entry(void) {
    WNDCLASSA wc;
    HWND lone, gone;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("showowned: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = naming_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeOwned";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    on_screen = 1;
    watched_by_others = 1;
    windows[0] = make(names[0], 0, NULL, 0x10CF0000u, 10);
    windows[1] = make(names[1], 1, windows[0], 0x90000000u, 40);
    windows[2] = make(names[2], 2, windows[0], 0x80000000u, 70);
    windows[3] = make(names[3], 3, windows[0], 0x10CF0000u, 100);
    windows[4] = make(names[4], 4, windows[0], 0x90000000u, 130);
    drain();
    state();
    logging = 1;
    owned("hide", windows[0], 0);
    owned("hide.again", windows[0], 0);
    owned("show", windows[0], 1);
    owned("show.again", windows[0], 1);
    shown("app.hide_popup", windows[1], 0);
    owned("show.after_app_hide", windows[0], 1);
    shown("app.show_popup", windows[1], 8);
    owned("hide.second", windows[0], 0);
    shown("app.show_hidden_popup", windows[1], 8);
    owned("show.second", windows[0], 1);
    owned("hide.third", windows[0], 0);
    shown("app.hide_already", windows[1], 0);
    owned("show.third", windows[0], 1);
    owned("popup.hide", windows[1], 0);
    owned("popup.show", windows[1], 1);
    logging = 0;
    name_next(5, "lone");
    lone = CreateWindowExA(0, "SakeOwned", "lone", 0x00CF0000u, 300, 10, 120, 90, NULL, NULL, module, NULL);
    ShowWindow(lone, 5);
    drain();
    logging = 1;
    owned("lone.hide", lone, 0);
    gone = lone;
    DestroyWindow(lone);
    drain();
    owned("gone.hide", gone, 0);
    owned("null.hide", NULL, 0);
    owned("null.show", NULL, 1);
    put("showowned: end\r\n");
    ExitProcess(42);
}
