/*
 * SDL 1.2 のウィンドウの縦断シナリオ: SDL 1.2 (DIB の動画) が SDL_SetVideoMode で枠つきのウィンドウに
 * する順と同じに user32 を呼ぶ。
 *
 * - 題名の欄・システムメニュー・最小化のボタンの重なるウィンドウを CW_USEDEFAULT と大きさ 0x0 で作り、
 *   ShowWindow(SW_HIDE) で隠す (隠れたまま)。
 * - GWL_STYLE を読み、IsZoomed、同じ値を書き、GetMenu、IsZoomed、640x480 のクライアントの AdjustWindowRectEx。
 * - SetWindowPos(HWND_NOTOPMOST、SWP_NOCOPYBITS | SWP_SHOWWINDOW | SWP_NOMOVE) で大きさを変えて見せ、
 *   GetParent、SetForegroundWindow で前面にし、届いたメッセージを配る。
 * - 長方形・見えるか・前面か・フォーカス、SetWindowTextA で題名を替え、DestroyWindow。
 *
 * ウィンドウの手続きは受け取った全てのメッセージを書き (環境のメッセージは除く)、既定の処理へ渡す。
 * 位置は Windows 実機が他のプロセスのウィンドウからも決めるので書かず、大きさと枠の幅を書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "input.h"
#include "paint.h"

IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD ex_style);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT HMENU WINAPI GetMenu(HWND hwnd);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT BOOL WINAPI IsZoomed(HWND hwnd);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT BOOL WINAPI SetWindowTextA(HWND hwnd, const char *text);

typedef struct {
    RECT rects[3];
    WINDOWPOS *pos;
} NCCALCSIZE_PARAMS;

#define CW_USEDEFAULT ((int)0x80000000)
#define WS_SDL 0x00CA0000u
#define CS_OWNDC 0x0020u
#define SW_HIDE 0
#define GWL_STYLE (-16)
#define HWND_NOTOPMOST ((HWND)(LONG)-2)
#define SWP_NOMOVE 0x0002u
#define SWP_NOCOPYBITS 0x0100u
#define SWP_SHOWWINDOW 0x0040u
#define WM_GETMINMAXINFO 0x0024u
#define WM_GETTEXT 0x000Du
#define WM_NCUAHDRAWCAPTION 0x00AEu
#define WM_SETTEXT 0x000Cu
#define WM_STYLECHANGING 0x007Cu
#define WM_STYLECHANGED 0x007Du
#define VK_SHIFT 0x10
#define MARK 1234u

static HWND window;
static HANDLE idle;
/* 真の間は、手続きのメッセージを書かない (このプロセスが最後の入力を受けるまで)。 */
static int quiet;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_size(const char *name, const RECT *rect) {
    put(name);
    put("=");
    put_hex((DWORD)(rect->right - rect->left));
    put("x");
    put_hex((DWORD)(rect->bottom - rect->top));
}

static void put_inset(const RECT *outer, const RECT *inner) {
    put(" inset=");
    put_hex((DWORD)(inner->left - outer->left));
    put(",");
    put_hex((DWORD)(inner->top - outer->top));
    put(",");
    put_hex((DWORD)(outer->right - inner->right));
    put(",");
    put_hex((DWORD)(outer->bottom - inner->bottom));
}

static int environmental(UINT msg) {
    return msg == WM_GETICON || msg >= 0xC000u;
}

static void put_after(HWND after) {
    put(after == NULL ? " after=top" : after == HWND_NOTOPMOST ? " after=notopmost" : after == (HWND)(LONG)-1 ? " after=topmost" : " after=other");
}

static LRESULT nc_calc_size(HWND hwnd, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (wparam == 0) {
        RECT *rect = (RECT *)lparam;
        RECT before = *rect;
        put_size(" rect", &before);
        result = DefWindowProcA(hwnd, WM_NCCALCSIZE, wparam, lparam);
        put_value(" result", (DWORD)result);
        put_inset(&before, rect);
    } else {
        NCCALCSIZE_PARAMS *params = (NCCALCSIZE_PARAMS *)lparam;
        RECT before = params->rects[0];
        put_size(" new", &params->rects[0]);
        put_size(" old", &params->rects[1]);
        put_size(" old_client", &params->rects[2]);
        put_value(" flags", params->pos->flags);
        result = DefWindowProcA(hwnd, WM_NCCALCSIZE, wparam, lparam);
        put_value(" result", (DWORD)result);
        put_inset(&before, &params->rects[0]);
    }
    put("\r\n");
    return result;
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (quiet || environmental(msg)) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    put("proc");
    put_value(" msg", msg);
    switch (msg) {
    case WM_NCCALCSIZE:
        put_value(" wparam", wparam);
        return nc_calc_size(hwnd, wparam, lparam);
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
    case WM_CREATE: {
        const CREATESTRUCTA *cs = (const CREATESTRUCTA *)lparam;
        put_value(" style", (DWORD)cs->style);
        put_value(" cx", (DWORD)cs->cx);
        put_value(" cy", (DWORD)cs->cy);
        break;
    }
    case WM_WINDOWPOSCHANGING:
    case WM_WINDOWPOSCHANGED: {
        const WINDOWPOS *pos = (const WINDOWPOS *)lparam;
        put_value(" flags", pos->flags);
        put_after(pos->insert_after);
        put_value(" cx", (DWORD)pos->cx);
        put_value(" cy", (DWORD)pos->cy);
        break;
    }
    case WM_STYLECHANGING:
    case WM_STYLECHANGED: {
        const DWORD *styles = (const DWORD *)lparam;
        put_value(" wparam", wparam);
        put_value(" old", styles[0]);
        put_value(" new", styles[1]);
        break;
    }
    case WM_GETTEXT:
        put_value(" wparam", wparam);
        break;
    case WM_NCUAHDRAWCAPTION:
        put_value(" wparam", wparam);
        put_value(" lparam", (DWORD)lparam);
        break;
    case WM_SETTEXT:
        put(" text=");
        put((const char *)lparam);
        break;
    case WM_SIZE:
    case WM_SHOWWINDOW:
        put_value(" wparam", wparam);
        put_value(" lparam", (DWORD)lparam);
        break;
    case WM_ERASEBKGND:
    case WM_NCPAINT:
        put(wparam != 0 ? " wparam=handle" : " wparam=0");
        break;
    case WM_ACTIVATE:
    case WM_NCACTIVATE:
    case WM_ACTIVATEAPP:
    case WM_IME_SETCONTEXT:
    case WM_IME_NOTIFY:
        put_value(" wparam", wparam);
        break;
    default:
        break;
    }
    put("\r\n");
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void pump(const char *phase) {
    MSG msg;
    WaitForSingleObject(idle, 200);
    put(phase);
    put("\r\n");
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessageA(&msg);
    }
}

