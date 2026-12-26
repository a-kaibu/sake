/*
 * CW_USEDEFAULT の重なるウィンドウの位置と大きさの縦断シナリオ (user32 の CreateWindowExA)。位置を既定にしたウィンドウは
 * 他のプロセスのウィンドウの後ろへ重ねて置かれるので、最も後ろの位置 (high) まで既定のウィンドウを作ってから測る。
 *
 * - <名前>=<左上>,<大きさ>: GetWindowRect の left・top と幅・高さ。
 * - high: 既定の位置の最も後ろのもの。walk: high の直後から作った既定のウィンドウの位置の並び。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI SystemParametersInfoA(UINT action, UINT param, void *out, UINT flags);

#define CW_USEDEFAULT ((int)0x80000000)
#define CLASS_NAME "SakeCwDefault"
#define SPI_GETWORKAREA 0x30
#define SEARCH 24
#define WALK 16

static HINSTANCE instance;

static void pair(int first, int second) {
    put_hex((DWORD)first);
    put(",");
    put_hex((DWORD)second);
}

static RECT make(DWORD style, int x, int y, int cx, int cy) {
    RECT rect = {0, 0, 0, 0};
    HWND hwnd = CreateWindowExA(0, CLASS_NAME, "default", style, x, y, cx, cy, NULL, NULL, instance, NULL);
    if (hwnd != NULL) {
        GetWindowRect(hwnd, &rect);
        DestroyWindow(hwnd);
    }
    return rect;
}

static RECT defaulted(void) {
    return make(0x00CF0000u, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT);
}

static void say(const char *name, RECT rect) {
    put(name);
    put("=");
    pair(rect.left, rect.top);
    put(",");
    pair(rect.right - rect.left, rect.bottom - rect.top);
    put("\r\n");
}

/* 次の既定のウィンドウの位置が並びの始めになるように、最も後ろの位置まで作る。 */
static void settle(int high) {
    int i;
    for (i = 0; i < SEARCH; i++)
        if (defaulted().left == high)
            return;
    put("settle: lost\r\n");
}

void entry(void) {
    WNDCLASSA wc;
    RECT work;
    int i, high = 0;
    instance = GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cwdefault: start\r\n");
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = CLASS_NAME;
    RegisterClassA(&wc);
    put("screen=");
    pair(GetSystemMetrics(0), GetSystemMetrics(1));
    put("\r\n");
    SystemParametersInfoA(SPI_GETWORKAREA, 0, &work, 0);
    say("work", work);
    for (i = 0; i < SEARCH; i++) {
        int left = defaulted().left;
        if (left > high)
            high = left;
    }
    put("high=");
    put_hex((DWORD)high);
    put("\r\n");
    settle(high);
    put("walk=");
    for (i = 0; i < WALK; i++) {
        RECT rect = defaulted();
        pair(rect.left, rect.top);
        put(" ");
    }
    put("\r\n");
    settle(high);
    say("both", defaulted());
    say("sized", make(0x00CF0000u, 10, 20, CW_USEDEFAULT, CW_USEDEFAULT));
    say("moved", make(0x00CF0000u, 100, 50, CW_USEDEFAULT, 0));
    say("caption", make(0x00C00000u, 10, 20, CW_USEDEFAULT, 0));
    say("tall", make(0x00CF0000u, 10, 20, 300, CW_USEDEFAULT));
    say("xonly", make(0x00CF0000u, 10, CW_USEDEFAULT, 300, 200));
    say("after", defaulted());
    say("placed", make(0x00CF0000u, CW_USEDEFAULT, 0, 300, 200));
    say("then", defaulted());
    settle(high);
    for (i = 0; i < 3; i++)
        defaulted();
    say("big", make(0x00CF0000u, CW_USEDEFAULT, 0, 900, 650));
    say("wide", make(0x00CF0000u, CW_USEDEFAULT, 0, 1000, 200));
    say("huge", make(0x00CF0000u, CW_USEDEFAULT, 0, 1100, 900));
    put("cwdefault: exit\r\n");
    ExitProcess(42);
}
