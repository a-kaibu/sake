/*
 * Delphi のダイアログの形のフォームを隠したまま作り、大きさを決めて壊す縦断シナリオ (user32 の CreateWindowExA の WS_EX_DLGMODALFRAME、
 * CS_SAVEBITS・CS_BYTEALIGNWINDOW のクラス、GetSystemMenu・DeleteMenu・EnableMenuItem、GetScrollPos、GetActiveWindow、InvalidateRect)。体験版 c02c の
 * Inno Setup の子 trial.tmp は、見える大きさ 0 のポップアップ (TApplication) を持ち主にして TWizardForm を、初めは拡張の様式 0x101・
 * 様式 0x86C80000 のポップアップで作り、壊してから様式 0x06CA0000 の重なるウィンドウで作り直す。
 *
 * それぞれの呼び出しの間に届くメッセージを入れ子の深さをつけて書き、答えと最後のエラー (前に 1234 にする)、後の長方形・様式・
 * システムメニューの項目を書く。書かないメッセージは guest/ownedwin.c と同じで、待っているうちに届く入力の仕組みのタイマも書かない。終わりに拡張の様式と様式の組の枠を書く。
 */
#include "out.h"
#include "user.h"
#include "gdi.h"

typedef struct {
    HWND hwnd;
    HWND after;
    int x;
    int y;
    int cx;
    int cy;
    UINT flags;
} WINDOWPOS;

typedef struct {
    UINT size;
    UINT mask;
    int min;
    int max;
    UINT page;
    int pos;
    int track;
} SCROLLINFO;

IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT command);
IMPORT BOOL WINAPI IsIconic(HWND hwnd);
IMPORT BOOL WINAPI SetMenu(HWND hwnd, HMENU menu);
IMPORT HMENU WINAPI GetSystemMenu(HWND hwnd, BOOL revert);
IMPORT BOOL WINAPI DeleteMenu(HMENU menu, UINT item, UINT flags);
IMPORT BOOL WINAPI EnableMenuItem(HMENU menu, UINT item, UINT flags);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int item);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);
IMPORT int WINAPI SetScrollInfo(HWND hwnd, int bar, const SCROLLINFO *info, BOOL redraw);
IMPORT int WINAPI GetScrollPos(HWND hwnd, int bar);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);

#define WS_TRIAL 0x94CA0000u
#define WS_VISIBLE 0x10000000u
#define WM_SETICON 0x0080u
#define WM_SETFONT 0x0030u
#define GW_OWNER 4
#define GWL_HWNDPARENT (-8)
#define MARK 1234u
#define WM_WINDOWPOSCHANGING 0x0046u
#define WM_WINDOWPOSCHANGED 0x0047u
#define WM_ERASEBKGND 0x0014u
#define WM_PAINT 0x000Fu
#define WM_ACTIVATEAPP 0x001Cu
#define WM_SETCURSOR 0x0020u
#define WM_GETOBJECT 0x003Du
#define WM_NCCREATE 0x0081u
#define WM_UAHINITMENU 0x0093u
#define WM_KILLFOCUS 0x0008u
#define WM_DWMNCRENDERINGCHANGED 0x031Fu

static int depth;
static HWND owner;
static BOOL watch;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_rect(const char *name, const RECT *rect) {
    put(name);
    put("=");
    put_hex((DWORD)rect->left);
    put(",");
    put_hex((DWORD)rect->top);
    put(",");
    put_hex((DWORD)rect->right);
    put(",");
    put_hex((DWORD)rect->bottom);
}

static void indent(void) {
    int i;
    for (i = 0; i < depth; i++) {
        put("  ");
    }
}

