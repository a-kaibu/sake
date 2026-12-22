/*
 * DXUT (Direct3D のサンプルの枠組) が窓を作って見せるまでの縦断シナリオ (shell32・user32)。体験版 4907 は、キー操作の
 * 補助の設定を SystemParametersInfoA で読み (SPI_GETSTICKYKEYS・SPI_GETTOGGLEKEYS・SPI_GETFILTERKEYS)、実行ファイルの
 * 最初のアイコンを ExtractIconA で取ってクラスに付け、AdjustWindowRect で大きさを決め、見えない重なる窓 (様式 0x00CA0000)
 * を CW_USEDEFAULT で作る。その後 SetWindowLongA で GWL_STYLE を同じ 0x00CA0000 (作るときに足された WS_CLIPSIBLINGS を
 * 外す) にし、SetWindowPos(HWND_NOTOPMOST) で旗 0 と SWP_NOSIZE | SWP_SHOWWINDOW の順に呼び、ClipCursor(NULL) を呼ぶ。
 *
 * CW_USEDEFAULT の置き場所は起動のたびにずれるので、SetWindowPos で置くまでの長方形は左上からの差で書く。他の窓 (IME) への
 * メッセージは書かない。
 *
 * 起動メニューで選んだ大きさが作ったときと違えば、隠れた窓の大きさを変えて置く (grow)。
 *
 * カーソルは窓の外 (1020, 764) に置く。
 *
 * 各呼び出しの答えと最後のエラー、その間に窓に届くメッセージを guest/swpmove.c と同じ書き方で全て書く。資源は guest/iconerr.rc。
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

IMPORT HICON WINAPI ExtractIconA(HINSTANCE instance, LPCSTR file, UINT index);
IMPORT DWORD WINAPI GetModuleFileNameA(HINSTANCE module, char *path, DWORD size);
IMPORT BOOL WINAPI AdjustWindowRect(RECT *rect, DWORD style, BOOL menu);
IMPORT BOOL WINAPI SystemParametersInfoA(UINT action, UINT param, void *out, UINT flags);
IMPORT BOOL WINAPI SetCursorPos(int x, int y);
IMPORT HCURSOR WINAPI SetCursor(HCURSOR cursor);
IMPORT HCURSOR WINAPI GetCursor(void);
IMPORT void WINAPI Sleep(DWORD ms);
IMPORT BOOL WINAPI ClipCursor(const RECT *rect);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);

#define WS_TRIAL 0x00CA0000u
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
/* 窓を決めた位置に置いたか (置くまでは長方形を左上からの差で書く)。 */
static int placed;
static HICON class_icon;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static POINT origin;

static void put_rect(const char *name, const RECT *rect) {
    put(name);
    put("=");
    put_hex((DWORD)(rect->left - origin.x));
    put(",");
    put_hex((DWORD)(rect->top - origin.y));
    put(",");
    put_hex((DWORD)(rect->right - origin.x));
    put(",");
    put_hex((DWORD)(rect->bottom - origin.y));
}

