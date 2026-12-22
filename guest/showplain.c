/*
 * メニューの行の無い枠つきの重なるウィンドウを見せる縦断シナリオ (user32 の ShowWindow(SW_SHOWDEFAULT) と UpdateWindow)。
 * 古い体験版 (0b71) は拡張の様式 WS_EX_ACCEPTFILES | WS_EX_CONTROLPARENT | WS_EX_APPWINDOW (0x50010)、様式 WS_CAPTION |
 * WS_SYSMENU | WS_MINIMIZEBOX (0x00CA0000)、位置 (0x68, 0x40)・大きさ 0x330x0x27F のメニューの無い隠れたウィンドウを作って見せる。
 *
 * 書き方は guest/showpopcap.c と同じ: 作る間と、ShowWindow と UpdateWindow の間と、その後に取り出すメッセージ (PeekMessageA
 * で PM_REMOVE、無くなるまで、多くて 40) を入れ子の深さをつけて全て書き、後にウィンドウとクライアントの長方形を書いて壊す。
 * WM_GETMINMAXINFO・WM_NCCREATE・WM_CREATE の lParam (番地)、他のプロセスが送る WM_GETOBJECT は書かない。
 */
#include "out.h"
#include "user.h"
#include "showlog.h"

IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT void *WINAPI GetStockObject(int object);

#define WS_TRIAL 0x00CA0000u
#define WS_EX_TRIAL 0x00050010u
#define SW_SHOWDEFAULT 10
#define BLACK_BRUSH 4

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    RECT got;
    HWND window;
    MSG msg;
    int i;
    BOOL done;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("showplain: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    class_icon = LoadIconA(NULL, (LPCSTR)32512);
    wc.icon = class_icon;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = GetStockObject(BLACK_BRUSH);
    wc.menu_name = NULL;
    wc.class_name = "SakeShowPlain";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    put("create.call\r\n");
    depth++;
    window = CreateWindowExA(WS_EX_TRIAL, "SakeShowPlain", "SakeShowPlain", WS_TRIAL, 0x68, 0x40, 0x330, 0x27f, NULL, NULL,
                             module, NULL);
    depth--;
    put_value("window", window != NULL);
    put("\r\n");

    put("show.call\r\n");
    SetLastError(MARK);
    depth++;
    done = ShowWindow(window, SW_SHOWDEFAULT);
    depth--;
    put_value("show", (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
    put("update.call\r\n");
    SetLastError(MARK);
    depth++;
    done = UpdateWindow(window);
    depth--;
    put_value("update", (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
    for (i = 0; i < 40 && PeekMessageA(&msg, NULL, 0, 0, 1); i++) {
        if (msg.message < 0xC000u) {
            put_value("peek", msg.message);
            put_value(" same", msg.hwnd == window);
            put("\r\n");
        }
        depth++;
        DispatchMessageA(&msg);
        depth--;
    }
    SetLastError(MARK);
    GetWindowRect(window, &got);
    put_rect("rects window", &got);
    put_value(" error", GetLastError());
    SetLastError(MARK);
    GetClientRect(window, &got);
    put_rect(" client", &got);
    put_value(" error", GetLastError());
    put("\r\n");
    put("destroy.call\r\n");
    SetLastError(MARK);
    done = DestroyWindow(window);
    put_value("destroy", (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
    put("showplain: end\r\n");
    ExitProcess(42);
}
