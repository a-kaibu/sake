/*
 * 枠とメニューのあるウィンドウを見せる縦断シナリオ (user32 の ShowWindow(SW_SHOWDEFAULT) と UpdateWindow)。NScripter の
 * 体験版の起動と同じ順に、黒い背景のクラスで NScripter の様式と長方形のメニューつきの隠れたウィンドウを作り (WM_CREATE で
 * 項目の印を変えて同じメニューへ SetMenu)、最上段のポップアップを位置で二つ消して DrawMenuBar を呼び、ShowWindow
 * (WinMain に渡る SW_SHOWDEFAULT) と UpdateWindow を呼ぶ。
 *
 * 資源は guest/showframed.rc (体験版の IDR_MENU と同じ形の表)。
 * ShowWindow と UpdateWindow の間と、その後に取り出すメッセージ (PeekMessageA で PM_REMOVE、無くなるまで、多くて 40)
 * を入れ子の深さをつけて全て書く。WM_NCCALCSIZE は wParam と最初の長方形 (既定の処理の前と後)、WINDOWPOS は位置と
 * 大きさと旗、WM_MOVE・WM_SIZE は lParam を書く。DC・領域・スレッドの番号は数値を書かない (WM_ERASEBKGND と WM_PAINT
 * の wParam、WM_ACTIVATEAPP の lParam、WINDOWPOS の後ろの窓は 0・自分・他の印、登録したメッセージは書かない)。
 * メニューの行を描く WM_UAHDRAWMENU (0x91)・WM_UAHDRAWMENUITEM (0x92)・WM_UAHINITMENU (0x93) は lParam の中身を
 * (ハンドルは同じかどうかで) 書く (WM_UAHDRAWMENUITEM は 29 語の全て)。他のプロセス (タスクバー) が DPI を lParam に
 * つけて送る WM_GETICON は書かない (届く時は Windows の都合で決まる)。他の WM_GETICON は wParam と、既定の処理の答えが 0 か・クラスのアイコンか。各メッセージの
 * 既定の処理の答えと、手続きに入ったときの最後のエラーも書く。後にウィンドウとクライアントの長方形と、
 * 最上段の最初の項目の長方形 (それぞれの後の最後のエラーも) を書き、壊す。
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

typedef struct {
    UINT size;
    UINT mask;
    UINT type;
    UINT state;
    UINT id;
    HMENU sub;
    void *checked;
    void *unchecked;
    DWORD data;
    char *text;
    UINT text_length;
} MENUITEMINFOA;

IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI SetMenu(HWND hwnd, HMENU menu);
IMPORT BOOL WINAPI DrawMenuBar(HWND hwnd);
IMPORT BOOL WINAPI DeleteMenu(HMENU menu, UINT position, UINT flags);
IMPORT BOOL WINAPI SetMenuItemInfoA(HMENU menu, UINT item, BOOL by_position, const MENUITEMINFOA *info);
IMPORT BOOL WINAPI GetMenuItemRect(HWND hwnd, HMENU menu, UINT item, RECT *rect);
IMPORT BOOL WINAPI AdjustWindowRect(RECT *rect, DWORD style, BOOL menu);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT HMENU WINAPI GetSubMenu(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);

#define WS_NSCRIPTER 0x02CA0000u
#define MARK 1234u
#define WM_WINDOWPOSCHANGING 0x0046u
#define WM_WINDOWPOSCHANGED 0x0047u
#define WM_ERASEBKGND 0x0014u
#define WM_PAINT 0x000Fu
#define WM_ACTIVATEAPP 0x001Cu
#define WM_SETCURSOR 0x0020u
#define SW_SHOWDEFAULT 10
#ifndef SHOW_COMMAND
#define SHOW_COMMAND SW_SHOWDEFAULT
#endif
/* 見せた後に取り出すメッセージの上限。 */
#ifndef PEEK_LIMIT
#define PEEK_LIMIT 40
#endif
#define MF_BYPOSITION 0x0400u
#define BLACK_BRUSH 4

static int depth;
/* 前面を取れるかは前に動いたプロセスで変わる。1 で作ると、それで変わるメッセージ (WM_NCACTIVATE、メニューの行を描く 3 つ、
 * IME の知らせ) と、壊すときのメッセージを書かない。 */
