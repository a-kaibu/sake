/*
 * VCL のフォームの平らなスクロールバー (comctl32 の InitializeFlatSB・FlatSB_SetScrollProp・FlatSB_SetScrollInfo・
 * FlatSB_GetScrollPos) と、手続きが WM_WINDOWPOSCHANGING で旗を書き換える SetWindowPos の縦断シナリオ。体験版 9ecf の
 * 実行ファイルはコモンコントロール版 6 の manifest を持たず (版 5.82)、WM_CREATE の中で InitializeFlatSB を呼び、旗 0x14 の
 * SetWindowPos に TCustomForm.WMWindowPosChanging が SWP_NOMOVE を足す。どのウィンドウも見せない。
 *
 * メッセージは m (番号)・e (最後のエラー)・w・l・r (答え)、WINDOWPOS は f (旗)・a (後ろの窓の値) か self (自分か) で、数は
 * 16 進で書く。各呼び出しの後に、様式・長方形・手続きが自分のままか・GetScrollInfo の答えも書く。
 */
#include "out.h"
#include "user.h"

/* ウィンドウの手続きの番地は番地の幅。 */
typedef __INTPTR_TYPE__ ADDRESS;
#ifdef _WIN64
IMPORT ADDRESS WINAPI GetWindowLongPtrA(HWND hwnd, int index);
IMPORT ADDRESS WINAPI SetWindowLongPtrA(HWND hwnd, int index, ADDRESS value);
#define GET_PROC(window) GetWindowLongPtrA(window, -4)
#define SET_PROC(window, value) SetWindowLongPtrA(window, -4, (ADDRESS)(value))
#else
#define GET_PROC(window) ((ADDRESS)GetWindowLongA(window, -4))
#define SET_PROC(window, value) ((ADDRESS)SetWindowLongA(window, -4, (LONG)(value)))
#endif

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

#define WM_GETMINMAXINFO 0x0024u
#define MARK 1234u
#define WM_WINDOWPOSCHANGING 0x0046u
#define WM_WINDOWPOSCHANGED 0x0047u
#define WM_GETOBJECT 0x003Du
#define WM_NCCREATE 0x0081u
#define WM_PARENTNOTIFY 0x0210u
#define WM_GETICON 0x007Fu

typedef struct {
    UINT size;
    UINT mask;
    int min;
    int max;
    UINT page;
    int pos;
    int track;
} SCROLLINFO;

IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI InitializeFlatSB(HWND hwnd);
IMPORT BOOL WINAPI FlatSB_SetScrollProp(HWND hwnd, UINT index, int value, BOOL redraw);
IMPORT int WINAPI FlatSB_SetScrollInfo(HWND hwnd, int bar, SCROLLINFO *info, BOOL redraw);
IMPORT int WINAPI FlatSB_GetScrollPos(HWND hwnd, int bar);
IMPORT BOOL WINAPI GetScrollInfo(HWND hwnd, int bar, SCROLLINFO *info);

static void call_begin(const char *name);
static void call_end(const char *name, DWORD result);

static int depth;
static int logging;
static HWND owner;

/* 先頭の 0 を省いた 16 進。 */
static void put_short(DWORD value) {
    char text[9];
    int at = 8;
    text[8] = 0;
    do {
        text[--at] = "0123456789abcdef"[value & 15];
        value >>= 4;
    } while (value != 0);
    put(text + at);
}

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_short(value);
}

static void put_rect(const char *name, const RECT *rect) {
    put(name);
    put("=");
    put_short((DWORD)rect->left);
    put(",");
    put_short((DWORD)rect->top);
    put(",");
    put_short((DWORD)rect->right);
    put(",");
    put_short((DWORD)rect->bottom);
}

static void indent(void) {
    int i;
    for (i = 0; i < depth; i++) {
        put("  ");
    }
}

