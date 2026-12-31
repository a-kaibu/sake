/* 組み込みのコントロールへの WM_SETFONT (LPARAM は描き直すかの値) と WM_GETFONT のゲスト。 */
#include "user.h"
#include "out.h"

#define WS_CHILD 0x40000000u
#define WM_SETFONT 0x30u
#define WM_GETFONT 0x31u
#define DEFAULT_GUI_FONT 17

IMPORT HWND WINAPI CreateWindowExA(DWORD ex, const char *cls, const char *title, DWORD style, int x, int y, int w, int h, HWND parent, HMENU menu, HINSTANCE instance, void *param);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LRESULT WINAPI SendMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT void *WINAPI GetStockObject(int index);

static LRESULT CALLBACK parent_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void control(HWND parent, const char *class_name) {
    void *font = GetStockObject(DEFAULT_GUI_FONT);
    HWND hwnd = CreateWindowExA(0, class_name, "a", WS_CHILD, 0, 0, 80, 24, parent, NULL, NULL, NULL);
    put(class_name);
    put("\r\n");
    line("made", hwnd != NULL);
    line("set", (DWORD)SendMessageA(hwnd, WM_SETFONT, (WPARAM)font, 1));
    line("kept", (void *)SendMessageA(hwnd, WM_GETFONT, 0, 0) == font);
    line("set wide", (DWORD)SendMessageW(hwnd, WM_SETFONT, (WPARAM)font, 1));
    line("kept", (void *)SendMessageW(hwnd, WM_GETFONT, 0, 0) == font);
}

void entry(void) {
    HWND parent;
    WNDCLASSA cls = {0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    cls.proc = parent_proc;
    cls.instance = GetModuleHandleA(NULL);
    cls.class_name = "SakeSetFont";
    RegisterClassA(&cls);
    parent = CreateWindowExA(0, "SakeSetFont", "parent", 0, 0, 0, 200, 150, NULL, NULL, cls.instance, NULL);
    control(parent, "BUTTON");
    control(parent, "STATIC");
    control(parent, "EDIT");
    ExitProcess(42);
}
