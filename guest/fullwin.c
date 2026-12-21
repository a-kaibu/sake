/*
 * メニューの行のある見えるウィンドウを画面いっぱいに広げる縦断シナリオ (user32)。体験版 2199 (AnimeGameSystem) は、
 * 様式 0x00CA0000 のメニューつきのウィンドウを見せた後、SetWindowLongA で様式に WS_POPUP、拡張様式に WS_EX_TOPMOST を足し、
 * ChangeDisplaySettingsA(DEVMODEA {dmSize 0x9C、dmFields DM_PELSWIDTH | DM_PELSHEIGHT、今の画面の大きさ}, CDS_FULLSCREEN) で
 * 画面の設定を (今と同じ大きさに) 替え、SetForegroundWindow、MoveWindow(ウィンドウ, クライアントが画面と重なる長方形, TRUE)
 * を二度呼び、DrawMenuBar で行を描き直す。
 *
 * 手続きへ来るメッセージと、後で取り出すメッセージを guest/swpmove.c と同じ書き方で書く。画面の大きさは機械で違うので、
 * 広げた後の長方形の右と下は画面の右下からの差で書く (`relative`)。WM_GETMINMAXINFO の中身と、メニューの描画の
 * メッセージ (0x91〜0x95) の lParam は書かない。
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
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT HANDLE WINAPI ImmAssociateContext(HWND hwnd, HANDLE context);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT BOOL WINAPI DrawMenuBar(HWND hwnd);
IMPORT BOOL WINAPI IsIconic(HWND hwnd);
IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD ex_style);
IMPORT LONG WINAPI ChangeDisplaySettingsA(void *mode, DWORD flags);

#define WS_TRIAL 0x00CA0000u
#define WS_EX_TOPMOST 0x00000008u
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define CDS_FULLSCREEN 4u
#define MARK 1234u
#define WM_WINDOWPOSCHANGING 0x0046u
#define WM_WINDOWPOSCHANGED 0x0047u
#define WM_ERASEBKGND 0x0014u
#define WM_PAINT 0x000Fu
#define WM_GETMINMAXINFO 0x0024u
#define WM_STYLECHANGING 0x007Cu
#define WM_STYLECHANGED 0x007Du
#define WM_DISPLAYCHANGE 0x007Eu
#define WM_ACTIVATEAPP 0x001Cu
#define WM_SETCURSOR 0x0020u
#define WM_GETOBJECT 0x003Du
#define SW_SHOWDEFAULT 10
#define BLACK_BRUSH 4

static int depth;
/* 画面の大きさ。広げた後の長方形の右と下・幅と高さは、これとの差で書く。 */
static LONG screen_width;
static LONG screen_height;
static BOOL relative;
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
    put_hex((DWORD)(rect->right - (relative ? screen_width : 0)));
    put(",");
    put_hex((DWORD)(rect->bottom - (relative ? screen_height : 0)));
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
        put_hex((DWORD)(pos->cx == 0 ? 0 : pos->cx - (relative ? screen_width : 0)));
        put(",");
        put_hex((DWORD)(pos->cy == 0 ? 0 : pos->cy - (relative ? screen_height : 0)));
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
    case 0x0091u:
    case 0x0092u:
    case 0x0093u:
    case 0x0094u:
    case 0x0095u:
    case WM_GETMINMAXINFO:
        break;
    case WM_STYLECHANGING:
    case WM_STYLECHANGED:
        put_value(" old", ((const DWORD *)lparam)[0]);
        put_value(" new", ((const DWORD *)lparam)[1]);
        break;
    case WM_SIZE:
        put_value(" width", (DWORD)((lparam & 0xFFFF) - (relative ? screen_width : 0)));
        put_value(" height", (DWORD)(((DWORD)lparam >> 16) - (DWORD)(relative ? screen_height : 0)));
        break;
    case WM_DISPLAYCHANGE:
        put_value(" same", (lparam & 0xFFFF) == screen_width && (LONG)((DWORD)lparam >> 16) == screen_height);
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

