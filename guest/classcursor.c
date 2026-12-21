/*
 * クラスのカーソルを使う WM_SETCURSOR の既定の処理の縦断シナリオ (user32 の DefWindowProcA・SetCursor・GetCursor)。古い体験版 (b502 の
 * Delphi のフォーム) は、クラスのカーソルに IDC_ARROW を渡し、WM_SETCURSOR を DefWindowProcA に任せる。
 *
 * カーソルを IDC_WAIT にしてから、隠れたウィンドウとその子へ、当たった場所を替えた WM_SETCURSOR を送り、答え・最後のエラー・その後の
 * カーソル (共有のカーソルの番号) と、親に届くメッセージを書く。
 */
#include "winlog.h"

IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI SetCursor(HCURSOR cursor);
IMPORT HCURSOR WINAPI GetCursor(void);

#define WM_MOUSEMOVE_HIGH 0x02000000u

static HCURSOR arrow;
static HCURSOR wait;
static HCURSOR ibeam;
/* IDC_ARROW・IDC_IBEAM・IDC_WAIT・IDC_SIZENWSE・IDC_SIZENESW・IDC_SIZEWE・IDC_SIZENS・IDC_SIZEALL。 */
static const DWORD shared[] = {32512, 32513, 32514, 32642, 32643, 32644, 32645, 32646};
/* HTNOWHERE・HTCLIENT・HTCAPTION・HTSYSMENU・HTMENU・HTVSCROLL・HTMINBUTTON・HTMAXBUTTON・HTLEFT から HTBOTTOMRIGHT・HTBORDER・HTCLOSE・HTTRANSPARENT・HTERROR。 */
static const DWORD hits[] = {0, 1, 2, 3, 5, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 20, 0xFFFF, 0xFFFE};

/* 共有のカーソル `cursor` の番号 (どれでもなければ 0)。 */
static DWORD number_of(HCURSOR cursor) {
    UINT i;
    for (i = 0; i < sizeof shared / sizeof shared[0]; i++) {
        if (LoadCursorA(NULL, (LPCSTR)shared[i]) == cursor) {
            return shared[i];
        }
    }
    return 0;
}

static void ask(HWND hwnd, const char *name, DWORD hit) {
    put_value("hit", hit);
    put("\r\n");
    SetCursor(wait);
    call_begin(name);
    call_end(name, (DWORD)SendMessageA(hwnd, WM_SETCURSOR, (WPARAM)hwnd, (LPARAM)(WM_MOUSEMOVE_HIGH | hit)));
    put_value("  cursor", number_of(GetCursor()));
    put("\r\n");
}

static HWND make(int slot, const char *name, const char *class_name, HCURSOR cursor, DWORD style, HWND parent, HINSTANCE module) {
    WNDCLASSA wc;
    HWND hwnd;
    wc.style = 0;
    wc.proc = log_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = cursor;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = class_name;
    RegisterClassA(&wc);
    hwnd = CreateWindowExA(0, class_name, NULL, style, 100, 60, 200, 150, parent, NULL, module, NULL);
    watch(slot, hwnd, name);
    put_value(name, hwnd != NULL);
    put("\r\n");
    return hwnd;
}

void entry(void) {
    HINSTANCE module;
    HWND top;
    HWND bare;
    HWND beam;
    HWND child;
    UINT i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("classcursor: start\r\n");
    module = GetModuleHandleA(NULL);
    arrow = LoadCursorA(NULL, (LPCSTR)32512);
    wait = LoadCursorA(NULL, (LPCSTR)32514);
    ibeam = LoadCursorA(NULL, (LPCSTR)32513);
    top = make(0, "top", "SakeCursorTop", arrow, 0x80000000u, NULL, module);
    bare = make(1, "bare", "SakeCursorBare", NULL, 0x80000000u, NULL, module);
    beam = make(3, "beam", "SakeCursorBeam", ibeam, 0x80000000u, NULL, module);
    child = make(2, "child", "SakeCursorChild", arrow, 0x40000000u, bare, module);
    logging = 1;
    for (i = 0; i < sizeof hits / sizeof hits[0]; i++) {
        ask(top, "top", hits[i]);
        ask(bare, "bare", hits[i]);
        ask(beam, "beam", hits[i]);
    }
    ask(child, "child", 1);
    ask(child, "child", 2);
    logging = 0;
    put_value("destroy.top", (DWORD)DestroyWindow(top));
    put_value(" destroy.beam", (DWORD)DestroyWindow(beam));
    put_value(" destroy.bare", (DWORD)DestroyWindow(bare));
    put("\r\nclasscursor: end\r\n");
    ExitProcess(42);
}