static LRESULT CALLBACK owner_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_DESTROY || msg == 0x0082u || msg == 0x0090u || (watch && (msg == WM_WINDOWPOSCHANGED || msg == WM_KILLFOCUS))) {
        LRESULT result;
        indent();
        put_value("owner msg", msg);
        put("\r\n");
        depth++;
        result = DefWindowProcA(hwnd, msg, wparam, lparam);
        depth--;
        return result;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    RECT before;
    DWORD entered;
    if (msg >= 0xC000u || (msg == 0x007Fu && lparam != 0) || msg == WM_GETOBJECT || msg == WM_DWMNCRENDERINGCHANGED) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    entered = GetLastError();
    indent();
    put("proc");
    put_value(" msg", msg);
    put_value(" error", entered);
    if (msg == WM_SETFONT || msg == WM_UAHINITMENU) {
        put_value(" wparam_given", wparam != 0);
    } else if (msg != WM_ERASEBKGND && msg != WM_PAINT && msg != WM_SETCURSOR) {
        put_value(" wparam", wparam);
    }
    if (msg == WM_SETCURSOR) {
        put_value(" wparam_same", (HWND)wparam == hwnd);
    }
    switch (msg) {
    case WM_NCCALCSIZE:
        before = *(RECT *)lparam;
        put_rect(" before", &before);
        break;
    case WM_WINDOWPOSCHANGING:
    case WM_WINDOWPOSCHANGED: {
        const WINDOWPOS *pos = (const WINDOWPOS *)lparam;
        put_value(" pos", (DWORD)pos->x);
        put(",");
        put_hex((DWORD)pos->y);
        put(",");
        put_hex((DWORD)pos->cx);
        put(",");
        put_hex((DWORD)pos->cy);
        put_value(" flags", pos->flags);
        put_value(" after", pos->after == NULL ? 0u : (pos->after == hwnd ? 1u : 2u));
        break;
    }
    case WM_ACTIVATEAPP:
        break;
    case WM_NCCREATE:
    case WM_CREATE: {
        const CREATESTRUCTA *create = (const CREATESTRUCTA *)lparam;
        HWND parent = GetParent(hwnd);
        put_value(" struct_parent", create->parent == NULL ? 0u : (create->parent == owner ? 1u : 2u));
        put_value(" get_parent", parent == NULL ? 0u : (parent == owner ? 1u : 2u));
        break;
    }
    case WM_SETICON:
        put_value(" lparam_given", lparam != 0);
        break;
    case WM_UAHINITMENU:
    case 0x0024u:
    case WM_ERASEBKGND:
    case WM_PAINT:
    case 0x0094u:
    case 0x0095u:
        break;
    default:
        if (msg != WM_NCCALCSIZE) {
            put_value(" lparam", (DWORD)lparam);
        }
        break;
    }
    put("\r\n");
    depth++;
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    depth--;
    indent();
    put("ret");
    put_value(" msg", msg);
    if (msg == 0x007Fu || msg == WM_SETICON) {
        put_value(" result_zero", result == 0);
    } else {
        put_value(" result", (DWORD)result);
    }
    if (msg == WM_NCCALCSIZE) {
        put_rect(" after", (RECT *)lparam);
    }
    put("\r\n");
    return result;
}

static void drain(HWND window) {
    MSG msg;
    int i;
    for (i = 0; i < 40 && PeekMessageA(&msg, NULL, 0, 0, 1); i++) {
        if (msg.message < 0xC000u && msg.message != WM_DWMNCRENDERINGCHANGED && msg.message != 0x0113u) {
            put_value("peek", msg.message);
            put_value(" same", msg.hwnd == window);
            put("\r\n");
        }
        depth++;
        DispatchMessageA(&msg);
        depth--;
    }
}

static void handle(const char *name, HWND got) {
    DWORD error = GetLastError();
    put_value(name, got == NULL ? 0u : (got == owner ? 1u : 2u));
    put_value(" error", error);
    put("\r\n");
}

static void number(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put_value(name, got);
    put_value(" error", error);
    put("\r\n");
}

static void ask(HWND window) {
    RECT got;
    SetLastError(MARK);
    handle("ask.parent", GetParent(window));
    SetLastError(MARK);
    handle("ask.owner", GetWindow(window, GW_OWNER));
    SetLastError(MARK);
    handle("ask.long_parent", (HWND)GetWindowLongA(window, GWL_HWNDPARENT));
    SetLastError(MARK);
    number("ask.style", (DWORD)GetWindowLongA(window, -16));
    SetLastError(MARK);
    number("ask.ex_style", (DWORD)GetWindowLongA(window, -20));
    SetLastError(MARK);
    number("ask.visible", (DWORD)IsWindowVisible(window));
    SetLastError(MARK);
    number("ask.iconic", (DWORD)IsIconic(window));
    GetWindowRect(window, &got);
    put_rect("ask.window", &got);
    GetClientRect(window, &got);
    put_rect(" client", &got);
    put("\r\n");
}

