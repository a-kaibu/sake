/*
 * 隠れた枠つきの重なるウィンドウを動かす縦断シナリオ (user32 の MoveWindow)。古い体験版 (e155) は様式 WS_CLIPCHILDREN |
 * WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX (0x02CA0000) のメニューの無い隠れたウィンドウを作り、MoveWindow(ウィンドウ, 0x68,
 * 0x40, 0x330, 0x27F, TRUE) を呼ぶ (作る大きさは画面で縮むかが変わらない 640x480 にする)。
 *
 * 書き方は guest/showpopcap.c と同じ: 作る間と、MoveWindow (同じ値で二度) の間と、その後に取り出す
 * メッセージを入れ子の深さをつけて全て書き、後にウィンドウとクライアントの長方形を書いて壊す。WM_GETMINMAXINFO・WM_NCCREATE・
 * WM_CREATE の lParam (番地) と、他のプロセスが送る WM_GETOBJECT は書かない。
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
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);

#define WS_TRIAL 0x02CA0000u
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
#define WM_GETMINMAXINFO 0x0024u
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
        if (wparam != 0) {
            const RECT *rects = (const RECT *)lparam;
            const WINDOWPOS *calc = *(const WINDOWPOS *const *)(rects + 3);
            put_rect(" old", &rects[1]);
            put_rect(" old_client", &rects[2]);
            put_value(" calc_pos", (DWORD)calc->x);
            put(",");
            put_hex((DWORD)calc->y);
            put(",");
            put_hex((DWORD)calc->cx);
            put(",");
            put_hex((DWORD)calc->cy);
            put_value(" calc_flags", calc->flags);
            put_value(" calc_after", calc->after == NULL ? 0u : (calc->after == hwnd ? 1u : 2u));
        }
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
    case WM_GETMINMAXINFO:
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

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    RECT got;
    HWND window;
    BOOL done;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("movewin: start\r\n");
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
    wc.class_name = "SakeMoveWin";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    put("create.call\r\n");
    depth++;
    window = CreateWindowExA(0, "SakeMoveWin", "SakeMoveWin", WS_TRIAL, 0, 0, 640, 480, NULL, NULL, module, NULL);
    depth--;
    put_value("window", window != NULL);
    put("\r\n");
    drain(window);
    put("move.call\r\n");
    SetLastError(MARK);
    depth++;
    done = MoveWindow(window, 0x68, 0x40, 0x330, 0x27f, TRUE);
    depth--;
    put_value("move", (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
    drain(window);
    put("move.again.call\r\n");
    SetLastError(MARK);
    depth++;
    done = MoveWindow(window, 0x68, 0x40, 0x330, 0x27f, TRUE);
    depth--;
    put_value("move.again", (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
    drain(window);
    put("move.other.call\r\n");
    SetLastError(MARK);
    depth++;
    done = MoveWindow(window, 0x10, 0x20, 0x200, 0x180, TRUE);
    depth--;
    put_value("move.other", (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
    drain(window);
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
    /* 無いウィンドウ (7-Zip File Manager は状態の帯を作る前の NULL を渡す)。 */
    SetLastError(MARK);
    done = MoveWindow(0, 0, 0, 0x10, 0x10, TRUE);
    put_value("move.null", (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    done = MoveWindow(window, 0, 0, 0x10, 0x10, TRUE);
    put_value("move.destroyed", (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
    put("movewin: end\r\n");
    ExitProcess(42);
}
