/*
 * ファイルを落とせるようにする縦断シナリオ (shell32 の DragAcceptFiles)。古い体験版 (113f) は guest/thickframe.c と同じ様式
 * 0x02CF0000 の隠れたウィンドウを作った後、DragAcceptFiles(ウィンドウ, TRUE) を呼ぶ。
 *
 * 位置 (-448, -180)・大きさ 640x480 のウィンドウ (作る間のメッセージは書かない) に DragAcceptFiles を TRUE・TRUE・FALSE・
 * FALSE の順に呼び、それぞれの間に手続きに届くメッセージ (WM_STYLECHANGING・WM_STYLECHANGED は wParam と STYLESTRUCT の前と
 * 後の様式、WM_WINDOWPOSCHANGING・WM_WINDOWPOSCHANGED・WM_NCCALCSIZE は wParam だけ、他は wParam と lParam) と、後の GetWindowLongA(GWL_EXSTYLE) と最後のエラーを書く。各呼び出しの前に最後のエラーを
 * 1234 にする。
 *
 * 続けて、Windows が題名の欄のアイコンをウィンドウごとに一度だけ問う (WM_GETICON) 印が、枠の変化 (DrawMenuBar)・
 * WM_NCACTIVATE の既定の処理・様式の変化で共通かを確かめる 3 つのウィンドウ: framed (DrawMenuBar の後に DragAcceptFiles)、
 * activated (WM_NCACTIVATE(0) の既定の処理の後に DrawMenuBar と DragAcceptFiles)、styled (DragAcceptFiles の後に
 * WM_NCACTIVATE と DrawMenuBar)。
 */
#include "out.h"
#include "user.h"

typedef struct {
    DWORD old_style;
    DWORD new_style;
} STYLESTRUCT;

IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);
IMPORT void WINAPI DragAcceptFiles(HWND hwnd, BOOL accept);
IMPORT BOOL WINAPI DrawMenuBar(HWND hwnd);

#define WS_TRIAL 0x02CF0000u
#define MARK 1234u
#define GWL_EXSTYLE (-20)
#define WM_STYLECHANGING 0x007Cu
#define WM_STYLECHANGED 0x007Du
#define WM_GETOBJECT 0x003Du
#define BLACK_BRUSH 4

static int depth;
static int logging;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void indent(void) {
    int i;
    for (i = 0; i < depth; i++) {
        put("  ");
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (!logging || msg >= 0xC000u || msg == WM_GETOBJECT) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    indent();
    put("proc");
    put_value(" msg", msg);
    put_value(" error", GetLastError());
    put_value(" wparam", wparam);
    if (msg == WM_STYLECHANGING || msg == WM_STYLECHANGED) {
        const STYLESTRUCT *style = (const STYLESTRUCT *)lparam;
        put_value(" old", style->old_style);
        put_value(" new", style->new_style);
    } else if (msg != 0x0046u && msg != 0x0047u && msg != 0x0083u) {
        put_value(" lparam", (DWORD)lparam);
    }
    put("\r\n");
    depth++;
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    depth--;
    indent();
    put("ret");
    put_value(" msg", msg);
    put_value(" result", (DWORD)result);
    put("\r\n");
    return result;
}

static void accept(const char *name, HWND window, BOOL value) {
    DWORD error;
    put(name);
    put(".call\r\n");
    depth++;
    SetLastError(MARK);
    DragAcceptFiles(window, value);
    error = GetLastError();
    depth--;
    put(name);
    put_value(" error", error);
    SetLastError(MARK);
    put_value(" exstyle", (DWORD)GetWindowLongA(window, GWL_EXSTYLE));
    put_value(" error", GetLastError());
    put("\r\n");
}

static HWND make(HINSTANCE module, const char *name) {
    HWND window;
    logging = 0;
    window = CreateWindowExA(0, "SakeDragAccept", "SakeDragAccept", WS_TRIAL, -448, -180, 640, 480, NULL, NULL, module, NULL);
    put(name);
    put_value(" window", window != NULL);
    put("\r\n");
    logging = 1;
    return window;
}

static void call(const char *name) {
    put(name);
    put(".call\r\n");
    depth++;
    SetLastError(MARK);
}

static void done(const char *name, DWORD result) {
    DWORD error = GetLastError();
    depth--;
    put(name);
    put_value(" result", result);
    put_value(" error", error);
    put("\r\n");
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    HWND window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dragaccept: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = LoadIconA(NULL, (LPCSTR)32512);
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = GetStockObject(BLACK_BRUSH);
    wc.menu_name = NULL;
    wc.class_name = "SakeDragAccept";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    window = CreateWindowExA(0, "SakeDragAccept", "SakeDragAccept", WS_TRIAL, -448, -180, 640, 480, NULL, NULL, module, NULL);
    put_value("window", window != NULL);
    SetLastError(MARK);
    put_value(" exstyle", (DWORD)GetWindowLongA(window, GWL_EXSTYLE));
    put("\r\n");
    logging = 1;
    accept("on", window, TRUE);
    accept("on.again", window, TRUE);
    accept("off", window, FALSE);
    accept("off.again", window, FALSE);
    logging = 0;
    put_value("destroy", (DWORD)DestroyWindow(window));
    put("\r\n");

    window = make(module, "framed");
    call("framed.drawmenubar");
    done("framed.drawmenubar", (DWORD)DrawMenuBar(window));
    accept("framed.on", window, TRUE);
    logging = 0;
    put_value("destroy", (DWORD)DestroyWindow(window));
    put("\r\n");

    window = make(module, "activated");
    call("activated.ncactivate");
    done("activated.ncactivate", (DWORD)DefWindowProcA(window, 0x0086u, 0, 0));
    call("activated.drawmenubar");
    done("activated.drawmenubar", (DWORD)DrawMenuBar(window));
    accept("activated.on", window, TRUE);
    logging = 0;
    put_value("destroy", (DWORD)DestroyWindow(window));
    put("\r\n");

    window = make(module, "styled");
    accept("styled.on", window, TRUE);
    call("styled.ncactivate");
    done("styled.ncactivate", (DWORD)DefWindowProcA(window, 0x0086u, 0, 0));
    call("styled.drawmenubar");
    done("styled.drawmenubar", (DWORD)DrawMenuBar(window));
    logging = 0;
    put_value("destroy", (DWORD)DestroyWindow(window));
    put("\r\n");
    put("dragaccept: end\r\n");
    ExitProcess(42);
}
