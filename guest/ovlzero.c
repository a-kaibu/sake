/*
 * 様式 0 (WS_OVERLAPPED だけ) の重なるウィンドウを位置も大きさも 0 で作る縦断シナリオ (user32 の CreateWindowExA)。
 * 体験版 c02c (RealLive) は様式 0・拡張の様式 0・(0, 0, 0, 0) の隠れたウィンドウを作る。作る間に手続きに届くメッセージと、
 * 作った後の様式・拡張の様式・ウィンドウとクライアントの長方形を書き、壊す。メッセージの書き方は guest/thickframe.c と同じ。
 */
#include "out.h"
#include "user.h"

typedef struct {
    HWND hwnd;
    HWND after;
    int x;
    int y;
    int cx;
    int cy;
    UINT flags;
} WINDOWPOS;

IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT void *WINAPI GetStockObject(int object);

#define WS_TRIAL 0x00000000u
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define WM_GETMINMAXINFO 0x0024u
#define MARK 1234u
#define WM_WINDOWPOSCHANGING 0x0046u
#define WM_WINDOWPOSCHANGED 0x0047u
#define WM_ERASEBKGND 0x0014u
#define WM_PAINT 0x000Fu
#define WM_ACTIVATEAPP 0x001Cu
#define WM_SETCURSOR 0x0020u
#define WM_GETOBJECT 0x003Du
#define WM_NCCREATE 0x0081u
#define BLACK_BRUSH 4

static int depth;
static HICON class_icon;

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

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    RECT before;
    DWORD entered;
    if (msg >= 0xC000u || (msg == 0x007Fu && lparam != 0) || msg == WM_GETOBJECT) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    entered = GetLastError();
    indent();
    put("proc");
    put_value(" msg", msg);
    put_value(" error", entered);
    if (msg != WM_ERASEBKGND && msg != WM_PAINT && msg != WM_SETCURSOR) {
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
    case WM_GETMINMAXINFO: {
        const POINT *points = (const POINT *)lparam;
        DWORD i;
        for (i = 1; i < 5; i++) {
            put(" ");
            put_hex((DWORD)points[i].x);
            put(",");
            put_hex((DWORD)points[i].y);
        }
        break;
    }
    case WM_NCCREATE:
    case WM_CREATE:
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
    if (msg == 0x007Fu) {
        put_value(" result_zero", result == 0);
        put_value(" result_class", (HICON)result == class_icon);
    } else {
        put_value(" result", (DWORD)result);
    }
    if (msg == WM_NCCALCSIZE) {
        put_rect(" after", (RECT *)lparam);
    }
    put("\r\n");
    return result;
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    RECT got;
    HWND window;
    BOOL done;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ovlzero: start\r\n");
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
    wc.class_name = "SakeOvlZero";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    put("create.call\r\n");
    depth++;
    window = CreateWindowExA(0, "SakeOvlZero", "SakeOvlZero", WS_TRIAL, 0, 0, 0, 0, NULL, NULL, module, NULL);
    depth--;
    put_value("window", window != NULL);
    put("\r\n");
    put_value("style", (DWORD)GetWindowLongA(window, GWL_STYLE));
    put_value(" exstyle", (DWORD)GetWindowLongA(window, GWL_EXSTYLE));
    put("\r\n");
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
    put("ovlzero: end\r\n");
    ExitProcess(42);
}
