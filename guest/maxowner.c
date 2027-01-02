/*
 * 最大化した本体の、子を持ち主にして作った WS_POPUP を壊すゲスト (user32、Castle of the Winds の話の窓を Done で閉じる形)。
 *
 * guest/showmax.c の最大化の後に、本体の子を持ち主にして窓を作って壊す。続けて、本体を無効にして作り、有効に戻してから壊す。届くメッセージ
 * (guest/winlog.h) と、前後のフォーカス・活性・持ち主を書く。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#define AFTER_MAXIMIZE popup_over_zoomed
#include "showmax.c"

IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT BOOL WINAPI IsWindow(HWND hwnd);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);

static HWND popup;

static void where(const char *label) {
    put(label);
    put_window(" focus", GetFocus());
    put_window(" active", GetActiveWindow());
    put_value(" popup", (DWORD)IsWindow(popup));
    if (IsWindow(popup)) {
        put_window(" owner", GetWindow(popup, GW_OWNER));
        put_value(" visible", (DWORD)IsWindowVisible(popup));
    }
    put("\r\n");
}

static void round_trip(const char *name, HWND window, HWND child, HINSTANCE module, int modal) {
    put(name);
    put("\r\n");
    logging = 1;
    if (modal) {
        EnableWindow(window, FALSE);
    }
    name_next(2, "popup");
    call_begin("create");
    popup = CreateWindowExA(0, "SakeShowMax", "popup", 0x92400000u, 60, 60, 200, 120, child, NULL, module, NULL);
    call_end("create", popup != NULL);
    watch(2, popup, "popup");
    drain();
    if (modal) {
        EnableWindow(window, TRUE);
    }
    where("after");
    call_begin("destroy");
    call_end("destroy", (DWORD)DestroyWindow(popup));
    drain();
    logging = 0;
    where("gone");
}

static void popup_over_zoomed(HWND window, HINSTANCE module) {
    HWND child;
    /* 前面のアプリでの形を測る (前面でなければ WM_NCACTIVATE の wparam が 0 になる)。 */
    SetFocus(window);
    take_last_input();
    SetForegroundWindow(window);
    drain();
    name_next(1, "child");
    child = CreateWindowExA(0, "SakeShowMax", "", 0x56000000u, 0, 0, 200, 150, window, NULL, module, NULL);
    watch(1, child, "child");
    SetFocus(child);
    drain();
    round_trip("popup", window, child, module, 0);
    SetFocus(child);
    drain();
    round_trip("modal", window, child, module, 1);
}
