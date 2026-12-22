/*
 * 見えるウィンドウの枠を変える SetWindowPos の縦断シナリオ (user32 の SetWindowPos)。体験版 113f は題名の画面を描いた後で、活性の
 * 見えるウィンドウに SetWindowPos(HWND_NOTOPMOST と HWND_TOP、0, 0, 0, 0, 0x233) を呼ぶ。
 *
 * クラスは CS_VREDRAW | CS_HREDRAW と黒いブラシ、様式は 0x02CF0000。画面からはみ出すウィンドウと、画面に収まるウィンドウで、
 * 更新の領域が無いとき・ありのとき (消去を求めない・求める) に呼ぶ。WM_NCPAINT の領域は一つ一つの矩形、WM_ERASEBKGND の DC は
 * クリップの矩形を書き、呼ぶ前に白く塗ったクライアントの画素が残るかを GetPixel で見る。
 */
#include "gdi.h"
#include "winlog.h"

IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI SetCursorPos(int x, int y);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT DWORD WINAPI GetRegionData(HANDLE region, DWORD size, void *data);
IMPORT int WINAPI GetClipBox(HDC dc, RECT *box);

#define WS_TRIAL 0x02CF0000u
#define CS_REDRAW 3u
#define SWP_REFRAME 0x33u
#define SWP_REFRAME_KEEP_OWNER 0x233u
#define SW_SHOW 5
#define WHITE_BRUSH 0
#define BLACK_BRUSH 4

static HWND window;

