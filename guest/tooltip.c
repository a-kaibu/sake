/*
 * Common-Controls 6 の manifest のあるプロセスで、Notepad++ が作る形の tooltips_class32 (CreateWindowExW、様式 3、大きさ 0、持ち主あり) を問うゲスト。
 *
 * 持ち主に届くメッセージの番号、様式、見えるか、持ち主、大きさ、道具の数、タブの TCM_SETTOOLTIPS の答えを書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef void *HWND;
typedef unsigned int UINT;
typedef __SIZE_TYPE__ WPARAM;
typedef __PTRDIFF_TYPE__ LPARAM;
typedef __PTRDIFF_TYPE__ LRESULT;
typedef LRESULT(__stdcall *WNDPROC)(HWND, UINT, WPARAM, LPARAM);

typedef struct {
    UINT style;
    WNDPROC proc;
    int class_extra;
    int window_extra;
    HANDLE instance;
    HANDLE icon;
    HANDLE cursor;
    HANDLE background;
    const WCHAR *menu_name;
    const WCHAR *class_name;
} WNDCLASSW;

typedef struct {
    LONG left, top, right, bottom;
} RECT;

typedef struct {
    UINT size;
    UINT flags;
    HWND hwnd;
    WPARAM id;
    RECT rect;
    HANDLE instance;
    WCHAR *text;
    LPARAM param;
    void *reserved;
} TOOLINFOW;

IMPORT BOOL WINAPI InitCommonControlsEx(const DWORD *init);
IMPORT unsigned short WINAPI RegisterClassW(const WNDCLASSW *wc);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex, const WCHAR *cls, const WCHAR *title, DWORD style, int x, int y, int w, int h, HWND parent, HANDLE menu, HANDLE instance, void *param);
IMPORT LRESULT WINAPI SendMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LRESULT WINAPI DefWindowProcW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LONG WINAPI GetWindowLongW(HWND hwnd, int index);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT BOOL WINAPI IsWindowUnicode(HWND hwnd);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT command);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT HANDLE WINAPI GetModuleHandleW(const WCHAR *name);

#define WS_POPUP 0x80000000u
#define WS_CHILD 0x40000000u
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define GW_OWNER 4u
#define TTM_GETTOOLCOUNT 0x040Du
#define TTM_SETMAXTIPWIDTH 0x0418u
#define TTM_ADDTOOLW 0x0432u
#define TCM_GETTOOLTIPS 0x132Du
#define TCM_SETTOOLTIPS 0x132Eu
#define TTF_SUBCLASS 0x10u

static int logging;

static LRESULT __stdcall parent_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging) {
        line("parent msg", msg);
    }
    return DefWindowProcW(hwnd, msg, wparam, lparam);
}

static void describe(HWND tip, HWND owner) {
    RECT r = {0, 0, 0, 0};
    line("style", (DWORD)GetWindowLongW(tip, GWL_STYLE));
    line("exstyle", (DWORD)GetWindowLongW(tip, GWL_EXSTYLE));
    line("visible", (DWORD)IsWindowVisible(tip));
    line("unicode", (DWORD)IsWindowUnicode(tip));
    line("owned", (DWORD)(GetWindow(tip, GW_OWNER) == owner));
    line("rect", (DWORD)GetWindowRect(tip, &r));
    line(" left", (DWORD)r.left);
    line(" top", (DWORD)r.top);
    line(" width", (DWORD)(r.right - r.left));
    line(" height", (DWORD)(r.bottom - r.top));
    line("tools", (DWORD)SendMessageW(tip, TTM_GETTOOLCOUNT, 0, 0));
}

void entry(void) {
    static const WCHAR PARENT[] = {'S', 'a', 'k', 'e', 'T', 'i', 'p', 0};
    static const WCHAR TIPS[] = {'t', 'o', 'o', 'l', 't', 'i', 'p', 's', '_', 'c', 'l', 'a', 's', 's', '3', '2', 0};
    static const WCHAR TAB[] = {'S', 'y', 's', 'T', 'a', 'b', 'C', 'o', 'n', 't', 'r', 'o', 'l', '3', '2', 0};
    static const WCHAR EMPTY[] = {0};
    static WCHAR TEXT[] = {'t', 'i', 'p', 0};
    static const DWORD INIT[2] = {8, 0x8};
    WNDCLASSW wc = {0};
    HWND parent, tab, tip;
    TOOLINFOW info = {0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("tooltip: start\r\n");
    line("init", (DWORD)InitCommonControlsEx(INIT));
    wc.proc = parent_proc;
    wc.instance = GetModuleHandleW(NULL);
    wc.class_name = PARENT;
    line("class", (DWORD)(RegisterClassW(&wc) != 0));
    parent = CreateWindowExW(0, PARENT, EMPTY, WS_POPUP, 0, 0, 200, 100, NULL, NULL, wc.instance, NULL);
    tab = CreateWindowExW(0, TAB, EMPTY, WS_CHILD, 0, 0, 200, 40, parent, NULL, wc.instance, NULL);
    logging = 1;
    tip = CreateWindowExW(0, TIPS, NULL, 3, 0, 0, 0, 0, parent, NULL, wc.instance, NULL);
    line("tip", (DWORD)(tip != NULL));
    logging = 0;
    describe(tip, parent);
    logging = 1;
    line("settooltips", (DWORD)SendMessageW(tab, TCM_SETTOOLTIPS, (WPARAM)tip, 0));
    line("gettooltips", (DWORD)(SendMessageW(tab, TCM_GETTOOLTIPS, 0, 0) == (LRESULT)tip));
    line("maxwidth", (DWORD)SendMessageW(tip, TTM_SETMAXTIPWIDTH, 0, 300));
    line("maxwidth", (DWORD)SendMessageW(tip, TTM_SETMAXTIPWIDTH, 0, 400));
    info.size = sizeof info;
    info.flags = TTF_SUBCLASS;
    info.hwnd = parent;
    info.id = 1;
    info.rect.right = 10;
    info.rect.bottom = 10;
    info.text = TEXT;
    line("addtool", (DWORD)SendMessageW(tip, TTM_ADDTOOLW, 0, (LPARAM)&info));
    logging = 0;
    describe(tip, parent);
    put("tooltip: end\r\n");
    ExitProcess(42);
}