static void key(WORD vk) {
    static INPUT inputs[2];
    DWORD i;
    for (i = 0; i < 2; i++) {
        inputs[i].type = INPUT_KEYBOARD;
        inputs[i].u.ki.vk = vk;
        inputs[i].u.ki.scan = 0;
        inputs[i].u.ki.flags = i == 0 ? 0 : KEYEVENTF_KEYUP;
        inputs[i].u.ki.time = 0;
        inputs[i].u.ki.extra = 0;
    }
    line("send", SendInput(2, inputs, sizeof(INPUT)));
}

static void rects(const char *name) {
    RECT frame;
    RECT client;
    put(name);
    put_value(" window.ok", (DWORD)GetWindowRect(window, &frame));
    put_value(" client.ok", (DWORD)GetClientRect(window, &client));
    put_size(" window", &frame);
    put_size(" client", &client);
    put_value(" visible", (DWORD)IsWindowVisible(window));
    put(GetForegroundWindow() == window ? " foreground=self" : " foreground=other");
    put(GetFocus() == window ? " focus=self" : " focus=other");
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc;
    RECT bounds;
    LONG style;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sdlwindow: start\r\n");
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    wc.style = CS_OWNDC;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeSdl";
    line("class", RegisterClassA(&wc) != 0);
    /* 見せる間の活性化は前の実行のプロセスが最後の入力を受けたかで変わるので、このプロセスが
     * 最後の入力を受けたことにし (guest/gui.c と同じ)、カーソルは画面の右下の隅に置く。 */
    quiet = 1;
    key(VK_SHIFT);
    pump("after.shift");
    line("cursor.start", (DWORD)SetCursorPos(1020, 764));
    quiet = 0;

    put("create: begin\r\n");
    window = CreateWindowExA(0, "SakeSdl", "sdl", WS_SDL, CW_USEDEFAULT, CW_USEDEFAULT, 0, 0, NULL, NULL, wc.instance, NULL);
    put("create: end\r\n");
    line("window", window != NULL);
    rects("created");
    put("hide: begin\r\n");
    line("hide", (DWORD)ShowWindow(window, SW_HIDE));

    style = GetWindowLongA(window, GWL_STYLE);
    line("style", (DWORD)style);
    line("zoomed", (DWORD)IsZoomed(window));
    put("setstyle: begin\r\n");
    line("setstyle", (DWORD)SetWindowLongA(window, GWL_STYLE, style));
    line("style.after", (DWORD)GetWindowLongA(window, GWL_STYLE));
    SetLastError(MARK);
    put_value("menu", (DWORD)GetMenu(window));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("menu.gone", (DWORD)GetMenu((HWND)0xFFF0u));
    put_value(" error", GetLastError());
    put("\r\n");
    line("zoomed.again", (DWORD)IsZoomed(window));
    bounds.left = 0;
    bounds.top = 0;
    bounds.right = 640;
    bounds.bottom = 480;
    line("adjust", (DWORD)AdjustWindowRectEx(&bounds, (DWORD)GetWindowLongA(window, GWL_STYLE), GetMenu(window) != NULL, 0));
    put_size("bounds", &bounds);
    put("\r\n");

    put("setpos: begin\r\n");
    line("setpos", (DWORD)SetWindowPos(window, HWND_NOTOPMOST, -1, -1, bounds.right - bounds.left, bounds.bottom - bounds.top,
                                       SWP_NOCOPYBITS | SWP_SHOWWINDOW | SWP_NOMOVE));
    rects("shown");
    SetLastError(MARK);
    put_value("parent", (DWORD)GetParent(window));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("parent.gone", (DWORD)GetParent((HWND)0xFFF0u));
    put_value(" error", GetLastError());
    put("\r\n");
    put("foreground: begin\r\n");
    line("foreground", (DWORD)SetForegroundWindow(window));
    pump("after.foreground");
    rects("foreground");
    put("settext: begin\r\n");
    line("settext", (DWORD)SetWindowTextA(window, "ONScripter"));
    pump("after.settext");

    put("destroy: begin\r\n");
    line("destroy", (DWORD)DestroyWindow(window));
    pump("after.destroy");
    put("sdlwindow: exit\r\n");
    ExitProcess(42);
}
