/*
 * comctl32 の FlatSB_GetScrollInfo・SetScrollPos・GetScrollRange・SetScrollRange・ShowScrollBar・EnableScrollBar・GetScrollProp を
 * 問うゲストの本体。InitializeFlatSB を呼ばない隠れた窓と、呼んだ隠れた窓で、答えと最後のエラーと様式を書く。
 */
#include "out.h"
#include "user.h"

typedef struct {
    UINT size;
    UINT mask;
    int min;
    int max;
    UINT page;
    int pos;
    int track;
} SCROLLINFO;

IMPORT BOOL WINAPI InitializeFlatSB(HWND hwnd);
IMPORT BOOL WINAPI FlatSB_GetScrollInfo(HWND hwnd, int bar, SCROLLINFO *info);
IMPORT int WINAPI FlatSB_SetScrollPos(HWND hwnd, int bar, int pos, BOOL redraw);
IMPORT BOOL WINAPI FlatSB_GetScrollRange(HWND hwnd, int bar, int *min, int *max);
IMPORT int WINAPI FlatSB_SetScrollRange(HWND hwnd, int bar, int min, int max, BOOL redraw);
IMPORT BOOL WINAPI FlatSB_ShowScrollBar(HWND hwnd, int bar, BOOL show);
IMPORT BOOL WINAPI FlatSB_EnableScrollBar(HWND hwnd, int bar, UINT arrows);
IMPORT BOOL WINAPI FlatSB_GetScrollProp(HWND hwnd, int index, int *value);

IMPORT int WINAPI FlatSB_GetScrollPos(HWND hwnd, int bar);
IMPORT BOOL WINAPI GetScrollInfo(HWND hwnd, int bar, SCROLLINFO *info);
IMPORT BOOL WINAPI FlatSB_SetScrollProp(HWND hwnd, int index, int value, BOOL redraw);
IMPORT int WINAPI SetScrollPos(HWND hwnd, int bar, int pos, BOOL redraw);

#define MARK 1234u
#define GWL_STYLE (-16)

static void value(const char *name, DWORD v) {
    put(" ");
    put(name);
    put("=");
    put_hex(v);
}

static void answered(const char *name, DWORD v) {
    DWORD error = GetLastError();
    put(name);
    value("answer", v);
    if (error != MARK) {
        value("error", error);
    }
    put("\r\n");
    SetLastError(MARK);
}

static void style(HWND window) {
    put("  style");
    value("", (DWORD)GetWindowLongA(window, GWL_STYLE));
    put("\r\n");
}

static void info(HWND window, int bar, UINT mask) {
    SCROLLINFO at;
    DWORD *words = (DWORD *)&at;
    DWORD i;
    for (i = 0; i < sizeof at / 4; i++) {
        words[i] = 0xEEEEEEEEu;
    }
    at.size = sizeof at;
    at.mask = mask;
    SetLastError(MARK);
    answered("  info", (DWORD)FlatSB_GetScrollInfo(window, bar, &at));
    put("   ");
    for (i = 0; i < sizeof at / 4; i++) {
        value("", words[i]);
    }
    put("\r\n");
}

static void range(HWND window, int bar) {
    int min = 0x11111111;
    int max = 0x22222222;
    SetLastError(MARK);
    answered("  range", (DWORD)FlatSB_GetScrollRange(window, bar, &min, &max));
    put("   ");
    value("min", (DWORD)min);
    value("max", (DWORD)max);
    put("\r\n");
}

static DWORD sizings;

/* user32 から見える位置と、FlatSB の位置と、直前の呼び出しで来た WM_NCCALCSIZE の数。 */
static void seen(HWND window, int bar) {
    SCROLLINFO at;
    DWORD *words = (DWORD *)&at;
    DWORD i;
    DWORD count = sizings;
    for (i = 0; i < sizeof at / 4; i++) {
        words[i] = 0xEEEEEEEEu;
    }
    at.size = sizeof at;
    at.mask = 0x17;
    SetLastError(MARK);
    answered("  user.info", (DWORD)GetScrollInfo(window, bar, &at));
    put("   ");
    value("min", (DWORD)at.min);
    value("max", (DWORD)at.max);
    value("page", at.page);
    value("pos", (DWORD)at.pos);
    value("sizings", count);
    put("\r\n");
    SetLastError(MARK);
    answered("  flat.pos", (DWORD)FlatSB_GetScrollPos(window, bar));
    sizings = 0;
}

