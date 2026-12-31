/* 子ウィンドウの位置と大きさに CW_USEDEFAULT と負の値を渡すゲスト。 */
#include "user.h"
#include "out.h"

#define WS_CHILD 0x40000000u
#define UNSET ((int)0x80000000u)

IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_CREATE) {
        const CREATESTRUCTA *made = (const CREATESTRUCTA *)lparam;
        if (made->style & (LONG)WS_CHILD) {
            line("  create x", (DWORD)made->x);
            line("  create y", (DWORD)made->y);
            line("  create cx", (DWORD)made->cx);
            line("  create cy", (DWORD)made->cy);
        }
    }
    if ((msg == WM_SIZE || msg == WM_MOVE) && (GetWindowLongA(hwnd, -16) & (LONG)WS_CHILD)) {
        line(msg == WM_SIZE ? "  size" : "  move", (DWORD)lparam);
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void child(HWND parent, HINSTANCE module, const char *name, int x, int y, int cx, int cy) {
    POINT origin = {0, 0};
    RECT rect = {0, 0, 0, 0};
    HWND hwnd;
    put(name);
    put("\r\n");
    hwnd = CreateWindowExA(0, "SakeChildDef", "", WS_CHILD, x, y, cx, cy, parent, NULL, module, NULL);
    ClientToScreen(parent, &origin);
    GetWindowRect(hwnd, &rect);
    line("  left", (DWORD)(rect.left - origin.x));
    line("  top", (DWORD)(rect.top - origin.y));
    line("  width", (DWORD)(rect.right - rect.left));
    line("  height", (DWORD)(rect.bottom - rect.top));
    DestroyWindow(hwnd);
}

void entry(void) {
    WNDCLASSA cls = {0};
    HWND parent;
    HINSTANCE module = GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    cls.proc = proc;
    cls.instance = module;
    cls.class_name = "SakeChildDef";
    RegisterClassA(&cls);
    parent = CreateWindowExA(0, "SakeChildDef", "parent", WS_POPUP, 10, 20, 300, 200, NULL, NULL, module, NULL);
    child(parent, module, "all default", UNSET, UNSET, UNSET, UNSET);
    child(parent, module, "x default", UNSET, 7, 40, 30);
    child(parent, module, "y default", 5, UNSET, 40, 30);
    child(parent, module, "width default", 5, 7, UNSET, 30);
    child(parent, module, "height default", 5, 7, 40, UNSET);
    child(parent, module, "negative width", 5, 7, -40, 30);
    child(parent, module, "negative height", 5, 7, 40, -30);
    ExitProcess(42);
}
