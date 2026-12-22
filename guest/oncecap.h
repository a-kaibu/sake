/* 題名の欄だけでシステムメニューの無い隠れたポップアップの枠に、プロセスで最初に触る呼び出し一つを測るゲストの共通の部分。
 *
 * 題名の欄のアイコンを尋ねるウィンドウでは、プロセスで最初の問いが最後のエラーを 0 にする (guest/ncactcap.golden)。尋ねない
 * ウィンドウでもそうなるかは、呼び出しの種類ごとに新しいプロセスで測る。続けて、システムメニューのあるウィンドウと題名の欄の無いウィンドウでも呼ぶ。使う側は `touch` を定める。 */
#ifndef SAKE_GUEST_ONCECAP_H
#define SAKE_GUEST_ONCECAP_H

#include "winlog.h"

IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);

static DWORD touch(HWND hwnd);

static LRESULT WINAPI cap_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return msg == WM_WINDOWPOSCHANGED ? DefWindowProcA(hwnd, msg, wparam, lparam) : naming_proc(hwnd, msg, wparam, lparam);
}

static void once(HWND hwnd, const char *name) {
    logging = 1;
    call_begin(name);
    call_end(name, touch(hwnd));
    logging = 0;
}

void entry(void) {
    WNDCLASSA wc;
    HWND caption;
    HWND menu;
    HWND bare;
    HINSTANCE module = GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oncecap: start\r\n");
    wc.style = 0;
    wc.proc = cap_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = (HBRUSH)6;
    wc.menu_name = NULL;
    wc.class_name = "SakeOnceCap";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    caption = CreateWindowExA(0, "SakeOnceCap", "caption", 0x80C00000u, 100, 60, 300, 200, NULL, NULL, module, NULL);
    menu = CreateWindowExA(0, "SakeOnceCap", "menu", 0x80C80000u, 100, 60, 300, 200, NULL, NULL, module, NULL);
    bare = CreateWindowExA(0, "SakeOnceCap", "bare", 0x80000000u, 100, 60, 300, 200, NULL, NULL, module, NULL);
    watch(0, caption, "caption");
    watch(1, menu, "menu");
    watch(2, bare, "bare");
    once(caption, "first");
    once(caption, "second");
    once(menu, "menu");
    once(bare, "bare");
    put_value("destroy", (DWORD)(DestroyWindow(bare) && DestroyWindow(menu) && DestroyWindow(caption)));
    put("\r\n");
    put("oncecap: end\r\n");
    ExitProcess(42);
}

#endif