static void pump(HWND window) {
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

/* 呼び出しの答えと最後のエラーを書き、残りのメッセージを取り出す。 */
static void done(const char *name, DWORD result, HWND window) {
    DWORD error = GetLastError();
    depth--;
    put_value(name, result);
    put_value(" error", error);
    put("\r\n");
    pump(window);
}

static void call(const char *name) {
    put(name);
    put(".call\r\n");
    SetLastError(MARK);
    depth++;
}

static void rects(const char *name, HWND window) {
    RECT got;
    put(name);
    GetWindowRect(window, &got);
    put_rect(" window", &got);
    GetClientRect(window, &got);
    put_rect(" client", &got);
    put_value(" style", (DWORD)GetWindowLongA(window, GWL_STYLE));
    put_value(" ex_style", (DWORD)GetWindowLongA(window, GWL_EXSTYLE));
    put("\r\n");
}

static void widen(const char *name, HWND window, const RECT *target) {
    call(name);
    done(name, (DWORD)MoveWindow(window, target->left, target->top, target->right - target->left, target->bottom - target->top, TRUE), window);
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    RECT target;
    HWND window;
    unsigned char mode[0x9C];
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fullwin: start\r\n");
    screen_width = GetSystemMetrics(0);
    screen_height = GetSystemMetrics(1);
    module = GetModuleHandleA(NULL);
    wc.style = 0x0008u;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    class_icon = LoadIconA(NULL, (LPCSTR)32512);
    wc.icon = class_icon;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = GetStockObject(BLACK_BRUSH);
    wc.menu_name = NULL;
    wc.class_name = "SakeFullWin";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    put("create.call\r\n");
    depth++;
    window = CreateWindowExA(0, "SakeFullWin", "SakeFullWin", WS_TRIAL, 100, 90, 400, 300, NULL, LoadMenuA(module, "IDR_MENU"), module, NULL);
    depth--;
    put_value("window", window != NULL);
    put("\r\n");
    put("imm.call\r\n");
    depth++;
    put_value("imm", ImmAssociateContext(window, NULL) != NULL);
    depth--;
    put("\r\n");
    call("show");
    done("show", (DWORD)ShowWindow(window, SW_SHOWDEFAULT), window);
    call("update");
    done("update", (DWORD)UpdateWindow(window), window);
    rects("shown", window);
    call("iconic");
    done("iconic", (DWORD)IsIconic(window), window);
    call("menubar");
    done("menubar", (DWORD)DrawMenuBar(window), window);
    call("move");
    done("move", (DWORD)MoveWindow(window, 120, 80, 360, 280, TRUE), window);
    call("shift");
    done("shift", (DWORD)MoveWindow(window, 130, 60, 360, 280, TRUE), window);
    rects("moved", window);

    call("style");
    done("style", (DWORD)SetWindowLongA(window, GWL_STYLE, GetWindowLongA(window, GWL_STYLE) | (LONG)WS_POPUP), window);
    call("exstyle");
    done("exstyle", (DWORD)SetWindowLongA(window, GWL_EXSTYLE, GetWindowLongA(window, GWL_EXSTYLE) | (LONG)WS_EX_TOPMOST), window);
    rects("styled", window);

    for (i = 0; i < sizeof mode; i++) {
        mode[i] = 0;
    }
    *(unsigned short *)(mode + 36) = sizeof mode;
    *(DWORD *)(mode + 40) = 0x00180000u;
    *(DWORD *)(mode + 108) = (DWORD)screen_width;
    *(DWORD *)(mode + 112) = (DWORD)screen_height;
    call("display");
    done("display", (DWORD)ChangeDisplaySettingsA(mode, CDS_FULLSCREEN), window);
    call("foreground");
    done("foreground", (DWORD)SetForegroundWindow(window), window);

    target.left = 0;
    target.top = 0;
    target.right = screen_width;
    target.bottom = screen_height;
    AdjustWindowRectEx(&target, WS_TRIAL, TRUE, 0);
    relative = TRUE;
    widen("widen", window, &target);
    rects("wide", window);
    widen("again", window, &target);
    call("widebar");
    done("widebar", (DWORD)DrawMenuBar(window), window);
    relative = FALSE;

    call("restore");
    done("restore", (DWORD)ChangeDisplaySettingsA(NULL, 0), window);
    call("plain");
    done("plain", (DWORD)SetWindowLongA(window, GWL_STYLE, GetWindowLongA(window, GWL_STYLE) & ~(LONG)WS_POPUP), window);
    call("back");
    done("back", (DWORD)MoveWindow(window, 100, 90, 400, 300, TRUE), window);
    rects("restored", window);
    call("destroy");
    done("destroy", (DWORD)DestroyWindow(window), window);
    put("fullwin: end\r\n");
    ExitProcess(42);
}