static void begin(const char *name) {
    put(name);
    put("\r\n");
    depth++;
    SetLastError(MARK);
}

static void done(const char *name, DWORD got) {
    DWORD error = GetLastError();
    depth--;
    put_value(name, got);
    put_value(" error", error);
    put("\r\n");
}

static HWND create(HINSTANCE module, DWORD ex_style, DWORD style, HWND parent) {
    HWND window;
    begin("create");
    window = CreateWindowExA(ex_style, "SakeWizardForm", "WizardForm", style, 0xBF, 0x8B, 0x140, 0xF0, parent, NULL, module, NULL);
    done("created", window != NULL);
    return window;
}

/* Delphi のフォームは作った直後と大きさを決めるたびに、範囲 0..0、1 ページがクライアントの大きさ + 1 の SetScrollInfo を縦横に呼ぶ。 */
static void range(HWND window, const char *name, int bar, UINT page) {
    SCROLLINFO info;
    info.size = sizeof(info);
    info.mask = 0x17u;
    info.min = info.max = info.pos = info.track = 0;
    info.page = page;
    begin(name);
    done("range", (DWORD)SetScrollInfo(window, bar, &info, TRUE));
    begin("scroll_pos");
    done("scroll_pos", (DWORD)GetScrollPos(window, bar));
}

static void items(HMENU menu) {
    int i;
    int count;
    SetLastError(MARK);
    count = GetMenuItemCount(menu);
    number("items", (DWORD)count);
    for (i = 0; i < count && i < 16; i++) {
        put_value("item", GetMenuItemID(menu, i));
        put_value(" state", GetMenuState(menu, (UINT)i, 0x400u));
        put("\r\n");
    }
}

static HMENU system_menu(HWND window) {
    HMENU menu;
    begin("system_menu");
    menu = GetSystemMenu(window, FALSE);
    done("system_menu", menu != NULL);
    items(menu);
    return menu;
}

static void erase(HMENU menu, UINT item, UINT flags) {
    begin("delete");
    done("deleted", (DWORD)DeleteMenu(menu, item, flags));
}

static void enable(HMENU menu, UINT item, UINT flags) {
    begin("enable");
    done("enabled", (DWORD)EnableMenuItem(menu, item, flags));
}

/* 隠れたウィンドウの描き直しの求め。 */
static void invalidate(HWND window, const char *name, const RECT *rect, BOOL erase) {
    begin(name);
    done("invalidate", (DWORD)InvalidateRect(window, rect, erase));
}

static void move(HWND window, const char *name, int x, int y, int cx, int cy) {
    begin(name);
    done("move", (DWORD)SetWindowPos(window, NULL, x, y, cx, cy, 0x14u));
    ask(window);
}

static void finish(HWND window) {
    begin("focus");
    handle("focus", GetFocus());
    done("focused", 0);
    begin("destroy");
    done("destroyed", (DWORD)DestroyWindow(window));
    drain(window);
    begin("active");
    handle("active", GetActiveWindow());
    done("asked", 0);
}

