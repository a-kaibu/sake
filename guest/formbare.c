/*
 * 子の無い見えるフォームのメニューの行と描き直しの待ちの縦断シナリオ (user32 の SetMenu・DrawMenuBar・InvalidateRect・GetUpdateRect)。
 *
 * formstay.c と同じ列を子の無いフォームで見て、描き直しの待ちがある間に枠を変えたときの領域も見る。
 */
#include "formstay.h"

/* 描き直しの待ちがある間に枠を変える。 */
static void pending(HWND hwnd, HMENU menu, BOOL erase) {
    static const RECT part = {10, 20, 50, 60};
    static const RECT low = {30, 0x180, 70, 0x1B0};
    set_menu("pending.start", hwnd, menu);
    InvalidateRect(hwnd, &part, erase);
    call_begin("pending.draw");
    call_end("pending.draw", (DWORD)DrawMenuBar(hwnd));
    put_update(hwnd);
    call_begin("pending.none");
    call_end("pending.none", (DWORD)SetMenu(hwnd, NULL));
    put_update(hwnd);
    InvalidateRect(hwnd, &low, erase);
    call_begin("pending.menu");
    call_end("pending.menu", (DWORD)SetMenu(hwnd, menu));
    put_update(hwnd);
    call_begin("pending.none.again");
    call_end("pending.none.again", (DWORD)SetMenu(hwnd, NULL));
    put_update(hwnd);
    drain();
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc = {CS_DBLCLKS, form_proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeFormStay"};
    HMENU menu;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("formbare: start\r\n");
    GetSystemMetrics(0);
    watched_by_others = 1;
    module = GetModuleHandleA(NULL);
    wc.instance = module;
    RegisterClassA(&wc);
    SetCursorPos(5, 5);
    owner = CreateWindowExA(0, "SakeFormStay", "Application", WS_APPLICATION, 0x200, 0x180, 0, 0, NULL, NULL, module, NULL);
    watch(0, owner, "owner");
    bare = CreateWindowExA(0x10000u, "SakeFormStay", "Bare", WS_FORM, 26, 26, 0x284, 0x1E4, owner, NULL, module, NULL);
    watch(1, bare, "bare");
    menu = bar_menu(3);
    SetMenu(bare, menu);
    SetWindowPos(owner, NULL, 0, 0, 0, 0, SWP_SHOW_QUIET);
    ShowWindow(bare, 1);
    drain();
    logging = 1;
    bar(bare, menu);
    pending(bare, menu, TRUE);
    pending(bare, menu, FALSE);
    logging = 0;
    put("formbare: end\r\n");
    ExitProcess(42);
}
