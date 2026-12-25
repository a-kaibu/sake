/*
 * 見えて前面の題名の欄のあるフォームを動かし、大きさを変えたときの、枠の描き直しの領域 (WM_NCPAINT の wParam) と更新の領域
 * (BeginPaint の rcPaint)、WindowFromPoint が送る WM_NCHITTEST の縦断シナリオ。体験版 b502b06fe9f1 (QLIE、Delphi の Forms) は、見せた
 * フォームの大きさを SetWindowPos (0x14・0x16) で変えて位置を決める。
 *
 * アプリのウィンドウとフォームの作り方は guest/qlieform.c と同じ。
 */
#include "winlog.h"
#include "paint.h"

IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT HWND WINAPI WindowFromPoint(POINT point);
IMPORT int WINAPI GetRgnBox(HANDLE region, RECT *box);
IMPORT DWORD WINAPI GetRegionData(HANDLE region, DWORD size, void *data);
IMPORT int WINAPI GetClipBox(HANDLE dc, RECT *box);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);

static void dump(const char *name, HANDLE region) {
    static DWORD data[8 + 4 * 32];
    DWORD i;
    data[2] = 0;
    GetRegionData(region, sizeof data, data);
    indent();
    put(name);
    put_value(" count", data[2]);
    for (i = 0; i < data[2] && i < 32; i++) {
        put_rect(" r", (const RECT *)(const void *)(data + 8 + 4 * i));
    }
    put("\r\n");
}


#ifdef SYSTEM_REGION
/* DC の描ける範囲の全体 (画面の座標。測るときだけ書く)。 */
IMPORT int WINAPI GetRandomRgn(HANDLE dc, HANDLE region, int kind);
IMPORT HANDLE WINAPI CreateRectRgn(int left, int top, int right, int bottom);

static void system_region(const char *name, HANDLE dc) {
    HANDLE region = CreateRectRgn(0, 0, 0, 0);
    put("# ");
    GetRandomRgn(dc, region, 4);
    dump(name, region);
}
#endif

static HWND app;
static HWND form;
static int asking;
static LRESULT answer_hit;

static LRESULT CALLBACK form_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x0084u && asking) {
        LRESULT hit = answer_hit != 0 ? answer_hit : DefWindowProcA(hwnd, msg, wparam, lparam);
        put_window(" [hittest", hwnd);
        put_value(" wparam", wparam);
        put_value(" lparam", (DWORD)lparam);
        put_value(" hit", (DWORD)hit);
        put("]");
        return hit;
    }
    if (msg == WM_NCPAINT && wparam != 1) {
        RECT box;
        int kind = GetRgnBox((HANDLE)wparam, &box);
        indent();
        put_value("frame region", (DWORD)kind);
        put_rect(" box", &box);
        put("\r\n");
        dump("frame", (HANDLE)wparam);
    }
    if (msg == WM_ERASEBKGND) {
        RECT box;
        int kind = GetClipBox((HANDLE)wparam, &box);
        indent();
        put_value("erase clip", (DWORD)kind);
        put_rect(" box", &box);
        put("\r\n");
#ifdef SYSTEM_REGION
        system_region("erase", (HANDLE)wparam);
#endif
    }
    if (msg == WM_PAINT) {
        PAINTSTRUCT paint;
        BeginPaint(hwnd, &paint);
        indent();
        put_rect("paint", &paint.paint);
        put_value(" erase", (DWORD)paint.erase);
        put("\r\n");
#ifdef SYSTEM_REGION
        system_region("paint", paint.hdc);
#endif
        EndPaint(hwnd, &paint);
        return 0;
    }
    return naming_proc(hwnd, msg, wparam, lparam);
}

static void from(const char *name, int x, int y, LRESULT hit) {
    POINT point;
    HWND answer;
    point.x = x;
    point.y = y;
    answer_hit = hit;
    asking = 1;
    put(name);
    answer = WindowFromPoint(point);
    asking = 0;
    put_window(" window", answer);
    put("\r\n");
}

static void place(const char *name, int x, int y, int cx, int cy, UINT flags) {
    call_begin(name);
    call_end(name, (DWORD)SetWindowPos(form, NULL, x, y, cx, cy, flags));
    drain();
}

