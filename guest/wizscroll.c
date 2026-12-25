/*
 * ダイアログの形の枠 (WS_EX_DLGMODALFRAME) の隠れたウィンドウの SetScrollInfo と GetScrollPos の縦断シナリオ。枠を描き直すたびに届く
 * WM_GETICON と最後のエラーを、アイコンを置いた枠・置かない枠・普通の枠で比べる。書き方は guest/wizpop.c と同じ。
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

static void handle(const char *name, HWND got) {
    DWORD error = GetLastError();
    put_value(name, got == NULL ? 0u : (got == owner ? 1u : 2u));
    put_value(" error", error);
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

static void ranged(HWND window, const char *name, int bar, int max, UINT page, int pos) {
    SCROLLINFO info;
    info.size = sizeof(info);
    info.mask = 0x17u;
    info.min = info.track = 0;
    info.max = max;
    info.pos = pos;
    info.page = page;
    begin(name);
    done("range", (DWORD)SetScrollInfo(window, bar, &info, TRUE));
    begin("scroll_pos");
    done("scroll_pos", (DWORD)GetScrollPos(window, bar));
}

static void probe(HINSTANCE module, const char *name, DWORD ex_style, DWORD style, BOOL given) {
    HWND window;
    put(name);
    put("\r\n");
    window = create(module, ex_style, style, owner);
    if (given) {
        begin("icon");
        done("icon", (DWORD)SendMessageA(window, WM_SETICON, 1, (LPARAM)LoadIconA(NULL, (LPCSTR)32512)));
    }
    ranged(window, "v.fit", 1, 0, 0xD4u, 0);
    ranged(window, "h.fit", 0, 0, 0x13Bu, 0);
    ranged(window, "v.fit2", 1, 0, 0xD4u, 0);
    ranged(window, "h.fit2", 0, 0, 0x13Bu, 0);
    ranged(window, "v.move", 1, 100, 10u, 50);
    ranged(window, "v.move2", 1, 100, 10u, 60);
    ranged(window, "h.move", 0, 100, 10u, 70);
    ranged(window, "v.fit3", 1, 0, 0xD4u, 0);
    ranged(window, "h.fit3", 0, 0, 0x13Bu, 0);
    ranged(window, "h.fit4", 0, 0, 0x13Bu, 0);
    begin("set_menu");
    done("set_menu", (DWORD)SetMenu(window, NULL));
    begin("activate");
    done("activate", (DWORD)SendMessageA(window, 0x0086u, 0, 0));
    begin("activate2");
    done("activate2", (DWORD)SendMessageA(window, 0x0086u, 1, 0));
    begin("destroy");
    done("destroyed", (DWORD)DestroyWindow(window));
    begin("gone");
    done("scroll_pos", (DWORD)GetScrollPos(window, 1));
    begin("null");
    done("scroll_pos", (DWORD)GetScrollPos(NULL, 1));
    begin("bar");
    done("scroll_pos", (DWORD)GetScrollPos(owner, 7));
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    MSG msg;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wizscroll: start\r\n");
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
    probe(module, "modal", 0x101u, 0x86C80000u, FALSE);
    probe(module, "modal.icon", 0x101u, 0x86C80000u, TRUE);
    probe(module, "plain", 0u, 0x86C80000u, FALSE);
    put("wizscroll: end\r\n");
    ExitProcess(42);
}
