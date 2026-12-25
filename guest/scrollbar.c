/*
 * スクロールバーの範囲と位置の関数 (SetScrollRange・GetScrollRange・SetScrollPos・GetScrollPos・SetScrollInfo・
 * GetScrollInfo) の答えと最後のエラーと、ウィンドウの様式の変化と、届くメッセージ。
 */
#include "out.h"
#include "user.h"

#define WS_HSCROLL 0x00100000u
#define WS_VSCROLL 0x00200000u

typedef struct {
    UINT size;
    UINT mask;
    int min;
    int max;
    UINT page;
    int pos;
    int track;
} INFO;

IMPORT BOOL WINAPI SetScrollRange(HWND hwnd, int bar, int min, int max, BOOL redraw);
IMPORT BOOL WINAPI GetScrollRange(HWND hwnd, int bar, int *min, int *max);
IMPORT int WINAPI SetScrollPos(HWND hwnd, int bar, int pos, BOOL redraw);
IMPORT int WINAPI GetScrollPos(HWND hwnd, int bar);
IMPORT int WINAPI SetScrollInfo(HWND hwnd, int bar, const INFO *info, BOOL redraw);
IMPORT BOOL WINAPI GetScrollInfo(HWND hwnd, int bar, INFO *info);
IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);

static int listening;