void entry(void) {
    WNDCLASSA wc = {0, naming_proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeApp"};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("formmove: start\r\n");
    wc.instance = GetModuleHandleA(NULL);
    RegisterClassA(&wc);
    wc.proc = form_proc;
    wc.style = 8;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.class_name = "SakeForm";
    RegisterClassA(&wc);
    app = CreateWindowExA(0, "SakeApp", "app", 0x84CA0000u, 0x200, 0x180, 0, 0, NULL, NULL, wc.instance, NULL);
    watch(0, app, "app");
    /* 点の下のウィンドウを他のプロセスのウィンドウに左右されずに測るため、フォームは最前面 (WS_EX_TOPMOST) に置く。 */
    form = CreateWindowExA(0x10008u, "SakeForm", "form", 0x06CA0000u, 0x60, 0x60, 0x140, 0xF0, app, NULL, wc.instance, NULL);
    watch(1, form, "form");
    SetWindowPos(app, NULL, 0, 0, 0, 0, 0x57);
    SetWindowPos(form, NULL, 0x90, 0x80, 0x140, 0xF0, 0x14);
    from("from.hidden", 0x100, 0x100, 0);
    hide_errors = 1;
    put_value("show", (DWORD)ShowWindow(form, 1));
    put("\r\n");
    on_screen = 1;
    logging = 1;
    drain();
    from("from.client", 0x100, 0x100, 0);
    from("from.caption", 0x100, 0x88, 0);
    from("from.corner", 0x90, 0x80, 0);
    from("from.last", 0x90 + 0x13F, 0x80 + 0xEF, 0);
    from("from.right", 0x90 + 0x140, 0x100, 0);
    from("from.transparent", 0x100, 0x100, -1);
    from("from.nowhere", 0x100, 0x100, 0x100);

    place("wide", 0x90, 0x80, 0x180, 0xF0, 0x14);
    place("tall", 0x90, 0x80, 0x180, 0x120, 0x14);
    place("grow", 0x90, 0x80, 0x1A0, 0x140, 0x14);
    place("shrink", 0x90, 0x80, 0x160, 0x100, 0x14);
    place("mixed", 0x90, 0x80, 0x180, 0xF0, 0x14);
    place("move", 0xB0, 0x90, 0x180, 0xF0, 0x14);
    place("move.back", 0x90, 0x80, 0x180, 0xF0, 0x14);
    place("move.grow", 0x80, 0x70, 0x1A0, 0x110, 0x14);
    place("same", 0x80, 0x70, 0x1A0, 0x110, 0x14);
    place("size", 0, 0, 0x1C0, 0x120, 0x16);
    place("size.same", 0, 0, 0x1C0, 0x120, 0x16);
    {
        static const RECT part = {10, 20, 60, 50};
        static const RECT edge = {0x150, 0x20, 0x1A0, 0x60};
        InvalidateRect(form, &part, TRUE);
        place("pending.move", 0x90, 0x80, 0x1C0, 0x120, 0x14);
        InvalidateRect(form, &part, FALSE);
        place("pending.keep.move", 0x80, 0x70, 0x1C0, 0x120, 0x14);
        InvalidateRect(form, &part, TRUE);
        place("pending.grow", 0x80, 0x70, 0x1D0, 0x130, 0x14);
        InvalidateRect(form, &part, FALSE);
        place("pending.keep.grow", 0x80, 0x70, 0x1E0, 0x140, 0x14);
        InvalidateRect(form, &edge, TRUE);
        place("pending.cut", 0x80, 0x70, 0x180, 0x140, 0x14);
        InvalidateRect(form, &part, TRUE);
        place("pending.same", 0x80, 0x70, 0x180, 0x140, 0x14);
        call_begin("two");
        SetWindowPos(form, NULL, 0x80, 0x70, 0x1C0, 0x140, 0x14);
        SetWindowPos(form, NULL, 0x80, 0x70, 0x1C0, 0x160, 0x14);
        SetWindowPos(form, NULL, 0x60, 0x60, 0x1C0, 0x160, 0x14);
        SetWindowPos(form, NULL, 0x60, 0x60, 0x180, 0x100, 0x14);
        call_end("two", 1);
        drain();
    }
    put_family("form", form);
    put("formmove: exit\r\n");
    ExitProcess(42);
}
