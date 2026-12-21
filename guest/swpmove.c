/*
 * 見せた題名の欄のあるポップアップを SetWindowPos で動かして大きさを変える縦断シナリオ (user32)。体験版 f5b8 (Crowd) は
 * guest/showpopcap.c と同じ作り方 (CS_OWNDC | CS_BYTEALIGNCLIENT、黒い背景、様式 0x82CA0000、CW_USEDEFAULT) で作って
 * ShowWindow(SW_SHOWDEFAULT)・UpdateWindow の後、SetWindowPos(ウィンドウ, HWND_TOP, 0x6d, 0x3a, 0x326, 0x275, SWP_NOZORDER)
 * で画面の中に 800x600 のクライアントの大きさに置き直す。
 *
 * 作る間・見せる間・SetWindowPos の間とその後に取り出すメッセージを guest/showpopcap.c と同じ書き方で全て書き、
 * SetWindowPos の答えと最後のエラー、後のウィンドウとクライアントの長方形を書いて壊す。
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
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);

#define WS_TRIAL 0x82CA0000u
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
#define SW_SHOWDEFAULT 10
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
    MSG msg;
    int i;
    BOOL done;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("swpmove: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0x1020u;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    class_icon = LoadIconA(NULL, (LPCSTR)32512);
    wc.icon = class_icon;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = GetStockObject(BLACK_BRUSH);
    wc.menu_name = NULL;
    wc.class_name = "SakeSwpMove";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    put("create.call\r\n");
    depth++;
    window = CreateWindowExA(0, "SakeSwpMove", "SakeSwpMove", WS_TRIAL, (int)CW_USEDEFAULT, (int)CW_USEDEFAULT,
                             (int)CW_USEDEFAULT, (int)CW_USEDEFAULT, NULL, NULL, module, NULL);
    depth--;
    put_value("window", window != NULL);
    put("\r\n");
    put("imm.call\r\n");
    depth++;
    put_value("imm", ImmAssociateContext(window, NULL) != NULL);
    depth--;
    put("\r\n");

    put("show.call\r\n");
    SetLastError(MARK);
    depth++;
    done = ShowWindow(window, SW_SHOWDEFAULT);
    depth--;
    put_value("show", (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
    put("update.call\r\n");
    SetLastError(MARK);
    depth++;
    done = UpdateWindow(window);
    depth--;
    put_value("update", (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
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
    put("pos.call\r\n");
    SetLastError(MARK);
    depth++;
    done = SetWindowPos(window, NULL, 0x6d, 0x3a, 0x326, 0x275, 0x0004u);
    depth--;
    put_value("pos", (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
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
    put("swpmove: end\r\n");
    ExitProcess(42);
}
