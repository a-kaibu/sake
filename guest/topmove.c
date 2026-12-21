/*
 * 隠れた重なるウィンドウを、位置だけ・大きさだけ・描き直しを求めずに MoveWindow で動かし、中の子がついて行くかを問う縦断シナリオ
 * (user32 の MoveWindow)。guest/movewin.c は位置と大きさが共に変わる移動と、今と同じ長方形だけを問う。
 *
 * 動かす間に親と子の手続きに届くメッセージを、WINDOWPOS と NCCALCSIZE_PARAMS の全ての欄と一緒に書く (guest/winlog.h)。
 * 親には WS_VISIBLE の無い子と WS_VISIBLE の子を置き、動かすたびに三つの長方形を書く。
 */
#include "winlog.h"

IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);

static HINSTANCE module;
static HWND parent, hidden, shown;

static void move(const char *call, int x, int y, int cx, int cy, BOOL repaint) {
    call_begin(call);
    call_end(call, (DWORD)MoveWindow(parent, x, y, cx, cy, repaint));
    put_family("parent", parent);
    put_family("hidden", hidden);
    put_family("shown", shown);
}

void entry(void) {
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("topmove: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = naming_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = (HBRUSH)6;
    wc.menu_name = NULL;
    wc.class_name = "SakeTopMove";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    parent = CreateWindowExA(0, "SakeTopMove", "SakeTopMove", 0x02CA0000u, 100, 60, 640, 480, NULL, NULL, module, NULL);
    watch(0, parent, "parent");
    hidden = CreateWindowExA(0, "SakeTopMove", NULL, 0x40000000u, 10, 20, 100, 50, parent, (HMENU)7, module, NULL);
    watch(1, hidden, "hidden");
    shown = CreateWindowExA(0, "SakeTopMove", NULL, 0x50000000u, 30, 40, 60, 30, parent, (HMENU)8, module, NULL);
    watch(2, shown, "shown");
    drain();
    logging = 1;
    move("position", 120, 90, 640, 480, TRUE);
    move("both", 110, 70, 600, 400, TRUE);
    move("size", 110, 70, 500, 300, TRUE);
    move("position.again", 20, 30, 500, 300, TRUE);
    move("same", 20, 30, 500, 300, TRUE);
    move("quiet", 40, 50, 520, 330, FALSE);
    move("quiet.position", 60, 55, 520, 330, FALSE);
    move("quiet.size", 60, 55, 480, 310, FALSE);
    call_begin("destroy");
    call_end("destroy", (DWORD)DestroyWindow(parent));
    put("topmove: end\r\n");
    ExitProcess(42);
}
