/*
 * FlashWindow の、戻り値と最後のエラーと手続きが受けるメッセージ (user32)。
 *
 * 前面で活性のウィンドウ a と活性でないウィンドウ b に、TRUE (T) と FALSE (F) の並びで呼び、戻り値と受けた WM_NCACTIVATE を書く。
 * 並びごとにウィンドウを作り直す。カーソルは初めにウィンドウの外へ置く: 前に動いたゲストがウィンドウの上に残すと、手続きに
 * マウスのメッセージが混じる。
 */
#include "out.h"
#include "user.h"
#include "input.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT BOOL WINAPI FlashWindow(HWND hwnd, BOOL invert);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT HWND WINAPI GetForegroundWindow(void);

#define MARK 1234u

static int logging;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && msg != 0x7Fu && msg < 0xC000u) {
        put("proc.");
        put_hex(msg);
        put(" ");
        put_hex((DWORD)wparam);
        put(" ");
        put_hex((DWORD)lparam);
        put("\r\n");
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void row(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static void drain(void) {
    MSG m;
    while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&m);
    }
}

static HWND create(const char *title, int show) {
    HWND hwnd = CreateWindowExA(0, "flashw", title, 0x00CF0000u, 0, 0, 200, 100, NULL, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(hwnd, show);
    return hwnd;
}

/* 呼び出しの並び `calls` (T は TRUE、F は FALSE、. はメッセージを処理する) を一つのウィンドウに行い、呼び出しごとの戻り値を書く。 */
static void sequence(const char *calls, HWND hwnd) {
    put("  ");
    put(calls);
    put("\r\n");
    for (; *calls; calls++) {
        if (*calls == '.') {
            drain();
            put("  .\r\n");
        } else {
            line("  =", (DWORD)FlashWindow(hwnd, *calls == 'T'));
        }
    }
}

static const char *SEQUENCES[] = {"TTTTTT", "FFFF", "TFFTTF", "TTFTTF", "TFTFTF", "T.T.T.F.F", "TTTFFFTTT"};

void entry(void) {
    WNDCLASSA wc = {0};
    HWND a, b;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetCursorPos(600, 400);
    put("flashw: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "flashw";
    RegisterClassA(&wc);
    for (i = 0; i < sizeof(SEQUENCES) / sizeof(SEQUENCES[0]); i++) {
        take_last_input();
        a = create("a", 5);
        SetForegroundWindow(a);
        b = create("b", 8);
        drain();
        logging = 1;
        put("active\r\n");
        line("  foreground", (DWORD)(GetForegroundWindow() == a));
        sequence(SEQUENCES[i], a);
        put("inactive\r\n");
        sequence(SEQUENCES[i], b);
        logging = 0;
        DestroyWindow(b);
        DestroyWindow(a);
        drain();
    }
    SetLastError(MARK);
    row("flash.null", (DWORD)FlashWindow(NULL, TRUE));
    row("flash.gone", (DWORD)FlashWindow(a, TRUE));
    put("flashw: end\r\n");
    ExitProcess(42);
}
