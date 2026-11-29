/*
 * ベンチの台本の駆動のゲスト: ポップアップを作って見せ、標準出力へ `BENCH-WAIT 1 click` と書いて
 * クリックを待つ。左のボタンの押しと離しのクライアントの座標を書き、離せば `BENCH-END` と書いて
 * 眠り続ける (ONScripter と同じく、台本の終わりの後もプロセスは終わらない。駆動が実行を止める)。
 *
 * Windows 実機ではクリックする者がいないので golden を持たない。`sake run --bench` と Node の
 * `--bench` (sake::host::bench) が、masu のベンチと同じ位置 (640, 600) をクリックすることを確かめる。
 */
#include "out.h"
#include "input.h"

IMPORT void WINAPI Sleep(DWORD milliseconds);

static void put_point(const char *name, LPARAM lparam) {
    put(name);
    put(" x=");
    put_hex((DWORD)lparam & 0xFFFFu);
    put(" y=");
    put_hex(((DWORD)lparam >> 16) & 0xFFFFu);
    put("\r\n");
}

static LRESULT WINAPI proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_LBUTTONDOWN) {
        put_point("down", lparam);
        return 0;
    }
    if (msg == WM_LBUTTONUP) {
        put_point("up", lparam);
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

void entry(void) {
    WNDCLASSA wc;
    HWND window;
    MSG msg;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeBenchClick";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeBenchClick", "bench", WS_POPUP, 0, 0, 1000, 700, NULL, NULL, GetModuleHandleA(NULL), NULL);
    line("window", window != NULL);
    ShowWindow(window, 5);
    put("BENCH-WAIT 1 click\n");
    while (GetMessageA(&msg, NULL, 0, 0) > 0) {
        DispatchMessageA(&msg);
    }
    put("benchclick: done\r\n");
    put("BENCH-END\n");
    for (;;) {
        Sleep(1000);
    }
}
