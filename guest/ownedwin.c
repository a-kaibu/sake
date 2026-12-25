/*
 * 持ち主のある重なるウィンドウを隠したまま作って壊す縦断シナリオ (user32 の CreateWindowExA の持ち主、GetParent・GetWindow・
 * GetWindowLongA・IsIconic)。体験版 c02c の Inno Setup の子 trial.tmp (Delphi) と同じく、見える大きさ 0 のポップアップ
 * (TApplication、様式 0x94CA0000) を持ち主にして、アイコンの無いクラスの重なるウィンドウ (TMainForm、様式 0x06CF0000、
 * 位置 (1, 95)、大きさ 320 x 240) を作る (owned)。同じウィンドウを持ち主なしでも作り (alone)、並べて比べられるようにする。
 *
 * 作る間・壊す間・それぞれの後に取り出すメッセージ (PeekMessageA で PM_REMOVE、無くなるまで、多くて 40) を入れ子の深さを
 * つけて全て書く。持ち主の手続きは WM_DESTROY・WM_NCDESTROY・WM_UAHDESTROYWINDOW と、最後に壊す間の WM_WINDOWPOSCHANGED・
 * WM_KILLFOCUS だけを書く (IME のメッセージは機械で違う)。画面の合成が後から投函する WM_DWMNCRENDERINGCHANGED は届く時が
 * 決まらないので書かない。WM_GETMINMAXINFO の番地も書かない。WM_NCCREATE と WM_CREATE は CREATESTRUCTA の親の欄と GetParent が持ち主かを書く。
 * 問いは結果と最後のエラー (前に 1234 にする) を書く。最後に、持ち主を壊すと持たれたウィンドウも壊れるところを書く。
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
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT command);
IMPORT BOOL WINAPI IsIconic(HWND hwnd);

#define WS_TRIAL 0x94CA0000u
#define WS_VISIBLE 0x10000000u
#define WS_FORM 0x06CF0000u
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
    case WM_CREATE: {
        const CREATESTRUCTA *create = (const CREATESTRUCTA *)lparam;
        HWND parent = GetParent(hwnd);
        put_value(" struct_parent", create->parent == NULL ? 0u : (create->parent == owner ? 1u : 2u));
        put_value(" get_parent", parent == NULL ? 0u : (parent == owner ? 1u : 2u));
        break;
    }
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
    if (msg == 0x007Fu) {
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

static void drain(HWND window) {
    MSG msg;
    int i;
    for (i = 0; i < 40 && PeekMessageA(&msg, NULL, 0, 0, 1); i++) {
        if (msg.message < 0xC000u && msg.message != WM_DWMNCRENDERINGCHANGED) {
            put_value("peek", msg.message);
            put_value(" same", msg.hwnd == window);
            put("\r\n");
        }
        depth++;
        DispatchMessageA(&msg);
        depth--;
    }
}

static void handle(const char *name, HWND got) {
    DWORD error = GetLastError();
    put_value(name, got == NULL ? 0u : (got == owner ? 1u : 2u));
    put_value(" error", error);
    put("\r\n");
}

static void number(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put_value(name, got);
    put_value(" error", error);
    put("\r\n");
}

static void ask(HWND window) {
    RECT got;
    SetLastError(MARK);
    handle("ask.parent", GetParent(window));
    SetLastError(MARK);
    handle("ask.owner", GetWindow(window, GW_OWNER));
    SetLastError(MARK);
    handle("ask.long_parent", (HWND)GetWindowLongA(window, GWL_HWNDPARENT));
    SetLastError(MARK);
    number("ask.style", (DWORD)GetWindowLongA(window, -16));
    SetLastError(MARK);
    number("ask.ex_style", (DWORD)GetWindowLongA(window, -20));
    SetLastError(MARK);
    number("ask.visible", (DWORD)IsWindowVisible(window));
    SetLastError(MARK);
    number("ask.iconic", (DWORD)IsIconic(window));
    GetWindowRect(window, &got);
    put_rect("ask.window", &got);
    GetClientRect(window, &got);
    put_rect(" client", &got);
    put("\r\n");
}

static HWND create(HINSTANCE module, HWND parent) {
    HWND window;
    put("create.call\r\n");
    SetLastError(MARK);
    depth++;
    window = CreateWindowExA(0, "SakeOwnedForm", "MainForm", WS_FORM, 1, 95, 320, 240, parent, NULL, module, NULL);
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
    if (window != owner) {
        put_value(" error", GetLastError());
    }
    put("\r\n");
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    HWND window;
    MSG msg;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ownedwin: start\r\n");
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
    wc.style = 8;
    wc.proc = proc;
    wc.icon = NULL;
    wc.class_name = "SakeOwnedForm";
    put_value(" class.form", RegisterClassA(&wc) != 0);
    put("\r\n");
    owner = CreateWindowExA(0, "SakeOwnerApp", "SakeOwnerApp", WS_TRIAL, 512, 384, 0, 0, NULL, NULL, module, NULL);
    while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
        DispatchMessageA(&msg);
    }

    SetLastError(MARK);
    number("iconic.owner", (DWORD)IsIconic(owner));
    SetLastError(MARK);
    number("iconic.null", (DWORD)IsIconic(NULL));
    SetLastError(MARK);
    number("iconic.bad", (DWORD)IsIconic((HWND)0x1234FFF0u));

    put("alone\r\n");
    window = create(module, NULL);
    ask(window);
    drain(window);
    destroy(window);
    drain(window);

    put("owned\r\n");
    window = create(module, owner);
    ask(window);
    drain(window);
    destroy(window);
    drain(window);
    SetLastError(MARK);
    handle("owner.owner", GetWindow(owner, GW_OWNER));

    put("owner.first\r\n");
    window = create(module, owner);
    drain(window);
    watch = TRUE;
    destroy(owner);
    number("left.form", (DWORD)IsWindow(window));
    put("ownedwin: end\r\n");
    ExitProcess(42);
}
