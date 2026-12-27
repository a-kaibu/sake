/*
 * 持ち主が活性のとき、持ち主つきの見えるポップアップかその子へ SetFocus する縦断シナリオ。Castle of the Winds は本体の窓が活性のまま、
 * 起動のポップアップへフォーカスを当てる。
 *
 * 持ち主とポップアップと、それぞれの子に届くメッセージ (guest/winlog.h) と、SetFocus の前後のフォーカスと活性のウィンドウを書く。
 */
#include "winlog.h"

IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);

typedef struct {
    DWORD type;
    unsigned short vk;
    unsigned short scan;
    DWORD flags;
    DWORD time;
    DWORD extra;
    DWORD union_rest[2];
} KEY_INPUT;

IMPORT UINT WINAPI SendInput(UINT count, const void *inputs, int size);

/* このプロセスが最後の入力を受けたことにする (Shift の押しと離し。Windows 実機はそうしないと SetForegroundWindow を拒む)。 */
static void take_last_input(void) {
    static KEY_INPUT inputs[2];
    inputs[0].type = 1;
    inputs[0].vk = 0x10;
    inputs[1].type = 1;
    inputs[1].vk = 0x10;
    inputs[1].flags = 2;
    SendInput(2, inputs, sizeof(KEY_INPUT));
}

static void state(void) {
    put_window("focus", GetFocus());
    put_window(" active", GetActiveWindow());
    put("\r\n");
}

static void focus(const char *call, HWND hwnd) {
    HWND before;
    call_begin(call);
    before = SetFocus(hwnd);
    call_end(call, before != NULL);
    put_window("before ", before);
    state();
    drain();
}

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND owner;
    HWND popup;
    HWND child;
    HWND inner;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    on_screen = 1;
    put("setfocuspopup: start\r\n");
    wc.proc = naming_proc;
    wc.instance = module;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = (HBRUSH)6;
    wc.class_name = "SakeSetFocusPopup";
    RegisterClassA(&wc);
    take_last_input();
    owner = CreateWindowExA(0, "SakeSetFocusPopup", "owner", 0x02CF0000u, 40, 40, 320, 240, NULL, NULL, module, NULL);
    watch(0, owner, "owner");
    ShowWindow(owner, 5);
    SetForegroundWindow(owner);
    inner = CreateWindowExA(0, "SakeSetFocusPopup", "inner", 0x50000000u, 100, 10, 80, 40, owner, (HMENU)2, module, NULL);
    watch(3, inner, "inner");
    drain();
    popup = CreateWindowExA(0, "SakeSetFocusPopup", "popup", 0x92800000u, 0, 1024, 0, 677, owner, NULL, module, NULL);
    watch(1, popup, "popup");
    child = CreateWindowExA(0, "SakeSetFocusPopup", "child", 0x50000000u, 10, 10, 80, 40, popup, (HMENU)1, module, NULL);
    watch(2, child, "child");
    ShowWindow(popup, 3);
    drain();
    SetFocus(inner);
    drain();
    state();
    logging = 1;
    focus("focus.popup", popup);
    logging = 0;
    SetFocus(inner);
    drain();
    state();
    logging = 1;
    focus("focus.child", child);
    logging = 0;
    put("setfocuspopup: end\r\n");
    ExitProcess(42);
}