/* 仮のフォント名の付いた枠 (WizardForm)。 */
static void dialog(HINSTANCE module) {
    static const RECT PART = {10, 20, 30, 50};
    HWND window;
    HMENU menu;
    put("dialog\r\n");
    window = create(module, 0x101u, 0x86C80000u, owner);
    ask(window);
    invalidate(window, "invalidate.first", NULL, TRUE);
    invalidate(window, "invalidate.keep", NULL, FALSE);
    invalidate(window, "invalidate.part", &PART, TRUE);
    begin("set_menu");
    done("set_menu", (DWORD)SetMenu(window, NULL));
    range(window, "range.vertical", 1, 0xD4u);
    range(window, "range.horizontal", 0, 0x13Bu);
    menu = system_menu(window);
    erase(menu, 0xF130u, 0u);
    erase(menu, 7u, 0x400u);
    erase(menu, 5u, 0x400u);
    erase(menu, 0xF030u, 0u);
    erase(menu, 0xF020u, 0u);
    erase(menu, 0xF000u, 0u);
    erase(menu, 0xF120u, 0u);
    items(menu);
    begin("icon");
    done("icon", (DWORD)SendMessageA(window, WM_SETICON, 1, 0));
    begin("font");
    done("font", (DWORD)SendMessageA(window, WM_SETFONT, (WPARAM)GetStockObject(17), 1));
    move(window, "move.wide", 0xBF, 0x8B, 0x201, 0xF0);
    move(window, "move.high", 0xBF, 0x8B, 0x201, 0x18F);
    move(window, "move.place", 0x160, 0xF0, 0x201, 0x18F);
    move(window, "move.same", 0x160, 0xF0, 0x201, 0x18F);
    drain(window);
    finish(window);
}

/* 作り直した枠 (題名の欄・システムメニュー・最小化のボタンの重なるウィンドウ)。 */
static void wizard(HINSTANCE module) {
    HWND window;
    HMENU menu;
    put("wizard\r\n");
    window = create(module, 0u, 0x06CA0000u, owner);
    ask(window);
    begin("set_menu");
    done("set_menu", (DWORD)SetMenu(window, NULL));
    range(window, "range.vertical", 1, 0xD4u);
    range(window, "range.horizontal", 0, 0x13Bu);
    menu = system_menu(window);
    enable(menu, 0xF030u, 1u);
    enable(menu, 0xF030u, 1u);
    enable(menu, 0xF030u, 0u);
    enable(menu, 0xF060u, 1u);
    enable(menu, 0x1234u, 1u);
    items(menu);
    begin("icon");
    done("icon", (DWORD)SendMessageA(window, WM_SETICON, 1, (LPARAM)LoadIconA(NULL, (LPCSTR)32512)));
    move(window, "move.wide", 0xBF, 0x8B, 0x201, 0x18F);
    drain(window);
    finish(window);
}

/* 拡張の様式ごとの枠: 渡した様式・拡張の様式と、付いたもの。 */
static void frames(HINSTANCE module) {
    static const DWORD EX[] = {0x101u, 0x001u, 0x100u, 0x000u, 0x101u, 0x001u, 0x000u, 0x001u};
    static const DWORD STYLES[] = {0x80C80000u, 0x80C80000u, 0x80C80000u, 0x80C80000u, 0x80CA0000u, 0x80C00000u, 0x80C00000u, 0x00CA0000u};
    int i;
    for (i = 0; i < 8; i++) {
        HWND window;
        put_value("frame ex", EX[i]);
        put_value(" style", STYLES[i]);
        put("\r\n");
        window = create(module, EX[i], STYLES[i], i % 2 == 0 ? NULL : owner);
        ask(window);
        begin("destroy");
        done("destroyed", (DWORD)DestroyWindow(window));
    }
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    MSG msg;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wizpop: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = owner_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = LoadIconA(NULL, (LPCSTR)32512);
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeOwnerApp";
    put_value("class.owner", RegisterClassA(&wc) != 0);
    wc.style = 0x2808u;
    wc.proc = proc;
    wc.icon = NULL;
    wc.class_name = "SakeWizardForm";
    SetLastError(MARK);
    put_value(" class.form", RegisterClassA(&wc) != 0);
    put_value(" error", GetLastError());
    put("\r\n");
    owner = CreateWindowExA(0, "SakeOwnerApp", "SakeOwnerApp", WS_TRIAL, 512, 384, 0, 0, NULL, NULL, module, NULL);
    while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
        DispatchMessageA(&msg);
    }
    begin("active");
    handle("active", GetActiveWindow());
    done("asked", 0);
    dialog(module);
    wizard(module);
    frames(module);
    put("wizpop: end\r\n");
    ExitProcess(42);
}