/* 手続きが WM_WINDOWPOSCHANGING の旗に足すもの (VCL の TCustomForm.WMWindowPosChanging)。 */
static UINT extra_flags;
static int created;
static void in_create(HWND hwnd);

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    RECT before;
    DWORD entered;
    if (!logging || msg >= 0xC000u || (msg == WM_GETICON && lparam != 0) || msg == WM_GETOBJECT) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    entered = GetLastError();
    indent();
    put(hwnd == owner ? "owner" : (GetWindowLongA(hwnd, -16) & 0x40000000) != 0 ? "inner" : (GetWindowLongA(hwnd, -16) & 0x00070000) != 0 ? "main" : "first");
    put_value(" m", msg);
    put_value(" e", entered);
    put_value(" w", wparam);
    switch (msg) {
    case WM_NCCALCSIZE: {
        const RECT *rects = (const RECT *)lparam;
        const WINDOWPOS *pos;
        if (wparam == 0) {
            put_rect(" new", rects);
            break;
        }
        pos = *(const WINDOWPOS *const *)(rects + 3);
        before = rects[0];
        put_rect(" new", &before);
        put_rect(" win", rects + 1);
        put_rect(" cli", rects + 2);
        put_value(" f", pos->flags);
        if ((DWORD)(__SIZE_TYPE__)pos->after + 2u <= 3u) {
            put_value(" a", (DWORD)(__SIZE_TYPE__)pos->after);
        } else {
            put_value(" self", pos->after == hwnd);
        }
        break;
    }
    case WM_WINDOWPOSCHANGING:
    case WM_WINDOWPOSCHANGED: {
        const WINDOWPOS *pos = (const WINDOWPOS *)lparam;
        put_value(" pos", (DWORD)pos->x);
        put(",");
        put_short((DWORD)pos->y);
        put(",");
        put_short((DWORD)pos->cx);
        put(",");
        put_short((DWORD)pos->cy);
        put_value(" f", pos->flags);
        if ((DWORD)(__SIZE_TYPE__)pos->after + 2u <= 3u) {
            put_value(" a", (DWORD)(__SIZE_TYPE__)pos->after);
        } else {
            put_value(" self", pos->after == hwnd);
        }
        break;
    }
    case WM_GETMINMAXINFO:
        break;
    case WM_PARENTNOTIFY:
        put_value(" lparam_set", lparam != 0);
        break;
    case WM_NCCREATE:
    case WM_CREATE:
        break;
    default:
        put_value(" l", (DWORD)lparam);
        break;
    }
    put("\r\n");
    depth++;
    if (msg == WM_WINDOWPOSCHANGING) {
        ((WINDOWPOS *)lparam)->flags |= extra_flags;
    }
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    if (msg == WM_CREATE && hwnd != owner && created != 0) {
        in_create(hwnd);
    }
    depth--;
    indent();
    put("ret");
    put_value(" m", msg);
    put_value(" r", (DWORD)result);
    if (msg == WM_NCCALCSIZE) {
        put_rect(" after", (RECT *)lparam);
    }
    put("\r\n");
    return result;
}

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
    put_value(" r", result);
    put_value(" e", error);
    put("\r\n");
}

static HWND create(const char *name, DWORD ex, DWORD style, int x, int y, int cx, int cy, HWND parent) {
    HWND window;
    call_begin(name);
    window = CreateWindowExA(ex, "SakeFlatForm", "", style, x, y, cx, cy, parent, NULL, GetModuleHandleA(NULL), NULL);
    call_end(name, window != NULL);
    return window;
}

static void place(const char *name, HWND window, HWND after, int x, int y, int cx, int cy, UINT flags) {
    call_begin(name);
    call_end(name, (DWORD)SetWindowPos(window, after, x, y, cx, cy, flags));
}

static void words(const char *name, const DWORD *at, int count) {
    int i;
    put(name);
    for (i = 0; i < count; i++) {
        put(i == 0 ? "=" : ",");
        put_short(at[i]);
    }
}

/* 様式・長方形・手続き・スクロールバーの範囲。 */
static void state(HWND window) {
    SCROLLINFO info;
    DWORD *at = (DWORD *)&info;
    RECT rect;
    int bar;
    DWORD i;
    put_value("state style", (DWORD)GetWindowLongA(window, -16));
    put_value(" ex", (DWORD)GetWindowLongA(window, -20));
    put_value(" own_proc", GET_PROC(window) == (ADDRESS)proc);
    GetWindowRect(window, &rect);
    put_rect(" win", &rect);
    GetClientRect(window, &rect);
    put_rect(" cli", &rect);
    put("\r\n");
    for (bar = 0; bar < 2; bar++) {
        BOOL ok;
        for (i = 0; i < sizeof info / 4; i++) {
            at[i] = 0xEEEEEEEEu;
        }
        info.size = sizeof info;
        info.mask = 0x17;
        SetLastError(MARK);
        ok = GetScrollInfo(window, bar, &info);
        put_value(bar == 0 ? "  h" : "  v", (DWORD)ok);
        put_value(" e", GetLastError());
        words(" info", at, 7);
        put("\r\n");
    }
}

static void initialize(HWND window) {
    call_begin("initialize");
    call_end("initialize", (DWORD)InitializeFlatSB(window));
}

/* VCL は WM_CREATE の中で InitializeFlatSB を呼ぶ。 */
static void in_create(HWND hwnd) {
    initialize(hwnd);
}