/* 領域の矩形の並び (RGNDATA の見出しは 32 バイト)。 */
static void put_region(HANDLE region) {
    static DWORD data[8 + 4 * 32];
    DWORD i;
    DWORD size = GetRegionData(region, sizeof data, data);
    put_value(" region_bytes", size);
    for (i = 0; size != 0 && i < data[2]; i++) {
        put_rect(" area", (const RECT *)(data + 8 + 4 * i));
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    name_first(hwnd);
    if (unlogged(msg, lparam)) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    enter(hwnd, msg, wparam, lparam);
    if (msg == WM_NCPAINT && wparam != 1) {
        indent();
        put("frame");
        put_region((HANDLE)wparam);
        put("\r\n");
    }
    if (msg == WM_ERASEBKGND) {
        RECT box = {0, 0, 0, 0};
        indent();
        put_value("clip", (DWORD)GetClipBox((HDC)wparam, &box));
        put_rect(" box", &box);
        put("\r\n");
    }
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    leave(hwnd, msg, lparam, result);
    return result;
}

static void fill_white(void) {
    RECT all;
    HDC dc = GetDC(window);
    GetClientRect(window, &all);
    FillRect(dc, &all, GetStockObject(WHITE_BRUSH));
    ReleaseDC(window, dc);
}

/* 隠れたウィンドウの Z 順: SWP_NOOWNERZORDER つきの HWND_TOP を続けて呼び、間に他の Z 順の変わる呼び出しを挟む。 */
static void put_order(const char *name, HWND target, HWND after, UINT flags) {
    call_begin(name);
    call_end(name, (DWORD)SetWindowPos(target, after, 0, 0, 0, 0, flags));
}

static void order(HINSTANCE module) {
    HWND first;
    HWND second;
    put("order\r\n");
    name_next(0, "first");
    first = CreateWindowExA(0, "SakeReframeShown", "first", WS_TRIAL, 40, 30, 640, 480, NULL, NULL, module, NULL);
    logging = 1;
    put_order("first.frame", first, NULL, SWP_REFRAME);
    put_order("first.top", first, NULL, SWP_REFRAME_KEEP_OWNER);
    put_order("first.top.again", first, NULL, SWP_REFRAME_KEEP_OWNER);
    put_order("first.notopmost", first, (HWND)-2, SWP_REFRAME_KEEP_OWNER);
    put_order("first.top.kept", first, NULL, SWP_REFRAME_KEEP_OWNER);
    put_order("first.frame.again", first, NULL, SWP_REFRAME);
    put_order("first.top.framed", first, NULL, SWP_REFRAME_KEEP_OWNER);
    logging = 0;
    name_next(1, "second");
    second = CreateWindowExA(0, "SakeReframeShown", "second", WS_TRIAL, 40, 30, 640, 480, NULL, NULL, module, NULL);
    logging = 1;
    put_order("first.top.under", first, NULL, SWP_REFRAME_KEEP_OWNER);
    put_order("second.top", second, NULL, SWP_REFRAME_KEEP_OWNER);
    put_order("second.top.again", second, NULL, SWP_REFRAME_KEEP_OWNER);
    put_order("first.top.back", first, NULL, SWP_REFRAME_KEEP_OWNER);
    put_order("second.frame", second, NULL, SWP_REFRAME);
    put_order("second.top.framed", second, NULL, SWP_REFRAME_KEEP_OWNER);
    put_order("second.frame.again", second, NULL, SWP_REFRAME);
    put_order("first.frame.under", first, NULL, SWP_REFRAME);
    put_order("second.frame.under", second, NULL, SWP_REFRAME);
    put_order("first.top.last", first, NULL, SWP_REFRAME_KEEP_OWNER);
    logging = 0;
    DestroyWindow(second);
    logging = 1;
    put_order("first.top.alone", first, NULL, SWP_REFRAME_KEEP_OWNER);
    ShowWindow(first, SW_SHOW);
    drain();
    put_order("shown.top", first, NULL, SWP_REFRAME_KEEP_OWNER);
    put_order("shown.top.again", first, NULL, SWP_REFRAME_KEEP_OWNER);
    drain();
    logging = 0;
    put_value("destroy", (DWORD)DestroyWindow(first));
    put("\r\n");
    drain();
    watch(0, NULL, "");
    watch(1, NULL, "");
}

/* 画面の中の三つの点: 更新の領域のすぐ左上・中・離れた所。 */
static void pixels(const char *name) {
    HDC dc = GetDC(window);
    put(name);
    put_value(" edge", GetPixel(dc, 449, 199));
    put_value(" inside", GetPixel(dc, 460, 210));
    put_value(" outside", GetPixel(dc, 460, 300));
    put("\r\n");
    ReleaseDC(window, dc);
}

static void place(const char *name, HWND after) {
    call_begin(name);
    call_end(name, (DWORD)SetWindowPos(window, after, 0, 0, 0, 0, SWP_REFRAME_KEEP_OWNER));
    pixels(name);
}

static void scene(HINSTANCE module, const char *name, int left, int top, int width, int height) {
    static const RECT part = {450, 200, 480, 230};
    put(name);
    put("\r\n");
    name_next(0, "window");
    window = CreateWindowExA(0, "SakeReframeShown", "SakeReframeShown", WS_TRIAL, left, top, width, height, NULL, NULL, module, NULL);
    ShowWindow(window, SW_SHOW);
    drain();
    logging = 1;
    fill_white();
    place("clean.notopmost", (HWND)-2);
    place("clean.top", NULL);
    drain();
    fill_white();
    InvalidateRect(window, &part, FALSE);
    place("kept.notopmost", (HWND)-2);
    drain();
    pixels("kept.drained");
    fill_white();
    InvalidateRect(window, &part, TRUE);
    place("erased.top", NULL);
    drain();
    pixels("erased.drained");
    logging = 0;
    put_value("destroy", (DWORD)DestroyWindow(window));
    put("\r\n");
    drain();
    watch(0, NULL, "");
}

void entry(void) {
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("reframeshown: start\r\n");
    /* ウィンドウの外に置いて、マウスのメッセージを来させない。 */
    SetCursorPos(1000, 700);
    on_screen = 1;
    hide_errors = 1;
    wc.style = CS_REDRAW;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = LoadIconA(NULL, (LPCSTR)32512);
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = GetStockObject(BLACK_BRUSH);
    wc.menu_name = NULL;
    wc.class_name = "SakeReframeShown";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    scene(wc.instance, "outside", -448, -180, 1040, 615);
    scene(wc.instance, "inside", 40, 30, 640, 480);
    order(wc.instance);
    put("reframeshown: end\r\n");
    ExitProcess(42);
}
