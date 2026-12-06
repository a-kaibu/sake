/*
 * プロセスで最初の SM_CXSIZE の準備 (重なるウィンドウの CreateWindowExA・AdjustWindowRect・GetSystemMetrics(SM_CXSIZE)
 * が共にし、最後のエラーを 0 にする) を、SetMenuItemInfoA が済ませないかの縦断シナリオ (user32)。
 *
 * メニューを読み、最後のエラーを 1234 にして SetMenuItemInfoA (MIIM_STATE、MFS_CHECKED) を呼び、後の最後のエラーを
 * 書く。次に AdjustWindowRect (準備がまだなら最後のエラーが 0 になる) と、NScripter の様式の重なるウィンドウを作り、
 * 各メッセージの最後のエラーを書く。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI AdjustWindowRect(RECT *rect, DWORD style, BOOL menu);
IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);

typedef struct {
    UINT size;
    UINT mask;
    UINT type;
    UINT state;
    UINT id;
    HMENU sub;
    void *checked;
    void *unchecked;
    DWORD data;
    char *text;
    UINT text_length;
} MENUITEMINFOA;

IMPORT BOOL WINAPI SetMenuItemInfoA(HMENU menu, UINT item, BOOL by_position, const MENUITEMINFOA *info);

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
    MENUITEMINFOA info;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oncesetitem: start\r\n");
    module = GetModuleHandleA(NULL);
    menu = LoadMenuA(module, "IDR_MENU");
    info.size = sizeof info;
    info.mask = 1;
    info.type = 0;
    info.state = 8;
    info.id = 0;
    info.sub = NULL;
    info.checked = NULL;
    info.unchecked = NULL;
    info.data = 0;
    info.text = NULL;
    info.text_length = 0;
    SetLastError(MARK);
    put_value("pre.setitem", (DWORD)SetMenuItemInfoA(menu, 40002, FALSE, &info));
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
    put("oncesetitem: end\r\n");
    ExitProcess(42);
}
