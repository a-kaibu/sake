/*
 * 最大化したウィンドウのメニューの行の、開くもののない項目をマウスで押すゲスト (user32、Castle of the Winds の Inventory!)。
 *
 * guest/showmax.c の最大化の後に、システムメニューの項目を書き、行の項目を SendInput で押して離し、本体の手続きに届くメッセージを
 * 書く。メニューのハンドルは実行のたびに変わるので、行・システムメニュー・他の名前で書く。同じ実行ファイルを Windows 実機と sake で
 * 動かし、標準出力と終了コードを比べる。
 */
#define AFTER_MAXIMIZE click_bar_when_zoomed
#include "showmax.c"

typedef struct {
    DWORD type;
    LONG dx;
    LONG dy;
    DWORD data;
    DWORD flags;
    DWORD time;
    DWORD extra;
} MOUSE_INPUT;

IMPORT LRESULT WINAPI CallWindowProcA(WNDPROC proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI SetCursorPos(int x, int y);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT HMENU WINAPI GetMenu(HWND hwnd);
IMPORT HMENU WINAPI GetSystemMenu(HWND hwnd, BOOL revert);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);

static WNDPROC named_proc;
static HMENU system_menu_handle;
static HMENU bar_handle;

static void put_menu(const char *name, HMENU menu) {
    put(name);
    put(menu == NULL ? "=0" : menu == bar_handle ? "=bar" : menu == system_menu_handle ? "=system" : "=other");
}

/* ハンドルを引数に持つメッセージは名前で書き、他は番号と引数を書く。書くメッセージは下の手続き (naming_proc) を通さず既定の処理へ渡す。 */
static LRESULT CALLBACK menu_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (!logging) {
        return CallWindowProcA(named_proc, hwnd, msg, wparam, lparam);
    }
    /* マウスの位置と外からの問い合わせで来るかどうかが変わるものと、回ごとに数の変わる文書に無い 0x92 は書かない。 */
    if (msg == 0x0020u || msg == 0x0084u || msg == 0x0092u || msg == 0x00a0u || msg == 0x0200u || msg == 0x02a2u || msg == 0x000du || msg == 0x000eu) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    indent();
    put_value("msg", msg);
    if (msg == 0x0116u || msg == 0x0117u) {
        put_menu(" menu", (HMENU)wparam);
        put_value(" lparam", (DWORD)lparam);
    } else if (msg == 0x011fu || msg == 0x0125u) {
        put_value(" wparam", wparam);
        put_menu(" menu", (HMENU)lparam);
    } else if (msg == 0x0111u || msg == 0x0112u || msg == 0x0211u || msg == 0x0212u || msg == 0x0121u) {
        put_value(" wparam", wparam);
        if (msg != 0x0121u) {
            put_value(" lparam", (DWORD)lparam);
        }
    }
    put("\r\n");
    depth++;
    {
        LRESULT result = DefWindowProcA(hwnd, msg, wparam, lparam);
        depth--;
        return result;
    }
}

static void list_system_menu(HMENU menu) {
    int at;
    for (at = 0; at < GetMenuItemCount(menu); at++) {
        put_value("item", GetMenuItemID(menu, at));
        put_value(" state", GetMenuState(menu, (UINT)at, 0x400u));
        put("\r\n");
    }
}

static void click_bar_when_zoomed(HWND window, HINSTANCE module) {
    static MOUSE_INPUT inputs[2];
    static MSG msg;
    POINT at = {12, -10};
    (void)module;
    SetFocus(window);
    take_last_input();
    SetForegroundWindow(window);
    drain();
    bar_handle = GetMenu(window);
    ClientToScreen(window, &at);
    SetCursorPos(at.x, at.y);
    Sleep(200);
    drain();
    named_proc = (WNDPROC)SetWindowLongA(window, -4, (LONG)menu_proc);
    inputs[0].flags = 2;
    inputs[1].flags = 4;
    logging = 1;
    put("click\r\n");
    SendInput(2, inputs, sizeof inputs[0]);
    Sleep(100);
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        if (msg.hwnd == window && msg.message != 0x000fu) {
            put_value("peek", msg.message);
            put_value(" wparam", msg.wparam);
            put("\r\n");
        }
        DispatchMessageA(&msg);
    }
    logging = 0;
    state("clicked", window);
    system_menu_handle = GetSystemMenu(window, 0);
    list_system_menu(system_menu_handle);
}
