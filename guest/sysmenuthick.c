/*
 * 太い枠の重なるウィンドウのシステムメニューに項目を足す縦断シナリオ (user32 の GetSystemMenu・InsertMenuItemA・DrawMenuBar・
 * SetWindowPos・DeleteMenu)。古い体験版 (113f) は guest/thickframe.c と同じ様式 0x02CF0000 の隠れたウィンドウを作り、GetSystemMenu(FALSE) のメニューの先頭に区切り (MIIM_TYPE・MFT_SEPARATOR) と名前の項目
 * (MIIM_ID | MIIM_TYPE | MIIM_DATA、番号 0x7531) を InsertMenuItemA で差し込み、DrawMenuBar と SetWindowPos(HWND_NOTOPMOST、
 * 0, 0, 0, 0, 0x233) を呼ぶ。別の道は DeleteMenu(SC_CLOSE, MF_BYCOMMAND) と DrawMenuBar。二つ目のウィンドウは、枠を変える最初の
 * 呼び出しを SetWindowPos(SWP_FRAMECHANGED) にする。WINDOWPOS の後ろの窓の印は -2 から 1 ならその値、他は自分かどうか。
 *
 * ウィンドウは位置 (-448, -180)・大きさ 640x480 (体験版の 1936x1119 は画面の大きさで追う大きさに縮むかが変わるので、どの画面
 * にも収まる大きさにする)。作る間のメッセージは書かない (guest/thickframe.c が書く)。作った後の各呼び出しの答えと最後のエラー (前に 1234 にする)、
 * メニューの項目の数・各位置の番号と状態 (名前はシステムの項目では Windows の言語で変わるので、足した項目の名前だけ)、呼び出しの間に手続きに届くメッセージを入れ子の深さをつけて書く (書き方は
 * guest/thickframe.c と同じ。WM_NCCALCSIZE は前の長方形と NCCALCSIZE_PARAMS の前のウィンドウとクライアントの長方形、WINDOWPOS の旗と後ろの窓の印も書く。WM_GETMINMAXINFO の点は画面の大きさで変わるので書かない)。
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

#define WS_TRIAL 0x02CF0000u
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
#define MIIM_ID 0x0002u
#define MIIM_TYPE 0x0010u
#define MIIM_DATA 0x0020u
#define MFT_SEPARATOR 0x0800u
#define MF_BYCOMMAND 0x0000u
#define MF_BYPOSITION 0x0400u
#define SC_CLOSE 0xF060u

typedef struct {
    UINT size;
    UINT mask;
    UINT type;
    UINT state;
    UINT id;
    HMENU submenu;
    void *checked;
    void *unchecked;
    DWORD data;
    char *text;
    UINT cch;
    void *item_bitmap;
} MENUITEMINFOA;

IMPORT HMENU WINAPI GetSystemMenu(HWND hwnd, BOOL revert);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);
IMPORT int WINAPI GetMenuStringA(HMENU menu, UINT item, char *text, int size, UINT flags);
IMPORT BOOL WINAPI InsertMenuItemA(HMENU menu, UINT item, BOOL by_position, const MENUITEMINFOA *info);
IMPORT BOOL WINAPI DrawMenuBar(HWND hwnd);
IMPORT BOOL WINAPI DeleteMenu(HMENU menu, UINT position, UINT flags);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);

static int depth;
static int logging;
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
    if (!logging || msg >= 0xC000u || (msg == 0x007Fu && lparam != 0) || msg == WM_GETOBJECT) {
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
    case WM_NCCALCSIZE: {
        const RECT *rects = (const RECT *)lparam;
        const WINDOWPOS *pos = *(const WINDOWPOS *const *)(rects + 3);
        before = rects[0];
        put_rect(" before", &before);
        put_rect(" old_window", rects + 1);
        put_rect(" old_client", rects + 2);
        put_value(" pos_flags", pos->flags);
        if ((DWORD)pos->after + 2u <= 3u) {
            put_value(" pos_after_value", (DWORD)pos->after);
        } else {
            put_value(" pos_after_self", pos->after == hwnd);
        }
        break;
    }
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
        if ((DWORD)pos->after + 2u <= 3u) {
            put_value(" after_value", (DWORD)pos->after);
        } else {
            put_value(" after_self", pos->after == hwnd);
        }
        break;
    }
    case WM_ACTIVATEAPP:
        break;
    case WM_GETMINMAXINFO:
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

static void put_menu(HMENU menu) {
    int count;
    int i;
    char text[32];
    SetLastError(MARK);
    count = GetMenuItemCount(menu);
    put_value("menu count", (DWORD)count);
    put_value(" error", GetLastError());
    put("\r\n");
    for (i = 0; i < count; i++) {
        int length;
        put_value("  item", (DWORD)i);
        put_value(" id", GetMenuItemID(menu, i));
        put_value(" state", GetMenuState(menu, (UINT)i, MF_BYPOSITION));
        if (GetMenuItemID(menu, i) == 0x7531u) {
            length = GetMenuStringA(menu, (UINT)i, text, sizeof text, MF_BYPOSITION);
            put_value(" length", (DWORD)length);
            put(" text=");
            put(text);
        }
        put("\r\n");
    }
}

static void put_rects(HWND window);

static void call_begin(const char *name) {
    put(name);
    put(".call\r\n");
    depth++;
    SetLastError(MARK);
}

static void call_end(const char *name, DWORD result) {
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
    HMENU menu;
    HMENU again;
    MENUITEMINFOA info;
    BOOL done;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sysmenuthick: start\r\n");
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
    wc.class_name = "SakeSysMenuThick";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    window = CreateWindowExA(0, "SakeSysMenuThick", "SakeSysMenuThick", WS_TRIAL, -448, -180, 640, 480, NULL, NULL, module, NULL);
    put_value("window", window != NULL);
    put("\r\n");
    logging = 1;

    call_begin("system");
    menu = GetSystemMenu(window, FALSE);
    call_end("system", menu != NULL);
    call_begin("system.again");
    again = GetSystemMenu(window, FALSE);
    call_end("system.again", again == menu);
    put_menu(menu);

    info.size = sizeof info;
    info.mask = MIIM_TYPE;
    info.type = MFT_SEPARATOR;
    info.state = 0;
    info.id = 0;
    info.submenu = NULL;
    info.checked = NULL;
    info.unchecked = NULL;
    info.data = 0;
    info.text = NULL;
    info.cch = 0;
    info.item_bitmap = NULL;
    call_begin("insert.separator");
    done = InsertMenuItemA(menu, 0, TRUE, &info);
    call_end("insert.separator", (DWORD)done);
    put_menu(menu);

    info.mask = MIIM_ID | MIIM_TYPE | MIIM_DATA;
    info.type = 0;
    info.id = 0x7531;
    info.data = 0;
    info.text = "SakeAbout";
    info.cch = 9;
    call_begin("insert.string");
    done = InsertMenuItemA(menu, 0, TRUE, &info);
    call_end("insert.string", (DWORD)done);
    put_menu(menu);

    call_begin("drawmenubar");
    done = DrawMenuBar(window);
    call_end("drawmenubar", (DWORD)done);

    call_begin("setwindowpos.notopmost");
    done = SetWindowPos(window, (HWND)-2, 0, 0, 0, 0, 0x233u);
    call_end("setwindowpos.notopmost", (DWORD)done);

    call_begin("setwindowpos.top");
    done = SetWindowPos(window, NULL, 0, 0, 0, 0, 0x33u);
    call_end("setwindowpos.top", (DWORD)done);

    call_begin("delete.close");
    done = DeleteMenu(menu, SC_CLOSE, MF_BYCOMMAND);
    call_end("delete.close", (DWORD)done);
    put_menu(menu);

    call_begin("drawmenubar.again");
    done = DrawMenuBar(window);
    call_end("drawmenubar.again", (DWORD)done);

    put_rects(window);
    logging = 0;
    SetLastError(MARK);
    done = DestroyWindow(window);
    put_value("destroy", (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");

    window = CreateWindowExA(0, "SakeSysMenuThick", "SakeSysMenuThick2", WS_TRIAL, -448, -180, 640, 480, NULL, NULL, module, NULL);
    put_value("second", window != NULL);
    put("\r\n");
    logging = 1;
    call_begin("second.setwindowpos.notopmost");
    done = SetWindowPos(window, (HWND)-2, 0, 0, 0, 0, 0x233u);
    call_end("second.setwindowpos.notopmost", (DWORD)done);
    call_begin("second.setwindowpos.top");
    done = SetWindowPos(window, NULL, 0, 0, 0, 0, 0x33u);
    call_end("second.setwindowpos.top", (DWORD)done);
    call_begin("second.drawmenubar");
    done = DrawMenuBar(window);
    call_end("second.drawmenubar", (DWORD)done);
    put_rects(window);
    logging = 0;
    SetLastError(MARK);
    done = DestroyWindow(window);
    put_value("destroy", (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
    put("sysmenuthick: end\r\n");
    ExitProcess(42);
}

static void put_rects(HWND window) {
    RECT got;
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
