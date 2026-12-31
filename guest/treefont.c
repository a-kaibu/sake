/*
 * 木の一覧 (comctl32 の SysTreeView32) の WM_SETFONT が項目の高さと字下げをどう変えるかを問うゲスト。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI InitCommonControlsEx(const DWORD *init);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT HANDLE WINAPI CreateFontA(int height, int width, int escapement, int orientation, int weight, DWORD italic, DWORD underline,
                                 DWORD strike, DWORD charset, DWORD out_precision, DWORD clip, DWORD quality, DWORD pitch, LPCSTR face);
IMPORT BOOL WINAPI DeleteObject(HANDLE object);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE object);
IMPORT BOOL WINAPI GetTextMetricsA(HANDLE dc, void *metrics);
IMPORT HANDLE WINAPI GetDC(HWND hwnd);
IMPORT HANDLE WINAPI ImageList_Create(int cx, int cy, UINT flags, int initial, int grow);

#define TVM_SETIMAGELIST 0x1109u

#define TVM_GETINDENT 0x1106u
#define TVM_GETITEMHEIGHT 0x111Cu
#define TVM_SETITEMHEIGHT 0x111Bu
#define TVM_GETVISIBLECOUNT 0x1110u
#define WM_SETFONT 0x0030u
#define WM_GETFONT 0x0031u

static void report(const char *label, HWND tree) {
    put(label);
    line(".height", (DWORD)SendMessageA(tree, TVM_GETITEMHEIGHT, 0, 0));
    put(label);
    line(".indent", (DWORD)SendMessageA(tree, TVM_GETINDENT, 0, 0));
    put(label);
    line(".visible", (DWORD)SendMessageA(tree, TVM_GETVISIBLECOUNT, 0, 0));
}

static void metrics(HANDLE font) {
    int got[14];
    HANDLE dc = GetDC(NULL);
    HANDLE old = SelectObject(dc, font);
    GetTextMetricsA(dc, got);
    SelectObject(dc, old);
    line("tm.height", (DWORD)got[0]);
    line("tm.external", (DWORD)got[4]);
}

static LRESULT WINAPI proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void images(HWND tree, HANDLE font) {
    static const int sides[] = {8, 16, 20, 32};
    int at;
    for (at = 0; at < 4; at++) {
        SendMessageA(tree, TVM_SETIMAGELIST, 0, (LPARAM)ImageList_Create(sides[at], sides[at], 0x20u, 1, 1));
        line("side", (DWORD)sides[at]);
        report("imaged", tree);
        SendMessageA(tree, WM_SETFONT, (WPARAM)font, 1);
        report("refonted", tree);
    }
    SendMessageA(tree, TVM_SETIMAGELIST, 0, 0);
    report("unimaged", tree);
}

static void reset(HWND tree, HANDLE font) {
    LRESULT first = SendMessageA(tree, WM_GETFONT, 0, 0);
    line("first_null", first == 0);
    SendMessageA(tree, WM_SETFONT, (WPARAM)font, 0);
    SendMessageA(tree, WM_SETFONT, 0, 0);
    line("back", SendMessageA(tree, WM_GETFONT, 0, 0) == first);
    report("reset", tree);
}

static HWND make(HWND parent) {
    return CreateWindowExA(0, "SysTreeView32", "", 0x40000000u | 0x0001u | 0x0002u | 0x0004u, 0, 0, 200, 200, parent, NULL, NULL, NULL);
}

void entry(void) {
    static const int heights[] = {-8, -11, -12, -13, -15, -16, -19, -24, -32, 10, 20};
    static const char *faces[] = {"MS Shell Dlg", "Arial", "Tahoma"};
    DWORD init[2] = {8, 0x0002u};
    WNDCLASSA wc;
    HWND parent;
    int face;
    int at;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("init", (DWORD)InitCommonControlsEx(init));
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeTreeParent";
    RegisterClassA(&wc);
    parent = CreateWindowExA(0, "SakeTreeParent", "", 0, 0, 0, 300, 300, NULL, NULL, wc.instance, NULL);
    for (face = 0; face < 3; face++) {
        for (at = 0; at < 11; at++) {
            HWND tree = make(parent);
            HANDLE font = CreateFontA(heights[at], 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, faces[face]);
            put(faces[face]);
            put(" ");
            put_hex((DWORD)heights[at]);
            put("\r\n");
            metrics(font);
            report("before", tree);
            line("set", (DWORD)SendMessageA(tree, WM_SETFONT, (WPARAM)font, 1));
            line("same", SendMessageA(tree, WM_GETFONT, 0, 0) == (LRESULT)font);
            report("after", tree);
            if (at == 0) {
                line("set_height", (DWORD)SendMessageA(tree, TVM_SETITEMHEIGHT, 30, 0));
                SendMessageA(tree, WM_SETFONT, (WPARAM)font, 0);
                report("kept", tree);
                line("null", (DWORD)SendMessageA(tree, WM_SETFONT, 0, 0));
                line("font_null", SendMessageA(tree, WM_GETFONT, 0, 0) == 0);
                report("nullfont", tree);
            }
            images(tree, font);
            DestroyWindow(tree);
            tree = make(parent);
            reset(tree, font);
            DestroyWindow(tree);
            tree = CreateWindowExA(0, "SysTreeView32", "", 0x40000000u | 0x4007u, 0, 0, 200, 200, parent, NULL, NULL, NULL);
            report("odd_before", tree);
            SendMessageA(tree, WM_SETFONT, (WPARAM)font, 0);
            report("odd_after", tree);
            SendMessageA(tree, TVM_SETIMAGELIST, 0, (LPARAM)ImageList_Create(17, 17, 0x20u, 1, 1));
            report("odd_imaged", tree);
            DestroyWindow(tree);
            DeleteObject(font);
        }
    }
    ExitProcess(42);
}