#ifndef ANY_FOREGROUND
#define ANY_FOREGROUND 0
#endif
static int destroying;

static int with_foreground(UINT msg) {
    return destroying || msg == 0x0086u || (msg >= 0x0091u && msg <= 0x0093u) || msg == 0x0282u;
}
static HICON class_icon;
static int in_create;
static HMENU created;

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
    if (msg == WM_CREATE && in_create) {
        MENUITEMINFOA info;
        in_create = 0;
        info.size = sizeof info;
        info.mask = 1;
        info.type = 0;
        info.state = 8;
        info.id = 0;
        info.sub = NULL;
        info.checked = NULL;
        info.unchecked = NULL;
        info.data = 0;
        info.text = NULL;
        info.text_length = 0;
        SetMenuItemInfoA(created, 40004, FALSE, &info);
        SetMenu(hwnd, created);
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    if (in_create || (ANY_FOREGROUND && with_foreground(msg)) || msg >= 0xC000u || (msg == 0x007Fu && lparam != 0)) {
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
    case 0x0091u:
    case 0x0093u: {
        const DWORD *words = (const DWORD *)lparam;
        put_value(" menu_same", (HMENU)words[0] == created);
        put_value(" dc", words[1] != 0);
        put_value(" flags", words[2]);
        break;
    }
    case 0x0092u: {
        const DWORD *words = (const DWORD *)lparam;
        int i;
        DWORD position = words[15];
        HMENU sub = GetSubMenu(created, (int)position);
        put_value(" ctl", words[0]);
        put(",");
        put_hex(words[1]);
        put_value(" item_same", sub != NULL ? words[2] == (DWORD)sub : words[2] == GetMenuItemID(created, (int)position));
        put_value(" action", words[3]);
        put(",");
        put_hex(words[4]);
        put_value(" hwnd_same", (HWND)words[5] == hwnd);
        put_value(" hwnd_menu", (HMENU)words[5] == created);
        put_value(" dc_same", words[6] != 0 && words[6] == words[13]);
        put(" rect=");
        for (i = 7; i < 11; i++) {
            put_hex(words[i]);
            put(i < 10 ? "," : "");
        }
        put_value(" data", words[11]);
        put_value(" menu_same", (HMENU)words[12] == created);
        put_value(" flags", words[14]);
        put_value(" position", position);
        put(" rest=");
        for (i = 16; i < 29; i++) {
            put_hex(words[i]);
            put(i < 28 ? "," : "");
        }
        break;
    }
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
    RECT rect = {20, 50, 659, 529};
    RECT got;
    HWND window;
    MSG msg;
    int i;
    BOOL done;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("showframed: start\r\n");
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
    wc.class_name = "SakeShowFramed";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    created = LoadMenuA(module, "IDR_MENU");
    AdjustWindowRect(&rect, WS_NSCRIPTER, TRUE);
    in_create = 1;
    window = CreateWindowExA(0, "SakeShowFramed", "menu", WS_NSCRIPTER, rect.left, rect.top, rect.right - rect.left + 1,
                             rect.bottom - rect.top + 1, NULL, created, module, NULL);
    put_value("window", window != NULL);
    put("\r\n");
    DeleteMenu(created, 7, MF_BYPOSITION);
    DeleteMenu(created, 2, MF_BYPOSITION);
    put("draw.call\r\n");
    depth++;
    DrawMenuBar(window);
    depth--;

    put("show.call\r\n");
    SetLastError(MARK);
    depth++;
    done = ShowWindow(window, SHOW_COMMAND);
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
    for (i = 0; i < PEEK_LIMIT && PeekMessageA(&msg, NULL, 0, 0, 1); i++) {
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
    SetLastError(MARK);
    put_value(" item_ok", (DWORD)GetMenuItemRect(window, created, 0, &got));
    put_rect(" item", &got);
    put_value(" error", GetLastError());
    put("\r\n");
    put("destroy.call\r\n");
    destroying = 1;
    SetLastError(MARK);
    done = DestroyWindow(window);
    put_value("destroy", (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
    put("showframed: end\r\n");
    ExitProcess(42);
}