static void prop(HWND window, UINT index, int value, BOOL redraw) {
    BOOL answer;
    call_begin("prop");
    answer = FlatSB_SetScrollProp(window, index, value, redraw);
    put_value("index", index);
    call_end(" prop", (DWORD)answer);
}

static void scroll(HWND window, int bar, UINT page) {
    SCROLLINFO info = {sizeof(SCROLLINFO), 0x17, 0, 0, 0, 0, 0};
    info.page = page;
    call_begin("scroll");
    call_end(bar == 0 ? "scroll.horizontal" : "scroll.vertical", (DWORD)FlatSB_SetScrollInfo(window, bar, &info, TRUE));
    call_begin("position");
    call_end("position", (DWORD)FlatSB_GetScrollPos(window, bar));
}

/* VCL の TControlScrollBar.Update の順。 */
static void bars(const char *name, HWND window, BOOL redraw, int tracking, UINT height, UINT width) {
    put(name);
    put("\r\n");
    prop(window, 0x100, tracking, redraw);
    prop(window, 0x40, 0xFFFFFF, FALSE);
    scroll(window, 1, height);
    state(window);
    prop(window, 0x200, 0, redraw);
    prop(window, 0x80, 0xFFFFFF, FALSE);
    scroll(window, 0, width);
    state(window);
}

static void rewritten(const char *name, HWND window, UINT flags, int x, int y, int cx, int cy) {
    extra_flags = flags;
    place(name, window, NULL, x, y, cx, cy, 0x14u);
    extra_flags = 0;
    state(window);
}

void entry(void) {
    WNDCLASSA wc = {0, proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeFlatForm"};
    HWND first;
    HWND form;
    HWND inner;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("flatform: start\r\n");
    wc.instance = GetModuleHandleA(NULL);
    RegisterClassA(&wc);
    owner = CreateWindowExA(0, "SakeFlatForm", "SakeFlatForm", 0x84CA0000u, 0x200, 0x180, 0, 0, NULL, NULL, wc.instance, NULL);
    logging = 1;
    created = 1;
    first = create("first", 0x80u, 0x06C80000u, 26, 26, 0x140, 0xF0, owner);
    state(first);
    bars("first.bars", first, -1, 1, 0xCA, 0x131);
    rewritten("first.nomove", first, 0x2u, 0x1A, 0x1A, 0x93, 0xF0);
    rewritten("first.nomove.moved", first, 0x2u, 0x40, 0x50, 0x140, 0x3D);
    rewritten("first.nomove.same", first, 0x2u, 0x60, 0x70, 0x140, 0x3D);
    rewritten("first.nosize", first, 0x1u, 0x60, 0x70, 0x100, 0x50);
    rewritten("first.nosize.same", first, 0x1u, 0x60, 0x70, 0x130, 0x60);
    rewritten("first.nothing", first, 0x3u, 0x20, 0x30, 0x130, 0x60);
    rewritten("first.untouched", first, 0u, 0x1A, 0x1A, 0x334, 0xE3);
    form = create("main", 0x10000u, 0x06CF0000u, 26, 26, 0x143, 0xE3, owner);
    state(form);
    bars("main.bars", form, -1, 0, 0xBC, 0x134);
    bars("main.bars.again", form, 0, 0, 0xBC, 0x134);
    created = 0;
    inner = create("inner", 0x10200u, 0x46000000u, 0, 0, 0x13B, 0xC8, form);
    state(inner);
    bars("inner.before", inner, -1, 0, 0xC5, 0x138);
    initialize(inner);
    state(inner);
    bars("inner.after", inner, 0, 0, 0xC5, 0x138);
    initialize(inner);
    place("inner.pos", inner, NULL, 0, 0, 0, 0, 0x13u);
    place("inner.pos.bottom", inner, (HWND)1, 0, 0, 0, 0, 0x13u);
    rewritten("main.size", form, 0u, 0x1A, 0x1A, 0x334, 0xE3);
    rewritten("main.move", form, 0u, 0x15E, 0x1A, 0x334, 0xE3);
    bars("main.bars.sized", form, 0, 0, 0xBC, 0x325);
    call_begin("initialize.null");
    call_end("initialize.null", (DWORD)InitializeFlatSB(NULL));
    call_begin("destroy.inner");
    call_end("destroy.inner", (DWORD)DestroyWindow(inner));
    call_begin("destroy.main");
    call_end("destroy.main", (DWORD)DestroyWindow(form));
    call_begin("destroy.first");
    call_end("destroy.first", (DWORD)DestroyWindow(first));
    put("flatform: exit\r\n");
    ExitProcess(42);
}
