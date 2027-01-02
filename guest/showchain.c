/*
 * 持ち主の持ち主がある組の ShowOwnedPopups。持ち主、そのポップアップ、さらにそのポップアップ、もう一段のポップアップと、持ち主の
 * 直の二つ目のポップアップを並べ、各段を相手に隠す・見せるときに届くメッセージ (guest/winlog.h)、見え方、活性を書く。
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
    window = CreateWindowExA(0, "SakeChain", name, style & ~0x10000000u, x, 10, 120, 90, owner, NULL, module, NULL);
    ShowWindow(window, style & 0x10000000u ? 5 : 0);
    put_value(name, window != NULL);
    put("\r\n");
    return window;
}

static HWND windows[5];
static const char *names[5] = {"owner", "popup", "grand", "great", "side"};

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
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("showchain: start\r\n");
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
    wc.class_name = "SakeChain";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    on_screen = 1;
    watched_by_others = 1;
    windows[0] = make(names[0], 0, NULL, 0x10CF0000u, 10);
    windows[1] = make(names[1], 1, windows[0], 0x90000000u, 40);
    windows[2] = make(names[2], 2, windows[1], 0x90000000u, 70);
    windows[3] = make(names[3], 3, windows[2], 0x90000000u, 100);
    windows[4] = make(names[4], 4, windows[0], 0x90000000u, 130);
    drain();
    state();
    logging = 1;
    owned("root.hide", windows[0], 0);
    owned("root.show", windows[0], 1);
    owned("middle.hide", windows[1], 0);
    owned("root.hide.after_middle", windows[0], 0);
    owned("root.show.first", windows[0], 1);
    owned("middle.show", windows[1], 1);
    owned("leaf.hide", windows[2], 0);
    owned("leaf.show", windows[2], 1);
    shown("app.hide_popup", windows[1], 0);
    owned("root.hide.popup_hidden", windows[0], 0);
    owned("root.show.popup_hidden", windows[0], 1);
    shown("app.show_popup", windows[1], 8);
    for (i = 0; i < 3; i++) {
        owned("again.hide", windows[i], 0);
    }
    for (i = 0; i < 3; i++) {
        owned("again.show", windows[i], 1);
    }
    put("showchain: end\r\n");
    ExitProcess(42);
}