static void calls(HWND window, int bar) {
    {
        put("bar");
        value("", (DWORD)bar);
        put("\r\n");
        info(window, bar, 0x17);
        range(window, bar);
        seen(window, bar);
        SetLastError(MARK);
        answered("  pos.empty", (DWORD)FlatSB_SetScrollPos(window, bar, 5, FALSE));
        style(window);
        SetLastError(MARK);
        answered("  range.set", (DWORD)FlatSB_SetScrollRange(window, bar, 10, 100, FALSE));
        style(window);
        seen(window, bar);
        range(window, bar);
        SetLastError(MARK);
        answered("  pos.set", (DWORD)FlatSB_SetScrollPos(window, bar, 50, FALSE));
        seen(window, bar);
        SetLastError(MARK);
        answered("  pos.past", (DWORD)FlatSB_SetScrollPos(window, bar, 200, FALSE));
        seen(window, bar);
        info(window, bar, 0x17);
        info(window, bar, 0x4);
        SetLastError(MARK);
        answered("  hide", (DWORD)FlatSB_ShowScrollBar(window, bar, FALSE));
        style(window);
        seen(window, bar);
        SetLastError(MARK);
        answered("  show", (DWORD)FlatSB_ShowScrollBar(window, bar, TRUE));
        style(window);
        seen(window, bar);
        SetLastError(MARK);
        answered("  disable", (DWORD)FlatSB_EnableScrollBar(window, bar, 3));
        SetLastError(MARK);
        answered("  disable.again", (DWORD)FlatSB_EnableScrollBar(window, bar, 3));
        SetLastError(MARK);
        answered("  enable", (DWORD)FlatSB_EnableScrollBar(window, bar, 0));
        seen(window, bar);
        SetLastError(MARK);
        answered("  user.set", (DWORD)SetScrollPos(window, bar, 20, FALSE));
        seen(window, bar);
        info(window, bar, 0x17);
    }
}

static void props(HWND window) {
    static const int PROPS[13] = {0x1, 0x2, 0x4, 0x8, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200, 0x800, 0x1000, 0x2000};
    static const int SET[4] = {0x40, 0x80, 0x100, 0x200};
    static const int SETTINGS[4] = {0x00112233, 0x00445566, 1, 0};
    int i;
    for (i = 0; i < 13; i++) {
        int got = 0x33333333;
        put("prop");
        value("", (DWORD)PROPS[i]);
        SetLastError(MARK);
        put("\r\n");
        answered("  get", (DWORD)FlatSB_GetScrollProp(window, PROPS[i], &got));
        put("   ");
        value("value", (DWORD)got);
        put("\r\n");
    }
    for (i = 0; i < 4; i++) {
        int got = 0x33333333;
        put("set.prop");
        value("", (DWORD)SET[i]);
        put("\r\n");
        SetLastError(MARK);
        answered("  set", (DWORD)FlatSB_SetScrollProp(window, SET[i], SETTINGS[i], FALSE));
        SetLastError(MARK);
        answered("  get", (DWORD)FlatSB_GetScrollProp(window, SET[i], &got));
        put("   ");
        value("value", (DWORD)got);
        value("sizings", sizings);
        put("\r\n");
        sizings = 0;
    }
}

static LRESULT CALLBACK form_proc(HWND window, UINT message, WPARAM wparam, LPARAM lparam) {
    if (message == 0x0083u) {
        sizings++;
    }
    return DefWindowProcA(window, message, wparam, lparam);
}

static HWND made(HINSTANCE self) {
    return CreateWindowExA(0, "SakeFlatInfo", "form", 0x00CF0000u, 10, 10, 200, 150, NULL, NULL, self, NULL);
}

static void run(const char *name, int flat_calls) {
    HINSTANCE self = GetModuleHandleA(NULL);
    HWND window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(name);
    put(": start\r\n");
    {
        WNDCLASSA wc = {0, form_proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeFlatInfo"};
        wc.instance = self;
        RegisterClassA(&wc);
    }
    window = made(self);
    line("plain", window != NULL);
    calls(window, 0);
    window = made(self);
    calls(window, 1);
    props(window);
    window = made(self);
    line("flat", window != NULL);
    SetLastError(MARK);
    answered("init", (DWORD)InitializeFlatSB(window));
    if (flat_calls) {
        calls(window, 0);
        window = made(self);
        answered("init", (DWORD)InitializeFlatSB(window));
        calls(window, 1);
    }
    props(window);
    SetLastError(MARK);
    answered("null.pos", (DWORD)FlatSB_SetScrollPos(NULL, 0, 1, FALSE));
    info(NULL, 0, 0x17);
    put(name);
    put(": end\r\n");
}