static LRESULT WINAPI proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (listening) {
        put("  message=");
        put_hex(msg);
        put(" wparam=");
        put_hex((DWORD)wparam);
        if (msg == 0x0046 || msg == 0x0047) {
            const DWORD *pos = (const DWORD *)lparam;
            put(" after=");
            put_hex(pos[1]);
            put(" x=");
            put_hex(pos[2]);
            put(" y=");
            put_hex(pos[3]);
            put(" cx=");
            put_hex(pos[4]);
            put(" cy=");
            put_hex(pos[5]);
            put(" flags=");
            put_hex(pos[6]);
        }
        if (msg == 0x0083 || msg == 0x0047) {
            RECT rect;
            GetClientRect(hwnd, &rect);
            put(" client=");
            put_hex((DWORD)rect.right);
            put(",");
            put_hex((DWORD)rect.bottom);
            put(" style=");
            put_hex((DWORD)GetWindowLongA(hwnd, -16) & (WS_HSCROLL | WS_VSCROLL));
        }
        if (msg == 0x0005) {
            put(" lparam=");
            put_hex((DWORD)lparam);
        }
        put("\r\n");
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void number(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

static void said(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    number("=", got);
    number(" error=", error);
    put("\r\n");
}

static void state(HWND hwnd, int bar) {
    INFO info;
    BOOL got;
    int min = 77, max = 78;
    info.size = sizeof info;
    info.mask = 0x17; /* SIF_ALL */
    info.min = info.max = info.pos = info.track = 79;
    info.page = 79;
    SetLastError(1234);
    got = GetScrollInfo(hwnd, bar, &info);
    said("info", (DWORD)got);
    number("  min=", (DWORD)info.min);
    number(" max=", (DWORD)info.max);
    number(" page=", info.page);
    number(" pos=", (DWORD)info.pos);
    number(" track=", (DWORD)info.track);
    number(" style=", (DWORD)GetWindowLongA(hwnd, -16) & (WS_HSCROLL | WS_VSCROLL));
    put("\r\n");
    SetLastError(1234);
    got = GetScrollRange(hwnd, bar, &min, &max);
    said("range", (DWORD)got);
    number("  min=", (DWORD)min);
    number(" max=", (DWORD)max);
    put("\r\n");
    SetLastError(1234);
    said("pos", (DWORD)GetScrollPos(hwnd, bar));
}

static void set_info(HWND hwnd, int bar, UINT mask, int min, int max, UINT page, int pos) {
    INFO info;
    info.size = sizeof info;
    info.mask = mask;
    info.min = min;
    info.max = max;
    info.page = page;
    info.pos = pos;
    info.track = 5;
    put("set info mask=");
    put_hex(mask);
    number(" min=", (DWORD)min);
    number(" max=", (DWORD)max);
    number(" page=", page);
    number(" pos=", (DWORD)pos);
    put("\r\n");
    SetLastError(1234);
    said("result", (DWORD)SetScrollInfo(hwnd, bar, &info, FALSE));
}

static void set_range(HWND hwnd, int bar, int min, int max) {
    put("set range");
    number(" min=", (DWORD)min);
    number(" max=", (DWORD)max);
    put("\r\n");
    SetLastError(1234);
    said("result", (DWORD)SetScrollRange(hwnd, bar, min, max, FALSE));
}

static void set_pos(HWND hwnd, int bar, int pos) {
    number("set pos ", (DWORD)pos);
    put("\r\n");
    SetLastError(1234);
    said("result", (DWORD)SetScrollPos(hwnd, bar, pos, FALSE));
}

static void case_of(const char *name) {
    put("-- ");
    put(name);
    put("\r\n");
}

static void script(HWND hwnd, int bar) {
    state(hwnd, bar);
    set_pos(hwnd, bar, 5);
    state(hwnd, bar);
    set_range(hwnd, bar, 10, 100);
    state(hwnd, bar);
    set_pos(hwnd, bar, 5);
    set_pos(hwnd, bar, 500);
    state(hwnd, bar);
    set_info(hwnd, bar, 0x2, 0, 0, 30, 0); /* SIF_PAGE */
    state(hwnd, bar);
    set_info(hwnd, bar, 0x4, 0, 0, 0, 60); /* SIF_POS */
    set_info(hwnd, bar, 0x4, 0, 0, 0, -60);
    set_info(hwnd, bar, 0x1, 0, 20, 0, 0); /* SIF_RANGE */
    state(hwnd, bar);
    set_info(hwnd, bar, 0x7, 0, 20, 500, 3);
    state(hwnd, bar);
    set_info(hwnd, bar, 0x7, 50, 20, 4, 30);
    state(hwnd, bar);
    set_info(hwnd, bar, 0x17, 0, 40, 4, 39);
    state(hwnd, bar);
    set_info(hwnd, bar, 0xF, 0, 40, 41, 39); /* SIF_DISABLENOSCROLL */
    state(hwnd, bar);
    set_range(hwnd, bar, 0, 0);
    state(hwnd, bar);
    set_range(hwnd, bar, -0x7fffffff, 0x7fffffff);
    state(hwnd, bar);
    set_info(hwnd, bar, 0x7, -0x7fffffff - 1, 0x7fffffff, 100, 0x7fffffff);
    state(hwnd, bar);
    set_info(hwnd, bar, 0, 0, 0, 0, 0);
}

static HWND made(DWORD style) {
    return CreateWindowExA(0, "SakeScrollClass", "", WS_POPUP | style, 100, 100, 200, 120, NULL, NULL, GetModuleHandleA(NULL), NULL);
}

void entry(void) {
    WNDCLASSA wc;
    HWND hwnd;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeScrollClass";
    RegisterClassA(&wc);

    case_of("vertical with WS_VSCROLL");
    hwnd = made(WS_VSCROLL);
    listening = 1;
    script(hwnd, 1);
    listening = 0;
    case_of("horizontal without the style");
    hwnd = made(0);
    listening = 1;
    script(hwnd, 0);
    listening = 0;
    case_of("last error by mask");
    hwnd = made(WS_VSCROLL);
    {
        UINT mask;
        int turn;
        for (turn = 0; turn < 2; turn++) {
            for (mask = 0; mask < 8; mask++) {
                set_info(hwnd, 1, mask, 0, 50, 5, 7);
            }
        }
        state(hwnd, 1);
        state(hwnd, 1);
    }
    case_of("both bars");
    hwnd = made(0);
    listening = 1;
    set_range(hwnd, 3, 0, 9);
    state(hwnd, 0);
    state(hwnd, 1);
    set_range(hwnd, 0, 0, 0);
    state(hwnd, 0);
    state(hwnd, 1);
    listening = 0;
    case_of("child");
    hwnd = CreateWindowExA(0, "SakeScrollClass", "", 0x40000000u, 3, 4, 90, 60, made(0), NULL, GetModuleHandleA(NULL), NULL);
    listening = 1;
    set_range(hwnd, 1, 0, 9);
    state(hwnd, 1);
    set_info(hwnd, 1, 0x2, 0, 0, 100, 0);
    state(hwnd, 1);
    listening = 0;
    case_of("errors: fresh, shown, hidden");
    {
        UINT mask;
        int twice;
        for (mask = 1; mask < 8; mask++) {
            number("fresh window, mask ", mask);
            put("\r\n");
            hwnd = made(WS_VSCROLL);
            set_info(hwnd, 1, mask, 0, 50, 5, 7);
            set_info(hwnd, 1, mask, 0, 50, 5, 7);
            number("hidden bar, mask ", mask);
            put("\r\n");
            set_info(hwnd, 1, 3, 0, 9, 100, 0);
            for (twice = 0; twice < 2; twice++) {
                set_info(hwnd, 1, mask, 0, 9, 100, 3);
            }
            set_info(hwnd, 1, mask | 8, 0, 9, 100, 3);
            set_info(hwnd, 1, mask | 8, 0, 9, 100, 3);
        }
        case_of("errors: pos and range");
        hwnd = made(WS_VSCROLL);
        set_range(hwnd, 1, 0, 100);
        set_range(hwnd, 1, 0, 100);
        set_range(hwnd, 1, 0, 0);
        set_range(hwnd, 1, 0, 0);
        set_pos(hwnd, 1, 1);
        set_range(hwnd, 1, 0, 30);
        case_of("errors: allocation");
        hwnd = made(0);
        set_info(hwnd, 1, 1, 0, 9, 0, 0);
        state(hwnd, 1);
        state(hwnd, 0);
        hwnd = made(0);
        set_info(hwnd, 1, 4, 0, 0, 0, 3);
        state(hwnd, 1);
        hwnd = made(0);
        set_range(hwnd, 1, 0, 0);
        state(hwnd, 1);
        hwnd = made(WS_HSCROLL);
        state(hwnd, 1);
        set_pos(hwnd, 1, 3);
    }
    case_of("huge ranges");
    hwnd = made(WS_VSCROLL);
    set_info(hwnd, 1, 7, 0, 0x7fffffff, 100, 0x7fffffff);
    state(hwnd, 1);
    set_info(hwnd, 1, 7, -2, 0x7ffffffe, 100, 0x7fffffff);
    state(hwnd, 1);
    set_info(hwnd, 1, 7, -0x7fffffff, 0x7fffffff, 0xffffffffu, 0);
    state(hwnd, 1);
    set_info(hwnd, 1, 7, -0x7fffffff - 1, 0x7fffffff, 0x7fffffffu, 5);
    state(hwnd, 1);
    set_info(hwnd, 1, 7, 0x7ffffff0, 0x7fffffff, 100, 0x7fffffff);
    state(hwnd, 1);
    set_range(hwnd, 1, -0x40000000, 0x3fffffff);
    set_range(hwnd, 1, -0x40000000, 0x40000000);
    state(hwnd, 1);
    case_of("bad arguments");
    hwnd = made(0);
    state(hwnd, 1);
    state(hwnd, 5);
    state(NULL, 1);
    set_range(hwnd, 1, 1, 0);
    state(hwnd, 1);
    ExitProcess(42);
}
