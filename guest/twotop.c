/*
 * 同じスレッドの二つ目のトップのウィンドウ。見せる・活性を移す・隠す・壊すときに届くメッセージ (guest/winlog.h) と、
 * 活性・フォーカス・前面のウィンドウを、持ち主の無いウィンドウと持たれるウィンドウで測る。
 */
#include "winlog.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI SetActiveWindow(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetForegroundWindow(void);
IMPORT int WINAPI GetSystemMetrics(int index);

static HINSTANCE module;

static HWND make(const char *name, int slot, HWND owner, DWORD style, int x) {
    HWND window;
    name_next(slot, name);
    window = CreateWindowExA(0, "SakeTwo", name, style, x, 10, 120, 90, owner, NULL, module, NULL);
    put_value(name, window != NULL);
    put("\r\n");
    return window;
}

static void state(void) {
    put("state");
    put_window(" active", GetActiveWindow());
    put_window(" focus", GetFocus());
    put_window(" foreground", GetForegroundWindow());
    put("\r\n");
}

static void shown(const char *label, HWND window, int command) {
    call_begin(label);
    call_end(label, (DWORD)ShowWindow(window, command));
    drain();
    state();
}

static void activated(const char *label, HWND window) {
    HWND previous;
    call_begin(label);
    previous = SetActiveWindow(window);
    call_end(label, previous != NULL);
    put_window("previous", previous);
    put("\r\n");
    drain();
    state();
}

static void destroyed(const char *label, HWND window) {
    call_begin(label);
    call_end(label, (DWORD)DestroyWindow(window));
    drain();
    state();
}

void entry(void) {
    WNDCLASSA wc;
    HWND a, b, c, d;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("twotop: start\r\n");
    GetSystemMetrics(0);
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
    wc.class_name = "SakeTwo";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    on_screen = 1;
    watched_by_others = 1;
    a = make("a", 0, NULL, 0x00CF0000u, 10);
    b = make("b", 1, NULL, 0x00CF0000u, 200);
    ShowWindow(a, 5);
    drain();
    state();
    logging = 1;
    shown("show.b", b, 5);
    activated("activate.a", a);
    activated("activate.a.again", a);
    logging = 0;
    c = make("c", 2, a, 0x80000000u, 40);
    logging = 1;
    shown("show.c", c, 5);
    activated("activate.b", b);
    activated("activate.a.owner", a);
    logging = 0;
    d = make("d", 3, NULL, 0x80000000u, 400);
    logging = 1;
    shown("shows.d.na", d, 8);
    shown("hide.active", GetActiveWindow(), 0);
    destroyed("destroy.active", GetActiveWindow());
    destroyed("destroy.next", GetActiveWindow());
    logging = 0;
    put("end\r\n");
    ExitProcess(42);
}
