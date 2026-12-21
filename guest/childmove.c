/*
 * 隠れた親の中の、ゲストのクラスの子を MoveWindow で動かし、ShowWindow(SW_HIDE) で隠す縦断シナリオ。体験版 206195984562
 * (WinRAR の自己解凍書庫) は、隠れたダイアログの中に作った子に HTML の部品を置き、子の大きさを変えるたびに部品の長方形を直す。
 *
 * 動かす間・隠す間に親と子の手続きに届くメッセージを、WINDOWPOS と NCCALCSIZE_PARAMS の全ての欄と一緒に書く (guest/winlog.h)。
 * WS_VISIBLE の無い子、WS_VISIBLE の子、WS_EX_CLIENTEDGE の子のそれぞれで、位置と大きさ・位置だけ・大きさだけ・今と同じ
 * 長方形・描き直しを求めない移動・大きさ 0 と負の位置を問い、WS_VISIBLE の子は隠してもう一度隠し、見せて、壊す。
 */
#include "winlog.h"

IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int cmd);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);

#define WS_EX_CLIENTEDGE 0x200u
#define SW_HIDE 0
#define SW_SHOW 5

static HINSTANCE module;

static HWND child(HWND parent, int slot, const char *name, DWORD style, DWORD ex_style) {
    HWND window;
    name_next(slot, name);
    window = CreateWindowExA(ex_style, "SakeMoved", NULL, style, 10, 20, 100, 50, parent, (HMENU)7, module, NULL);
    put_family(name, window);
    return window;
}

static void move(const char *call, const char *name, HWND hwnd, int x, int y, int cx, int cy, BOOL repaint) {
    call_begin(call);
    call_end(call, (DWORD)MoveWindow(hwnd, x, y, cx, cy, repaint));
    put_family(name, hwnd);
}

static void moves(const char *name, HWND hwnd) {
    move("both", name, hwnd, 30, 5, 200, 80, TRUE);
    move("position", name, hwnd, 40, 15, 200, 80, TRUE);
    move("size", name, hwnd, 40, 15, 120, 90, TRUE);
    move("same", name, hwnd, 40, 15, 120, 90, TRUE);
    move("quiet", name, hwnd, 1, 2, 60, 70, FALSE);
    move("empty", name, hwnd, -5, -6, 0, 0, TRUE);
    move("back", name, hwnd, 10, 20, 100, 50, TRUE);
}

static void show(const char *call, const char *name, HWND hwnd, int command) {
    call_begin(call);
    call_end(call, (DWORD)ShowWindow(hwnd, command));
    put_family(name, hwnd);
}

void entry(void) {
    WNDCLASSA wc;
    HWND parent, hidden, shown, edged;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childmove: start\r\n");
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
    wc.class_name = "SakeMoved";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    parent = CreateWindowExA(0, "SakeMoved", "SakeMoved", 0x02CF0000u, 100, 60, 640, 480, NULL, NULL, module, NULL);
    watch(0, parent, "parent");
    drain();
    logging = 1;
    hidden = child(parent, 1, "hidden", 0x40000000u, 0);
    moves("hidden", hidden);
    show("hide.hidden", "hidden", hidden, SW_HIDE);
    shown = child(parent, 2, "shown", 0x50000000u, 0);
    moves("shown", shown);
    show("hide", "shown", shown, SW_HIDE);
    show("hide.again", "shown", shown, SW_HIDE);
    move("moved.hidden", "shown", shown, 3, 4, 50, 60, TRUE);
    show("show", "shown", shown, SW_SHOW);
    call_begin("update");
    call_end("update", (DWORD)UpdateWindow(shown));
    edged = child(parent, 3, "edged", 0x40000000u, WS_EX_CLIENTEDGE);
    moves("edged", edged);
    drain();
    call_begin("destroy.shown");
    call_end("destroy.shown", (DWORD)DestroyWindow(shown));
    call_begin("destroy.parent");
    call_end("destroy.parent", (DWORD)DestroyWindow(parent));
    put("childmove: end\r\n");
    ExitProcess(42);
}
