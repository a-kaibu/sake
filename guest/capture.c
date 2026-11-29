/*
 * マウスの捕まえの縦断シナリオ: SDL 1.2 がボタンを押すと呼ぶ SetCapture と、全て離すと呼ぶ
 * ReleaseCapture。
 *
 * - 始めの GetCapture、SetCapture の前の捕まえと GetCapture。
 * - 捕まえたままウィンドウの外へ動かしたときの WM_MOUSEMOVE の宛先と座標。
 * - 見せていない別のウィンドウへの SetCapture と、失うウィンドウの WM_CAPTURECHANGED。
 * - ReleaseCapture (二度目も) と、その後の WM_MOUSEMOVE の宛先。
 *
 * ポインタは SetCursorPos で動かす。手続きはマウスと捕まえのメッセージだけを書き、ハンドルは
 * どのウィンドウかだけを書く。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "input.h"

IMPORT HWND WINAPI SetCapture(HWND hwnd);
IMPORT BOOL WINAPI ReleaseCapture(void);
IMPORT HWND WINAPI GetCapture(void);

#define WM_CAPTURECHANGED 0x0215u
#define MARK 1234u

static HWND first;
static HWND second;
static HANDLE idle;

static void put_handle(const char *name, HWND hwnd) {
    put(name);
    put(hwnd == NULL ? "=0" : hwnd == first ? "=first" : hwnd == second ? "=second" : "=other");
}

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_MOUSEMOVE || msg == WM_CAPTURECHANGED) {
        put("proc");
        put_handle(" hwnd", hwnd);
        put_value(" msg", msg);
        if (msg == WM_CAPTURECHANGED) {
            put_value(" wparam", (DWORD)wparam);
            put_handle(" lparam", (HWND)lparam);
        } else {
            put_value(" lparam", (DWORD)lparam);
        }
        put("\r\n");
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 入力が届くのを待ってから、列のメッセージを全て取り出して配る。 */
static void pump(const char *phase) {
    MSG msg;
    WaitForSingleObject(idle, 200);
    put(phase);
    put("\r\n");
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&msg);
    }
}

static void capture(const char *name, HWND hwnd) {
    SetLastError(MARK);
    put_handle(name, SetCapture(hwnd));
    put_value(" error", GetLastError());
    put_handle(" get", GetCapture());
    put("\r\n");
}

static void release(const char *name) {
    SetLastError(MARK);
    put_value(name, (DWORD)ReleaseCapture());
    put_value(" error", GetLastError());
    put_handle(" get", GetCapture());
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc = {0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    put("capture: start\r\n");
    line("cursor.outside", (DWORD)SetCursorPos(10, 10));
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeCapture";
    line("class", RegisterClassA(&wc) != 0);
    first = CreateWindowExA(0, "SakeCapture", "first", WS_POPUP, 100, 100, 200, 150, NULL, NULL, wc.instance, NULL);
    second = CreateWindowExA(0, "SakeCapture", "second", WS_POPUP, 400, 100, 100, 100, NULL, NULL, wc.instance, NULL);
    line("windows", first != NULL && second != NULL);
    ShowWindow(first, SW_SHOWNORMAL);
    pump("after.show");
    /* 見せたメッセージを流してからでないと、Windows 実機は前面にせず (0)、ポインタも別のウィンドウへ行く。 */
    line("foreground", (DWORD)SetForegroundWindow(first));
    pump("after.foreground");

    put_handle("initial", GetCapture());
    put("\r\n");
    capture("set.first", first);
    pump("after.set.first");
    line("cursor.right", (DWORD)SetCursorPos(450, 150));
    pump("after.move.right");
    line("cursor.away", (DWORD)SetCursorPos(700, 500));
    pump("after.move.away");
    capture("set.first.again", first);
    pump("after.set.first.again");
    capture("set.second", second);
    pump("after.set.second");
    line("cursor.second", (DWORD)SetCursorPos(160, 170));
    pump("after.move.second");
    release("release");
    pump("after.release");
    release("release.again");
    line("cursor.first", (DWORD)SetCursorPos(150, 160));
    pump("after.move.first");
    line("cursor.right.free", (DWORD)SetCursorPos(450, 150));
    pump("after.move.right.free");

    line("destroy.second", (DWORD)DestroyWindow(second));
    line("destroy.first", (DWORD)DestroyWindow(first));
    pump("after.destroy");
    put("capture: exit\r\n");
    ExitProcess(42);
}
