/*
 * 見えるポップアップを作る縦断シナリオ (user32 の CreateWindowExA の WS_VISIBLE)。体験版 c02c の Inno Setup の子 trial.tmp
 * (Delphi の TApplication) と同じく、クラスの様式 0・アイコン IDI_APPLICATION・矢印のカーソル・背景 NULL のクラスで、様式
 * WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX (0x94CA0000)、位置 (512, 384)、大きさ 0 の
 * メニューの無いウィンドウを作る (visible)。続けて同じクラスで WS_VISIBLE の無い同じウィンドウを作ってから
 * ShowWindow(SW_SHOW) を呼ぶ (shown)。
 *
 * 作る間と ShowWindow の間と、それぞれの後に取り出すメッセージ (PeekMessageA で PM_REMOVE、無くなるまで、多くて 40) を
 * 入れ子の深さをつけて全て書く。書き方は guest/showpopcap.c と同じ (WM_NCCALCSIZE は wParam と最初の長方形 (既定の処理の
 * 前と後)、WINDOWPOS は位置と大きさと旗と後ろの窓の印、WM_GETICON はクラスのアイコンか)。WM_NCCREATE と WM_CREATE の
 * lParam は書かない。他のプロセスが送る WM_GETOBJECT は書かない。
 * 後に見えるか・前面のウィンドウか・入力の焦点か、ウィンドウとクライアントの長方形 (それぞれの後の最後のエラーも) を書き、壊す。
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
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT HWND WINAPI GetForegroundWindow(void);
IMPORT HWND WINAPI GetFocus(void);

#define WS_TRIAL 0x94CA0000u
#define WS_VISIBLE 0x10000000u
#define SW_SHOW 5
#define CW_USEDEFAULT 0x80000000u
#define MARK 1234u
#define WM_WINDOWPOSCHANGING 0x0046u
#define WM_WINDOWPOSCHANGED 0x0047u
#define WM_ERASEBKGND 0x0014u
#define WM_PAINT 0x000Fu
#define WM_ACTIVATEAPP 0x001Cu
#define WM_SETCURSOR 0x0020u
#define WM_GETOBJECT 0x003Du
#define WM_NCCREATE 0x0081u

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

static void drain(HWND window) {
    MSG msg;
    int i;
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
}

static void state(HWND window) {
    RECT got;
    put_value("state visible", (DWORD)IsWindowVisible(window));
    put_value(" foreground", GetForegroundWindow() == window);
    put_value(" focus", GetFocus() == window);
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
}

static HWND create(HINSTANCE module, DWORD style) {
    HWND window;
    put("create.call\r\n");
    SetLastError(MARK);
    depth++;
    window = CreateWindowExA(0, "SakeCreateVis", "SakeCreateVis", style, 512, 384, 0, 0, NULL, NULL, module, NULL);
    depth--;
    put_value("window", window != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    return window;
}

static void destroy(HWND window) {
    BOOL done;
    put("destroy.call\r\n");
    SetLastError(MARK);
    depth++;
    done = DestroyWindow(window);
    depth--;
    put_value("destroy", (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
    drain(window);
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    HWND window;
    BOOL done;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("createvis: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    class_icon = LoadIconA(NULL, (LPCSTR)32512);
    wc.icon = class_icon;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeCreateVis";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");

    put("visible\r\n");
    window = create(module, WS_TRIAL);
    state(window);
    drain(window);
    state(window);
    destroy(window);

    put("shown\r\n");
    window = create(module, WS_TRIAL & ~WS_VISIBLE);
    put("show.call\r\n");
    SetLastError(MARK);
    depth++;
    done = ShowWindow(window, SW_SHOW);
    depth--;
    put_value("show", (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
    state(window);
    drain(window);
    state(window);
    destroy(window);
    put("createvis: end\r\n");
    ExitProcess(42);
}
