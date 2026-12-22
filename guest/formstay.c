/*
 * 見える VCL のフォーム (体験版 9ecf) のメニューの行・大きさ・点の下のウィンドウの縦断シナリオ (user32 の SetMenu・DrawMenuBar・
 * InsertMenuItemA・RemoveMenu・SetWindowPos・WindowFromPoint・EnableWindow と gdi32 の GetWindowOrgEx)。
 *
 * 見えるが大きさの無い持ち主の、メニューとクライアントいっぱいの子を持つ見えるフォームのメニューの行を替え、WM_NCPAINT の領域と
 * 描き直しの範囲を見る。点の下のウィンドウを他のプロセスのウィンドウに左右されずに測るため、フォームは最前面 (WS_EX_TOPMOST) に置く。
 */
#include "formstay.h"

static void resize(const char *name, HWND hwnd, UINT flags) {
    RECT rect;
    GetWindowRect(hwnd, &rect);
    call_begin(name);
    done(name, (DWORD)SetWindowPos(hwnd, NULL, 0, 0, rect.right - rect.left, rect.bottom - rect.top, flags), hwnd);
}

/* フォームのクライアントの左上から測った点の下のウィンドウ。 */
static void from_point(const char *name, int x, int y) {
    POINT point = {0, 0};
    ClientToScreen(form, &point);
    point.x += x;
    point.y += y;
    call_begin(name);
    call_end(name, 0);
    put_window("  window", WindowFromPoint(point));
    put_value(" error", GetLastError());
    put("\r\n");
}

/* フォームの左上から測った点の列 (進み dx・dy) の下のウィンドウと、WM_NCHITTEST の届いた数の、同じ続きの長さ。 */
static void scan(const char *name, int x, int y, int dx, int dy, int count) {
    RECT window;
    HWND last = NULL;
    int last_hits = -1;
    int run = 0;
    int i;
    GetWindowRect(form, &window);
    counting = 1;
    put(name);
    for (i = 0; i <= count; i++) {
        POINT point = {window.left + x + i * dx, window.top + y + i * dy};
        HWND found = NULL;
        hits = -1;
        if (i < count) {
            hits = 0;
            found = WindowFromPoint(point);
        }
        if (run > 0 && (found != last || hits != last_hits)) {
            put_window(" window", last);
            put_value(" hits", (DWORD)last_hits);
            put_value(" run", (DWORD)run);
            run = 0;
        }
        last = found;
        last_hits = hits;
        run++;
    }
    counting = 0;
    put("\r\n");
}

static void put_origin(const char *name, HDC dc, POINT *point) {
    DWORD result;
    SetLastError(1234);
    result = (DWORD)GetWindowOrgEx(dc, point);
    put_value(name, result);
    put_value(" error", GetLastError());
    if (point != NULL) {
        put_value(" x", (DWORD)point->x);
        put_value(" y", (DWORD)point->y);
    }
    put("\r\n");
}

static void origins(void) {
    HDC dc = CreateCompatibleDC(NULL);
    POINT point = {77, 88};
    put_origin("origin.fresh", dc, &point);
    SetWindowOrgEx(dc, -5, 9, NULL);
    SetViewportOrgEx(dc, 30, 40, NULL);
    put_origin("origin.set", dc, &point);
    put_origin("origin.null_point", dc, NULL);
    point.x = 77;
    point.y = 88;
    put_origin("origin.null_dc", NULL, &point);
    DeleteDC(dc);
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc = {CS_DBLCLKS, form_proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeFormStay"};
    HMENU menu;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("formstay: start\r\n");
    GetSystemMetrics(0);
    watched_by_others = 1;
    module = GetModuleHandleA(NULL);
    wc.instance = module;
    RegisterClassA(&wc);
    SetCursorPos(5, 5);
    owner = CreateWindowExA(0, "SakeFormStay", "Application", WS_APPLICATION, 0x200, 0x180, 0, 0, NULL, NULL, module, NULL);
    watch(0, owner, "owner");
    form = CreateWindowExA(WS_EX_FORM, "SakeFormStay", "Form", WS_FORM, 26, 26, 0x284, 0x1E4, owner, NULL, module, NULL);
    watch(1, form, "form");
    menu = bar_menu(3);
    SetMenu(form, menu);
    panel = CreateWindowExA(0x10200u, "SakeFormStay", NULL, WS_PANEL, 0, 0, 0x274, 0x1A9, form, NULL, module, NULL);
    watch(2, panel, "panel");
    SetWindowPos(panel, NULL, 0, 0, 0, 0, SWP_SHOW_QUIET);
    SetWindowPos(owner, NULL, 0, 0, 0, 0, SWP_SHOW_QUIET);
    ShowWindow(form, 1);
    drain();
    logging = 1;
    resize("resize.same", form, SWP_RESIZE);
    resize("resize.nothing", form, SWP_NOTHING);
    from_point("point.panel", 0x100, 0x100);
    from_point("point.panel.edge", 0, 0);
    from_point("point.menu", 20, -10);
    from_point("point.caption", 100, -40);
    from_point("point.frame", -5, 50);
    transparent = 1;
    from_point("point.transparent", 0x100, 0x100);
    transparent = 0;
    call_begin("disable");
    call_end("disable", (DWORD)EnableWindow(panel, FALSE));
    from_point("point.disabled", 0x100, 0x100);
    call_begin("enable");
    call_end("enable", (DWORD)EnableWindow(panel, TRUE));
    drain();
    scan("scan.left", 0, 200, 1, 0, 14);
    scan("scan.right", 0x284 - 14, 200, 1, 0, 14);
    scan("scan.top", 100, 8, 0, 1, 46);
    scan("scan.top.corner", 2, 8, 0, 1, 46);
    scan("scan.bottom", 100, 0x1E4 - 14, 0, 1, 14);
    scan("scan.caption", 0, 20, 1, 0, 0x284);
    scan("scan.menu", 0, 40, 1, 0, 0x284);
    origins();
    bar(form, menu);
    logging = 0;
    put("formstay: end\r\n");
    ExitProcess(42);
}
