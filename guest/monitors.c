/*
 * 画面 (モニター) の縦断シナリオ (user32 の EnumDisplayMonitors・GetMonitorInfoA・MonitorFromPoint・MonitorFromRect・
 * MonitorFromWindow)。吉里吉里2 (Delphi の MultiMon) は GetProcAddress でこれらを取り、Screen.Monitors を数える。
 *
 * - EnumDisplayMonitors: DC も範囲も無し、呼び返しが FALSE を返す、範囲が画面の中・外・跨ぐ、GetDC(NULL) の DC、
 *   窓の DC (窓の位置からの相対の座標か)。呼び返しの度に、画面、DC、矩形、データを書く。
 * - GetMonitorInfoA: cbSize 40 (MONITORINFO)・72 (MONITORINFOEXA)・0・44・39、偽の画面、NULL。
 * - MonitorFromPoint・MonitorFromRect・MonitorFromWindow: 画面の中・外・境界、旗 0 (NULL)・1 (主)・2 (近い)・3。
 *
 * 画面の値は最初の EnumDisplayMonitors の画面と同じかで書き、その値そのものも一度書く。各行の前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"

typedef void *HMONITOR;
typedef void *HDC;
typedef BOOL(CALLBACK *MONITORENUMPROC)(HMONITOR, HDC, RECT *, LPARAM);

IMPORT BOOL WINAPI EnumDisplayMonitors(HDC dc, const RECT *clip, MONITORENUMPROC proc, LPARAM data);
IMPORT BOOL WINAPI GetMonitorInfoA(HMONITOR monitor, void *info);
IMPORT HMONITOR WINAPI MonitorFromPoint(POINT point, DWORD flags);
IMPORT HMONITOR WINAPI MonitorFromRect(const RECT *rect, DWORD flags);
IMPORT HMONITOR WINAPI MonitorFromWindow(HWND hwnd, DWORD flags);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);

#define MARK 1234u
#define WS_POPUP 0x80000000u

static HMONITOR primary;
static BOOL answer_with;
#define WS_VISIBLE 0x10000000u
static int calls;
static HDC expected_dc;

static void mark(void) {
    SetLastError(MARK);
}

static void monitor_value(const char *name, HMONITOR monitor) {
    put(name);
    if (monitor == NULL) {
        put("=null\r\n");
    } else if (monitor == primary) {
        put("=primary\r\n");
    } else {
        put("=other ");
        put_hex((DWORD)monitor);
        put("\r\n");
    }
}

static void rect_value(const char *name, const RECT *rect) {
    put(name);
    put("=");
    put_hex((DWORD)rect->left);
    put(" ");
    put_hex((DWORD)rect->top);
    put(" ");
    put_hex((DWORD)rect->right);
    put(" ");
    put_hex((DWORD)rect->bottom);
    put("\r\n");
}

static BOOL CALLBACK each(HMONITOR monitor, HDC dc, RECT *rect, LPARAM data) {
    calls++;
    if (primary == NULL) {
        primary = monitor;
        line("  value", (DWORD)monitor);
    }
    monitor_value("  monitor", monitor);
    if (dc == NULL) {
        put("  dc=null\r\n");
    } else if (dc == expected_dc) {
        put("  dc=given\r\n");
    } else {
        line("  dc.xor", (DWORD)dc ^ (DWORD)expected_dc);
    }
    rect_value("  rect", rect);
    line("  data", (DWORD)data);
    line("  error", GetLastError());
    return answer_with;
}

static void enumerate(const char *name, HDC dc, const RECT *clip, BOOL answer) {
    BOOL got;
    put(name);
    put("\r\n");
    calls = 0;
    answer_with = answer;
    expected_dc = dc;
    mark();
    got = EnumDisplayMonitors(dc, clip, each, 0x55AA);
    line("  answer", (DWORD)got);
    line("  calls", (DWORD)calls);
    line("  error.after", GetLastError());
}

static void info(const char *name, HMONITOR monitor, DWORD size) {
    unsigned char buffer[80];
    int i;
    BOOL got;
    int last = -1;
    for (i = 0; i < 80; i++) {
        buffer[i] = 0xEE;
    }
    buffer[0] = (unsigned char)size;
    buffer[1] = 0;
    buffer[2] = 0;
    buffer[3] = 0;
    mark();
    got = GetMonitorInfoA(monitor, buffer);
    put(name);
    put(" answer=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    for (i = 0; i < 80; i++) {
        if (buffer[i] != 0xEE) {
            last = i;
        }
    }
    for (i = 4; i <= last; i += 4) {
        DWORD word = (DWORD)buffer[i] | ((DWORD)buffer[i + 1] << 8) | ((DWORD)buffer[i + 2] << 16) |
                     ((DWORD)buffer[i + 3] << 24);
        put("  ");
        put_hex((DWORD)i);
        put("=");
        put_hex(word);
        put("\r\n");
    }
}

static void from_point(const char *name, LONG x, LONG y, DWORD flags) {
    POINT point;
    HMONITOR got;
    point.x = x;
    point.y = y;
    mark();
    got = MonitorFromPoint(point, flags);
    monitor_value(name, got);
    line("  error", GetLastError());
}

static void from_rect(const char *name, LONG left, LONG top, LONG right, LONG bottom, DWORD flags) {
    RECT rect;
    HMONITOR got;
    rect.left = left;
    rect.top = top;
    rect.right = right;
    rect.bottom = bottom;
    mark();
    got = MonitorFromRect(&rect, flags);
    monitor_value(name, got);
    line("  error", GetLastError());
}

static void from_window(const char *name, HWND hwnd, DWORD flags) {
    HMONITOR got;
    mark();
    got = MonitorFromWindow(hwnd, flags);
    monitor_value(name, got);
    line("  error", GetLastError());
}

static LRESULT CALLBACK window_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static HWND make_window(const char *title, DWORD style, int x, int y) {
    return CreateWindowExA(0, "monitors", title, WS_POPUP | style, x, y, 200, 100, NULL, NULL, GetModuleHandleA(NULL), NULL);
}

/* 窓の DC での EnumDisplayMonitors (範囲無しと、clip の範囲)。 */
static void window_dc(const char *name, HWND hwnd, const RECT *clip) {
    HDC dc = GetDC(hwnd);
    put(name);
    put(":\r\n");
    enumerate("enum.window_dc", dc, NULL, TRUE);
    enumerate("enum.window_dc.clip", dc, clip, TRUE);
    ReleaseDC(hwnd, dc);
}

