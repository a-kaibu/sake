/*
 * ScrollBar クラスの子が親へ送るメッセージと、矢印・溝・つまみの押し下げで届く WM_VSCROLL (user32。Castle of the Winds)。
 *
 * 見える窓の子の縦の棒に、作る・見せる・SetScrollRange・SetScrollPos・無効にする・焦点と、WM_LBUTTONUP を投函してから送る
 * WM_LBUTTONDOWN (押し下げの輪は投函したメッセージで終わる) を順に行い、持ち主と棒に届くメッセージ (guest/winlog.h) と
 * WM_VSCROLL の引数を書く。
 */
#include "winlog.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI SetScrollRange(HWND hwnd, int bar, int min, int max, BOOL redraw);
IMPORT int WINAPI SetScrollPos(HWND hwnd, int bar, int pos, BOOL redraw);
IMPORT int WINAPI GetScrollPos(HWND hwnd, int bar);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI PostMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);

#define SB_CTL 2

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

static HWND bar;

static LRESULT WINAPI owner_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x0115u || msg == 0x0114u) {
        put_window(msg == 0x0115u ? "vscroll" : "hscroll", hwnd);
        put_value(" wparam", (DWORD)wparam);
        put_window(" bar", (HWND)lparam);
        put_value(" pos", (DWORD)GetScrollPos(bar, SB_CTL));
        put("\r\n");
        return 0;
    }
    return naming_proc(hwnd, msg, wparam, lparam);
}

/* (x, y) を押して離す。 */
static void press(const char *name, int x, int y) {
    LPARAM at = (LPARAM)((y << 16) | x);
    call_begin(name);
    PostMessageA(bar, 0x0202u, 0, at);
    call_end(name, (DWORD)SendMessageA(bar, 0x0201u, 1, at));
    drain();
}

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND owner;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("scrollmsg: start\r\n");
    wc.proc = owner_proc;
    wc.instance = module;
    wc.background = (HBRUSH)6;
    wc.class_name = "SakeScrollMsg";
    RegisterClassA(&wc);
    name_next(0, "owner");
    owner = CreateWindowExA(0, "SakeScrollMsg", "owner", 0x00CF0000u, 40, 40, 320, 240, NULL, NULL, module, NULL);
    take_last_input();
    ShowWindow(owner, 5);
    SetForegroundWindow(owner);
    drain();
    on_screen = 1;
    logging = 1;
    name_next(1, "bar");
    call_begin("make");
    bar = CreateWindowExA(0, "SCROLLBAR", "", 0x50000001u, 10, 10, 17, 100, owner, (HMENU)7, module, NULL);
    call_end("make", bar != NULL);
    watch(1, bar, "bar");
    drain();
    call_begin("range");
    call_end("range", (DWORD)SetScrollRange(bar, SB_CTL, 0, 100, TRUE));
    drain();
    call_begin("pos");
    call_end("pos", (DWORD)SetScrollPos(bar, SB_CTL, 50, TRUE));
    drain();
    call_begin("quiet");
    call_end("quiet", (DWORD)SetScrollPos(bar, SB_CTL, 40, FALSE));
    drain();
    press("up", 8, 5);
    press("down", 8, 95);
    press("page_up", 8, 25);
    press("page_down", 8, 75);
    press("thumb", 8, 44);
    call_begin("disable");
    call_end("disable", (DWORD)EnableWindow(bar, FALSE));
    drain();
    press("disabled", 8, 5);
    call_begin("enable");
    call_end("enable", (DWORD)EnableWindow(bar, TRUE));
    drain();
    call_begin("focus");
    call_end("focus", SetFocus(bar) != NULL);
    drain();
    call_begin("blur");
    call_end("blur", SetFocus(owner) != NULL);
    drain();
    logging = 0;
    put("scrollmsg: end\r\n");
    ExitProcess(42);
}
