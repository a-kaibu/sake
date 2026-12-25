/*
 * スクロールバーを出し入れする ShowScrollBar と、使えなくする EnableScrollBar の答えと最後のエラーと、
 * 範囲の覚えと様式の変化と、届くメッセージ。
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
IMPORT BOOL WINAPI ShowScrollBar(HWND hwnd, int bar, BOOL show);
IMPORT BOOL WINAPI EnableScrollBar(HWND hwnd, UINT bar, UINT arrows);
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

static void show(HWND hwnd, int bar, BOOL on) {
    number("show bar=", (DWORD)bar);
    number(" on=", (DWORD)on);
    put("\r\n");
    SetLastError(1234);
    said("result", (DWORD)ShowScrollBar(hwnd, bar, on));
}

static void enable(HWND hwnd, int bar, UINT arrows) {
    number("enable bar=", (DWORD)bar);
    number(" arrows=", arrows);
    put("\r\n");
    SetLastError(1234);
    said("result", (DWORD)EnableScrollBar(hwnd, (UINT)bar, arrows));
}

static void set_range(HWND hwnd, int bar, int min, int max) {
    put("set range");
    number(" min=", (DWORD)min);
    number(" max=", (DWORD)max);
    put("\r\n");
    SetLastError(1234);
    said("result", (DWORD)SetScrollRange(hwnd, bar, min, max, FALSE));
}

static void case_of(const char *name) {
    put("-- ");
    put(name);
    put("\r\n");
}

#define OPS 8
#define ALL_OPS 11
#define RANDOM 300
#define LENGTH 9

/* ShowScrollBar か EnableScrollBar を呼んだ窓 */
static int toggled;

/* 1 つの操作をして、答えと最後のエラー (k は置いたまま、z は 0) と、後の縦の様式を書く */
static void act(HWND hwnd, int op) {
    DWORD got = 0, error;
    char name[2];
    name[0] = "SHRZEAPITBC"[op];
    name[1] = 0;
    if (op == 6 && toggled && !((DWORD)GetWindowLongA(hwnd, -16) & WS_VSCROLL)) {
        put(" -----"); /* 隠れたバーへの SetScrollPos の後の出し入れは、ここでは比べない */
        return;
    }
    if (op == 0 || op == 1 || op == 4 || op == 5 || op == 9) {
        toggled = 1;
    }
    SetLastError(1234);
    switch (op) {
    case 0: got = (DWORD)ShowScrollBar(hwnd, 1, TRUE); break;
    case 1: got = (DWORD)ShowScrollBar(hwnd, 1, FALSE); break;
    case 2: got = (DWORD)SetScrollRange(hwnd, 1, 0, 50, FALSE); break;
    case 3: got = (DWORD)SetScrollRange(hwnd, 1, 0, 0, FALSE); break;
    case 4: got = (DWORD)EnableScrollBar(hwnd, 1, 3); break;
    case 5: got = (DWORD)EnableScrollBar(hwnd, 1, 0); break;
    case 6: got = (DWORD)SetScrollPos(hwnd, 1, 3, FALSE); break;
    case 8: got = (DWORD)SetScrollRange(hwnd, 1, 0, 30, FALSE); break;
    case 9: got = (DWORD)ShowScrollBar(hwnd, 3, TRUE); break;
    case 10: got = (DWORD)SetScrollRange(hwnd, 0, 0, 50, FALSE); break;
    case 7:
    default: {
        INFO info;
        info.size = sizeof info;
        info.mask = 0x17;
        info.min = 0;
        info.max = 40;
        info.page = 4;
        info.pos = 7;
        info.track = 0;
        got = (DWORD)SetScrollInfo(hwnd, 1, &info, TRUE);
        break;
    }
    }
    error = GetLastError();
    put(" ");
    put(name);
    put(got == 0 ? "0" : got == 1 ? "1" : "+");
    put(error == 1234 ? "k" : error == 0 ? "z" : error == 1447 ? "n" : "?");
    put(((DWORD)GetWindowLongA(hwnd, -16) & WS_VSCROLL) ? "v" : "-");
    put(((DWORD)GetWindowLongA(hwnd, -16) & WS_HSCROLL) ? "h" : "-");
}

static HWND made(void) {
    return CreateWindowExA(0, "SakeScrollClass", "", 0x00CF0000u, 100, 100, 200, 120, NULL, NULL, GetModuleHandleA(NULL), NULL);
}

void entry(void) {
    WNDCLASSA wc;
    HWND hwnd;
    DWORD random = 1;
    int a, b, c;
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

    state(made(), 0); /* 初めの呼び出しの最後のエラーはプロセスの用意のもの */
    act(made(), 0); /* ShowScrollBar の初めの呼び出しも同じ */
    put("\r\n");
    case_of("show without data");
    hwnd = made();
    listening = 1;
    show(hwnd, 1, TRUE);
    state(hwnd, 1);
    state(hwnd, 0);
    show(hwnd, 1, TRUE);
    show(hwnd, 1, FALSE);
    state(hwnd, 1);
    show(hwnd, 1, FALSE);
    show(hwnd, 3, TRUE);
    state(hwnd, 0);
    show(hwnd, 3, FALSE);
    show(hwnd, 0, TRUE);
    show(hwnd, 0, FALSE);
    listening = 0;
    case_of("show with a range");
    hwnd = made();
    listening = 1;
    set_range(hwnd, 1, 0, 50);
    show(hwnd, 1, FALSE);
    state(hwnd, 1);
    show(hwnd, 1, TRUE);
    state(hwnd, 1);
    set_range(hwnd, 1, 0, 0);
    show(hwnd, 1, TRUE);
    state(hwnd, 1);
    set_range(hwnd, 1, 0, 0);
    state(hwnd, 1);
    listening = 0;
    case_of("hide without data");
    hwnd = made();
    show(hwnd, 1, FALSE);
    state(hwnd, 1);
    case_of("enable");
    hwnd = made();
    listening = 1;
    enable(hwnd, 1, 3);
    state(hwnd, 1);
    enable(hwnd, 1, 3);
    enable(hwnd, 1, 0);
    enable(hwnd, 1, 0);
    state(hwnd, 1);
    set_range(hwnd, 1, 0, 50);
    enable(hwnd, 1, 1);
    enable(hwnd, 3, 3);
    enable(hwnd, 3, 0);
    listening = 0;
    case_of("bad arguments");
    hwnd = made();
    show(hwnd, 5, TRUE);
    show(NULL, 1, TRUE);
    enable(hwnd, 5, 3);
    enable(NULL, 1, 3);
    case_of("every three calls");
    for (a = 0; a < OPS; a++) {
        for (b = 0; b < OPS; b++) {
            for (c = 0; c < OPS; c++) {
                hwnd = made();
                toggled = 0;
                act(hwnd, a);
                act(hwnd, b);
                act(hwnd, c);
                put("\r\n");
                DestroyWindow(hwnd);
            }
        }
    }
    case_of("longer random calls");
    for (a = 0; a < RANDOM; a++) {
        hwnd = made();
        toggled = 0;
        for (b = 0; b < LENGTH; b++) {
            random = random * 1103515245u + 12345u;
            act(hwnd, (int)((random >> 16) % ALL_OPS));
        }
        put("\r\n");
        DestroyWindow(hwnd);
    }
    ExitProcess(42);
}
