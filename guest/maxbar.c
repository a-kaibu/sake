/*
 * 最大化した、メニューのあるウィンドウの DrawMenuBar を呼ぶゲスト (user32、Castle of the Winds の遊びの画面の順)。
 *
 * guest/showmax.c の最大化の後に、見える子の無いときと、見える枠線だけの子があるときに DrawMenuBar を呼び、届くメッセージ
 * (guest/winlog.h) と長方形とスタイルを書く。続けて、無効にしたとき (モーダルの箱の持ち主) の DrawMenuBar を、最大化した
 * ウィンドウと最大化していないウィンドウで呼ぶ。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#define AFTER_MAXIMIZE draw_bar_when_zoomed
#include "showmax.c"

IMPORT BOOL WINAPI DrawMenuBar(HWND hwnd);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);

static void draw_bar(const char *when, HWND window) {
    BOOL drawn;
    logging = 1;
    call_begin(when);
    drawn = DrawMenuBar(window);
    call_end(when, (DWORD)drawn);
    drain();
    logging = 0;
    state(when, window);
}

static void draw_bar_when_zoomed(HWND window, HINSTANCE module) {
    HWND child;
    draw_bar("alone", window);
    logging = 1;
    name_next(1, "child");
    call_begin("child");
    child = CreateWindowExA(0, "SakeShowMax", "", 0x50800000u, 0, 0, 100, 80, window, NULL, module, NULL);
    call_end("child", child != NULL);
    drain();
    logging = 0;
    draw_bar("with_child", window);
    EnableWindow(window, FALSE);
    drain();
    draw_bar("disabled_zoomed", window);
    EnableWindow(window, TRUE);
    drain();
    {
        HMENU bar = CreateMenu();
        HWND second;
        AppendMenuA(bar, 0, 100u, "&File");
        name_next(2, "second");
        second = CreateWindowExA(0, "SakeShowMax", "second", 0x00CF0000u | 0x10000000u, 40, 40, 320, 240, NULL, bar, module, NULL);
        drain();
        EnableWindow(second, FALSE);
        drain();
        draw_bar("disabled", second);
    }
}