/* 置くまでは `rect` の左上を長方形の原点にする。 */
static void origin_at(const RECT *rect) {
    origin.x = placed ? 0 : rect->left;
    origin.y = placed ? 0 : rect->top;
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
    if (msg >= 0xC000u || (msg == 0x007Fu && lparam != 0) || msg == WM_GETOBJECT || msg == 0x0164u) {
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
        origin_at(&before);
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
    case 0x0024u:
        break;
    case 0x007Cu:
    case 0x007Du:
        put_value(" old", ((const DWORD *)lparam)[0]);
        put_value(" new", ((const DWORD *)lparam)[1]);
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
    origin.x = 0;
    origin.y = 0;
    put("\r\n");
    return result;
}

static void pump(HWND window) {
    MSG msg;
    int i;
    for (i = 0; i < 40 && PeekMessageA(&msg, NULL, 0, 0, 1); i++) {
        if (msg.message < 0xC000u && msg.hwnd == window) {
            put_value("peek", msg.message);
            put("\r\n");
        }
        depth++;
        DispatchMessageA(&msg);
        depth--;
    }
}

static void rects(const char *name, HWND window) {
    RECT got;
    put(name);
    GetWindowRect(window, &got);
    origin_at(&got);
    put_rect(" window", &got);
    origin.x = 0;
    origin.y = 0;
    GetClientRect(window, &got);
    put_rect(" client", &got);
    put_value(" style", (DWORD)GetWindowLongA(window, -16));
    put_value(" ex", (DWORD)GetWindowLongA(window, -20));
    put("\r\n");
}

/* cbSize の後は 0xCC で埋めて呼び、答えと最後のエラーと書かれた語を書く。 */
static void keys(const char *name, UINT action, DWORD size) {
    DWORD words[8];
    DWORD i;
    BOOL done;
    for (i = 0; i < 8; i++) {
        words[i] = 0xCCCCCCCCu;
    }
    words[0] = size;
    SetLastError(MARK);
    done = SystemParametersInfoA(action, size, words, 0);
    put_value(name, (DWORD)done);
    put_value(" error", GetLastError());
    put(" words=");
    for (i = 0; i < 8; i++) {
        put_hex(words[i]);
        put(i < 7 ? "," : "\r\n");
    }
}

static void place(const char *name, HWND window, int cx, int cy, UINT flags) {
    BOOL done;
    put(name);
    put(".call\r\n");
    SetLastError(MARK);
    depth++;
    done = SetWindowPos(window, (HWND)-2, 0x1a, 0x1a, cx, cy, flags);
    depth--;
    put_value(name, (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
    rects(name, window);
}

/* クラスのカーソルのある窓の、既定の処理の WM_SETCURSOR: 当たり hit とマウスのメッセージ mouse の答えと、カーソルがどれになるか。 */
static void cursor_of(HWND window, HCURSOR class_cursor, DWORD hit, DWORD mouse) {
    LRESULT result;
    SetCursor(NULL);
    SetLastError(MARK);
    result = DefWindowProcA(window, WM_SETCURSOR, (WPARAM)window, (LPARAM)(mouse << 16 | hit));
    put_value("setcursor hit", hit);
    put_value(" mouse", mouse);
    put_value(" result", (DWORD)result);
    put_value(" error", GetLastError());
    put_value(" class", GetCursor() == class_cursor);
    put_value(" null", GetCursor() == NULL);
    put("\r\n");
}

static void cursors(HWND window, HCURSOR class_cursor) {
    static const DWORD HITS[] = {1, 2, 0, 18, 3};
    DWORD i;
    for (i = 0; i < 5; i++) {
        cursor_of(window, class_cursor, HITS[i], 0x200);
    }
    cursor_of(window, class_cursor, 1, 0x201);
    cursor_of(window, class_cursor, 1, 0);
}

void entry(void) {
    char path[300];
    HINSTANCE module;
    WNDCLASSA wc;
    RECT want;
    HWND window;
    BOOL done;
    LONG old;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dxutwin: start\r\n");
    keys("sticky", 0x3Au, 8);
    keys("toggle", 0x34u, 8);
    keys("filter", 0x32u, 0x18);
    keys("sticky.badsize", 0x3Au, 12);
    keys("toggle.badsize", 0x34u, 12);
    keys("filter.badsize", 0x32u, 8);
    SetCursorPos(1020, 764);
    module = GetModuleHandleA(NULL);
    GetModuleFileNameA(NULL, path, sizeof path);
    SetLastError(MARK);
    class_icon = ExtractIconA(module, path, 0);
    put_value("icon", class_icon != NULL);
    put_value(" one", class_icon == (HICON)1);
    put_value(" error", GetLastError());
    put("\r\n");
    wc.style = 8u;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = class_icon;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = GetStockObject(BLACK_BRUSH);
    wc.menu_name = NULL;
    wc.class_name = "SakeDxutWin";
    SetLastError(MARK);
    put_value("class", RegisterClassA(&wc) != 0);
    put_value(" error", GetLastError());
    put("\r\n");
    want.left = 0;
    want.top = 0;
    want.right = 640;
    want.bottom = 480;
    SetLastError(MARK);
    done = AdjustWindowRect(&want, WS_TRIAL, FALSE);
    put_value("adjust", (DWORD)done);
    put_value(" error", GetLastError());
    put_rect(" rect", &want);
    put("\r\n");
    put("create.call\r\n");
    SetLastError(MARK);
    depth++;
    window = CreateWindowExA(0, "SakeDxutWin", "SakeDxutWin", WS_TRIAL, 0x1a, 0x1a,
                             want.right - want.left, want.bottom - want.top, NULL, NULL, module, NULL);
    depth--;
    put_value("window", window != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    rects("created", window);
    keys("sticky.set", 0x3Au, 8);
    put("restyle.call\r\n");
    SetLastError(MARK);
    depth++;
    old = SetWindowLongA(window, -16, (LONG)WS_TRIAL);
    depth--;
    put_value("restyle", (DWORD)old);
    put_value(" error", GetLastError());
    put("\r\n");
    rects("restyled", window);
    placed = 1;
    place("move", window, want.right - want.left, want.bottom - want.top, 0);
    SetLastError(MARK);
    done = ClipCursor(NULL);
    put_value("clip", (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
    place("show", window, 0, 0, 0x41u);
    pump(window);
    rects("shown", window);
    put("destroy.call\r\n");
    SetLastError(MARK);
    done = DestroyWindow(window);
    put_value("destroy", (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
    /* 体験版 4907 の起動メニューで 800x600 を選んだ形: 640x480 の大きさで作った隠れた窓を、大きさを変えて置いて見せる。 */
    placed = 0;
    put("grow.create.call\r\n");
    SetLastError(MARK);
    depth++;
    window = CreateWindowExA(0, "SakeDxutWin", "SakeDxutWin", WS_TRIAL, 0x1a, 0x1a, 656, 519, NULL, NULL, module, NULL);
    depth--;
    put_value("grow.window", window != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    rects("grow.created", window);
    placed = 1;
    place("grow", window, 816, 639, 0);
    place("grow.show", window, 0, 0, 0x41u);
    pump(window);
    rects("grow.shown", window);
    cursors(window, wc.cursor);
    /* 本物のカーソルを窓の中へ入れる (WM_NCHITTEST・WM_SETCURSOR・WM_MOUSEMOVE が届く)。 */
    SetCursor(NULL);
    SetCursorPos(400, 300);
    Sleep(50);
    pump(window);
    put_value("cursor.entered", GetCursor() == wc.cursor);
    put("\r\n");
    SetCursorPos(1020, 764);
    Sleep(50);
    pump(window);
    put("grow.destroy.call\r\n");
    SetLastError(MARK);
    done = DestroyWindow(window);
    put_value("grow.destroy", (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
    put("dxutwin: end\r\n");
    ExitProcess(42);
}
