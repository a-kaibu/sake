/*
 * プロセスで最初の SM_CXSIZE の準備 (重なるウィンドウの CreateWindowExA・AdjustWindowRect・GetSystemMetrics(SM_CXSIZE)
 * が共にし、最後のエラーを 0 にする) を、メニューを作って変える CreateMenu・CreatePopupMenu・AppendMenuA・InsertMenuA・
 * ModifyMenuA・GetMenuStringA が済ませないかの縦断シナリオ (user32)。guest/menuinfo.c と同じに、ウィンドウを作る前に呼ぶ。
 *
 * それぞれの前に最後のエラーを 1234 にして呼び、後の最後のエラーを書く。次に AdjustWindowRect (準備がまだなら最後のエラーが
 * 0 になる) と、NScripter の様式の重なるウィンドウを作り、各メッセージの最後のエラーを書く。
 */
#include "out.h"
#include "user.h"

IMPORT HMENU WINAPI CreateMenu(void);
IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT id, LPCSTR text);
IMPORT BOOL WINAPI InsertMenuA(HMENU menu, UINT item, UINT flags, UINT id, LPCSTR text);
IMPORT BOOL WINAPI ModifyMenuA(HMENU menu, UINT item, UINT flags, UINT id, LPCSTR text);
IMPORT int WINAPI GetMenuStringA(HMENU menu, UINT item, char *text, int size, UINT flags);
IMPORT BOOL WINAPI AdjustWindowRect(RECT *rect, DWORD style, BOOL menu);

#define WS_NSCRIPTER 0x02CA0000u
#define MARK 1234u

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    DWORD entered = GetLastError();
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    put_value("  msg", msg < 0xC000u ? msg : 0xC000u);
    put_value(" entered", entered);
    put_value(" left", GetLastError());
    put("\r\n");
    return result;
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    HWND window;
    RECT rect;
    HMENU menu;
    char text[16];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oncemenutext: start\r\n");
    module = GetModuleHandleA(NULL);
    SetLastError(MARK);
    put_value("pre.create", CreateMenu() != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    menu = CreatePopupMenu();
    put_value("pre.popup", menu != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("pre.append", (DWORD)AppendMenuA(menu, 0, 1, "one"));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("pre.insert", (DWORD)InsertMenuA(menu, 1, 0, 2, "two"));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("pre.modify", (DWORD)ModifyMenuA(menu, 2, 0, 3, "three"));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("pre.string", (DWORD)GetMenuStringA(menu, 3, text, sizeof text, 0));
    put_value(" error", GetLastError());
    put("\r\n");
    rect.left = 0;
    rect.top = 0;
    rect.right = 640;
    rect.bottom = 480;
    SetLastError(MARK);
    put_value("pre.adjust", (DWORD)AdjustWindowRect(&rect, WS_NSCRIPTER, TRUE));
    put_value(" error", GetLastError());
    put("\r\n");
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeOnce";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    SetLastError(MARK);
    window = CreateWindowExA(0, "SakeOnce", "once", WS_NSCRIPTER, 0, 0, 656, 539, NULL, NULL, module, NULL);
    put_value("window", window != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("destroy", (DWORD)DestroyWindow(window));
    put_value(" error", GetLastError());
    put("\r\n");
    put("oncemenutext: end\r\n");
    ExitProcess(42);
}
