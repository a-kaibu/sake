/*
 * 見える枠つきのウィンドウの SetScrollInfo の縦断シナリオ。体験版 c02c の Delphi のフォームは、隠れている間に足りるページの範囲を縦横に
 * 置き、見せられたときの WM_SIZE の中でも、見えて活性のままでも、同じ範囲を置き直す (バーは一度も現れない)。
 * アイコンを置いたフォームで、届くメッセージと最後のエラーと、後で来る描き直しを書く。
 */
#include "winlog.h"
#include "scrollinfo.h"

IMPORT int WINAPI SetScrollInfo(HWND hwnd, int bar, const SCROLLINFO *info, BOOL redraw);
IMPORT int WINAPI GetScrollPos(HWND hwnd, int bar);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT void WINAPI Sleep(DWORD ms);

static HINSTANCE module;
/* WM_SIZE の中で範囲を置き直すか。 */
static BOOL sized;

static void ranged(HWND form, const char *name, int bar, UINT page) {
    SCROLLINFO info;
    info.size = sizeof(info);
    info.mask = 0x17u;
    info.min = info.max = info.pos = info.track = 0;
    info.page = page;
    call_begin(name);
    call_end(name, (DWORD)SetScrollInfo(form, bar, &info, TRUE));
}

static void asked(HWND form, const char *name, int bar) {
    SCROLLINFO info;
    call_begin(name);
    call_end("pos", (DWORD)GetScrollPos(form, bar));
    depth++;
    SetLastError(MARK);
    info.size = sizeof(info);
    info.mask = 0x17u;
    info.min = info.max = info.pos = info.track = 0x5555;
    info.page = 0x5555u;
    call_end("info", (DWORD)GetScrollInfo(form, bar, &info));
    put_four("range", info.min, info.max, (int)info.page, info.pos);
    put("\r\n");
}

static LRESULT CALLBACK form_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (unlogged(msg, lparam)) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    enter(hwnd, msg, wparam, lparam);
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    if (msg == WM_SIZE && sized) {
        ranged(hwnd, "size.v", 1, 0x14Du);
        ranged(hwnd, "size.h", 0, 0x245u);
    }
    leave(hwnd, msg, lparam, result);
    /* フォーカスを受けた後の最後のエラーは、入力文脈の準備 (IME の設定) で変わる。 */
    if (msg == WM_SETFOCUS) {
        SetLastError(MARK);
    }
    return result;
}

static void quiet_wait(void) {
    MSG msg;
    int i;
    int saved = logging;
    logging = 0;
    for (i = 0; i < 40; i++) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&msg);
        }
        Sleep(50);
    }
    logging = saved;
}

static void scenario(HWND main_form) {
    HWND form;
    form = CreateWindowExA(0, "SakeForm", "form", 0x06CA0000u, 214, 174, 596, 371, main_form, NULL, module, NULL);
    watch(1, form, "form");
    SendMessageA(form, 0x0080u, 1, (LPARAM)LoadIconA(NULL, (LPCSTR)32512));
    logging = 1;
    ranged(form, "hidden.v", 1, 0x14Du);
    ranged(form, "hidden.h", 0, 0x245u);
    sized = TRUE;
    call_begin("show");
    call_end("show", (DWORD)ShowWindow(form, 1));
    sized = FALSE;
    quiet_wait();
    ranged(form, "seen.v", 1, 0x14Du);
    ranged(form, "seen.h", 0, 0x245u);
    ranged(form, "seen.v2", 1, 0x14Du);
    ranged(form, "seen.v3", 1, 1u);
    asked(form, "asked.v", 1);
    asked(form, "asked.h", 0);
    put_value("style", (DWORD)GetWindowLongA(form, GWL_STYLE));
    put("\r\n");
    /* 描き直す所ができていれば WM_PAINT が来る。 */
    drain();
}

void entry(void) {
    WNDCLASSA wc = {0};
    HWND app;
    HWND main_form;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wizbar: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.proc = form_proc;
    wc.instance = module;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = (HBRUSH)16;
    wc.class_name = "SakeForm";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    app = CreateWindowExA(0, "SakeForm", "app", 0x94CA0000u, 512, 384, 0, 0, NULL, NULL, module, NULL);
    watch(0, app, "app");
    quiet_wait();
    main_form = CreateWindowExA(0, "SakeForm", "main", 0x06CF0000u, 1, 95, 320, 240, app, NULL, module, NULL);
    scenario(main_form);
    put("wizbar: end\r\n");
    ExitProcess(42);
}