void entry(void) {
    WNDCLASSA wc;
    RECT clip;
    HDC screen;
    HWND shown;
    HWND shown_across;
    HWND inside;
    HWND outside;
    HWND across;
    out = GetStdHandle(STD_OUTPUT_HANDLE);

    enumerate("enum.plain", NULL, NULL, TRUE);
    enumerate("enum.stop", NULL, NULL, FALSE);
    clip.left = 10;
    clip.top = 20;
    clip.right = 30;
    clip.bottom = 40;
    enumerate("enum.clip.inside", NULL, &clip, TRUE);
    clip.left = -100;
    clip.top = -100;
    clip.right = -50;
    clip.bottom = -50;
    enumerate("enum.clip.outside", NULL, &clip, TRUE);
    clip.left = -100;
    clip.top = -100;
    clip.right = 50;
    clip.bottom = 60;
    enumerate("enum.clip.across", NULL, &clip, TRUE);
    clip.left = 30;
    clip.top = 30;
    clip.right = 10;
    clip.bottom = 10;
    enumerate("enum.clip.inverted", NULL, &clip, TRUE);

    screen = GetDC(NULL);
    enumerate("enum.screen_dc", screen, NULL, TRUE);
    clip.left = 10;
    clip.top = 20;
    clip.right = 30;
    clip.bottom = 40;
    enumerate("enum.screen_dc.clip", screen, &clip, TRUE);
    ReleaseDC(NULL, screen);

    wc.style = 0;
    wc.proc = window_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "monitors";
    RegisterClassA(&wc);
    inside = make_window("inside", 0, 100, 50);
    outside = make_window("outside", 0, 5000, 5000);
    across = make_window("across", 0, -150, -50);
    shown = make_window("shown", WS_VISIBLE, 100, 50);
    shown_across = make_window("shown_across", WS_VISIBLE, -150, -50);

    window_dc("hidden", inside, &clip);
    window_dc("shown", shown, &clip);
    window_dc("shown_across", shown_across, &clip);
    answer_with = 5;
    put("enum.answer5\r\n");
    calls = 0;
    expected_dc = NULL;
    mark();
    line("  answer", (DWORD)EnumDisplayMonitors(NULL, NULL, each, 0x55AA));

    info("info.40", primary, 40);
    info("info.72", primary, 72);
    info("info.0", primary, 0);
    info("info.39", primary, 39);
    info("info.44", primary, 44);
    info("info.73", primary, 73);
    info("info.fake", (HMONITOR)0x1234, 40);
    info("info.null", NULL, 40);

    from_point("point.origin.0", 0, 0, 0);
    from_point("point.inside.0", 500, 300, 0);
    from_point("point.right_edge.0", 1023, 767, 0);
    from_point("point.past_edge.0", 1024, 768, 0);
    from_point("point.negative.0", -1, -1, 0);
    from_point("point.far.0", 5000, 5000, 0);
    from_point("point.far.1", 5000, 5000, 1);
    from_point("point.far.2", 5000, 5000, 2);
    from_point("point.far.3", 5000, 5000, 3);
    from_point("point.inside.4", 500, 300, 4);

    from_rect("rect.inside.0", 10, 10, 20, 20, 0);
    from_rect("rect.across.0", -100, -100, 50, 50, 0);
    from_rect("rect.outside.0", -100, -100, -50, -50, 0);
    from_rect("rect.outside.1", -100, -100, -50, -50, 1);
    from_rect("rect.outside.2", -100, -100, -50, -50, 2);
    from_rect("rect.empty_inside.0", 10, 10, 10, 10, 0);
    from_rect("rect.empty_outside.0", -10, -10, -10, -10, 0);
    from_rect("rect.inverted.0", 30, 30, 10, 10, 0);
    from_rect("rect.edge.0", 1024, 768, 1100, 800, 0);
    from_rect("rect.inverted_far.0", 2000, 2000, 10, 10, 0);
    from_rect("rect.inverted_negative.0", 10, 10, -5, -5, 0);
    from_rect("rect.flat_left.0", -5, 10, 10, 10, 0);
    from_rect("rect.flat_top.0", 10, -5, 10, 10, 0);
    from_rect("rect.inverted_x.0", 30, -20, 10, 10, 0);
    from_rect("rect.huge.0", -100000, -100000, 100000, 100000, 0);

    from_window("window.inside.0", inside, 0);
    from_window("window.outside.0", outside, 0);
    from_window("window.outside.1", outside, 1);
    from_window("window.outside.2", outside, 2);
    from_window("window.across.0", across, 0);
    from_window("window.null.0", NULL, 0);
    from_window("window.null.1", NULL, 1);
    from_window("window.null.2", NULL, 2);
    from_window("window.fake.0", (HWND)0x1234, 0);
    from_window("window.fake.2", (HWND)0x1234, 2);

    DestroyWindow(inside);
    DestroyWindow(outside);
    DestroyWindow(across);
    DestroyWindow(shown);
    DestroyWindow(shown_across);
    from_window("window.destroyed.2", inside, 2);
    ExitProcess(42);
}
