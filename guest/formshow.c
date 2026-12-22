/*
 * 見える VCL のフォーム (体験版 9ecf) の縦断シナリオ (user32 の SetWindowPos・ShowWindow・EnableMenuItem・DrawMenuBar)。
 *
 * 見えるが大きさの無い持ち主 (VCL の TApplication) の、メニューとクライアントいっぱいの子を持つフォームを SW_SHOWNORMAL で見せ、
 * 投函されたメッセージを取り出してから、見えるフォームのメニューの行を変える。手続きは VCL と同じく WM_ERASEBKGND に 1 を答え、
 * WM_PAINT を BeginPaint と EndPaint で済ませる。
 */
#include "winlog.h"
#include "paint.h"

typedef struct {
    UINT size;
    UINT mask;
    UINT type;
    UINT state;
    UINT id;
    HMENU submenu;
    HANDLE checked;
    HANDLE unchecked;
    DWORD data;
    char *text;
    UINT length;
} MENUITEMINFO;

IMPORT BOOL WINAPI SetCursorPos(int x, int y);
IMPORT HMENU WINAPI CreateMenu(void);
IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI SetMenu(HWND hwnd, HMENU menu);
IMPORT BOOL WINAPI DrawMenuBar(HWND hwnd);
IMPORT BOOL WINAPI InsertMenuItemA(HMENU menu, UINT item, BOOL by_position, const MENUITEMINFO *info);
IMPORT BOOL WINAPI EnableMenuItem(HMENU menu, UINT item, UINT enable);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT int WINAPI GetSystemMetrics(int index);

#define WM_SIZE 0x0005u
#define CS_DBLCLKS 8u
#define WS_APPLICATION 0x84CA0000u
#define WS_FORM 0x06CF0000u
#define WS_PANEL 0x46000000u
#define SWP_PLACE 0x14u
#define SWP_SHOW_QUIET 0x57u

static HWND owner;
static HWND form;
static HWND panel;

static LRESULT CALLBACK form_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    name_first(hwnd);
    if (unlogged(msg, lparam) || hwnd == owner) {
        return log_proc(hwnd, msg, wparam, lparam);
    }
    enter(hwnd, msg, wparam, lparam);
    switch (msg) {
    case WM_ERASEBKGND:
        result = 1;
        break;
    case WM_PAINT: {
        PAINTSTRUCT paint;
        HDC dc = BeginPaint(hwnd, &paint);
        indent();
        put_value("dc", dc != NULL);
        put_value(" erase", (DWORD)paint.erase);
        put_rect(" paint", &paint.paint);
        put("\r\n");
        EndPaint(hwnd, &paint);
        result = 0;
        break;
    }
    default:
        result = DefWindowProcA(hwnd, msg, wparam, lparam);
        break;
    }
    if (msg == WM_SIZE && hwnd == form && panel != NULL) {
        call_begin("align");
        call_end("align", (DWORD)SetWindowPos(panel, NULL, 0, 0, (int)(lparam & 0xFFFF), (int)((DWORD)lparam >> 16), SWP_PLACE));
    }
    leave(hwnd, msg, lparam, result);
    return result;
}

static void add(HMENU menu, const char *text, UINT id, HMENU submenu) {
    MENUITEMINFO info = {sizeof info, 0x3F, 0, 0, 0, NULL, NULL, NULL, 0, NULL, 0};
    info.id = id;
    info.submenu = submenu;
    info.text = (char *)text;
    InsertMenuItemA(menu, 0xFFFFFFFFu, TRUE, &info);
}

/* 番号 0x51 から `count` 個の、一つの項目を持つサブメニューの並ぶメニュー。 */
static HMENU bar_menu(int count) {
    static const char *names[] = {"&System", "&Display", "&Character", "&Forward", "&Debug", "&Window size", "&Help and more"};
    HMENU bar = CreateMenu();
    int i;
    for (i = 0; i < count; i++) {
        HMENU popup = CreatePopupMenu();
        add(popup, "&Quit", 0x71u + (UINT)i, NULL);
        add(bar, names[i], 0x51u + (UINT)i, popup);
    }
    return bar;
}

static void put_active(void) {
    put_window("  active", GetActiveWindow());
    put_window(" focus", GetFocus());
    put_value(" owner", (DWORD)IsWindowVisible(owner));
    put_value(" form", (DWORD)IsWindowVisible(form));
    put_value(" panel", (DWORD)IsWindowVisible(panel));
    put("\r\n");
    drain();
}

static void show(const char *name, HWND hwnd, int how) {
    call_begin(name);
    call_end(name, (DWORD)ShowWindow(hwnd, how));
    put_active();
}

static void place(const char *name, HWND hwnd, int x, int y, int cx, int cy, UINT flags) {
    call_begin(name);
    call_end(name, (DWORD)SetWindowPos(hwnd, NULL, x, y, cx, cy, flags));
    put_active();
}

static void enable(const char *name, HMENU menu, UINT id, UINT how) {
    call_begin(name);
    call_end(name, (DWORD)EnableMenuItem(menu, id, how));
    drain();
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc = {CS_DBLCLKS, form_proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeFormShow"};
    HMENU menu;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("formshow: start\r\n");
    GetSystemMetrics(0);
    watched_by_others = 1;
    module = GetModuleHandleA(NULL);
    wc.instance = module;
    RegisterClassA(&wc);
    owner = CreateWindowExA(0, "SakeFormShow", "Application", WS_APPLICATION, 0x200, 0x180, 0, 0, NULL, NULL, module, NULL);
    watch(0, owner, "owner");
    form = CreateWindowExA(0x10000u, "SakeFormShow", "Form", WS_FORM, 26, 26, 0x283, 0x1E3, owner, NULL, module, NULL);
    watch(1, form, "form");
    menu = bar_menu(7);
    SetMenu(form, menu);
    panel = CreateWindowExA(0x10200u, "SakeFormShow", NULL, WS_PANEL, 0, 0, 0x273, 0x1A8, form, NULL, module, NULL);
    watch(2, panel, "panel");
    drain();
    /* カーソルを枠の外へ (下のウィンドウが変わると時機しだいでマウスのメッセージが作られる)。 */
    SetCursorPos(5, 5);
    logging = 1;
    place("panel.show", panel, 0, 0, 0, 0, SWP_SHOW_QUIET);
    place("owner.show", owner, 0, 0, 0, 0, SWP_SHOW_QUIET);
    place("form.place", form, 26, 26, 0x284, 0x1E4, SWP_PLACE);
    show("form.show", form, 1);
    enable("enable.gray", menu, 0x51, 3);
    enable("enable.gray.again", menu, 0x51, 3);
    enable("enable.last", menu, 0x57, 3);
    enable("enable.inside", menu, 0x72, 3);
    call_begin("draw");
    call_end("draw", (DWORD)DrawMenuBar(form));
    drain();
    enable("enable.back", menu, 0x51, 0);
    show("form.show.again", form, 1);
    logging = 0;
    put("formshow: end\r\n");
    ExitProcess(42);
}
