/*
 * 全てのウィンドウを無効にする縦断シナリオ (user32 の InvalidateRect の hWnd が NULL)。体験版 0b71 は場面の始めに
 * InvalidateRect(NULL, NULL, TRUE) を呼ぶ。
 *
 * 見える二つのポップアップと隠れた一つの更新の領域を空にしてから呼び、答え、呼んでいる間に手続きへ送られたメッセージ、
 * 後の UpdateWindow が送る WM_PAINT と WM_ERASEBKGND の数を書く。消去の引数、NULL でない矩形でも同じことをする。
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "input.h"
#include "paint.h"

#define MARK 1234u
#define WINDOWS 3

static HWND windows[WINDOWS];
static DWORD paints[WINDOWS];
static DWORD erases[WINDOWS];
static RECT areas[WINDOWS];
static DWORD inside;
static DWORD sent;

static LRESULT WINAPI proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    int i;
    if (inside) {
        sent++;
        line("  sent", msg);
    }
    for (i = 0; i < WINDOWS; i++) {
        if (windows[i] != hwnd) {
            continue;
        }
        if (msg == WM_ERASEBKGND) {
            erases[i]++;
            return 1;
        }
        if (msg == WM_PAINT) {
            PAINTSTRUCT paint;
            BeginPaint(hwnd, &paint);
            areas[i] = paint.paint;
            EndPaint(hwnd, &paint);
            paints[i]++;
            return 0;
        }
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void drain(int show) {
    int i;
    for (i = 0; i < WINDOWS; i++) {
        paints[i] = 0;
        erases[i] = 0;
        areas[i].left = areas[i].top = areas[i].right = areas[i].bottom = 0;
        UpdateWindow(windows[i]);
        if (show) {
            put("  window paints=");
            put_hex(paints[i]);
            put(" erases=");
            put_hex(erases[i]);
            put(" left=");
            put_hex((DWORD)areas[i].left);
            put(" top=");
            put_hex((DWORD)areas[i].top);
            put(" right=");
            put_hex((DWORD)areas[i].right);
            put(" bottom=");
            put_hex((DWORD)areas[i].bottom);
            put("\r\n");
        }
    }
}

static void run(const char *label, const RECT *rect, BOOL erase) {
    BOOL result;
    DWORD error;
    put(label);
    put("\r\n");
    drain(0);
    sent = 0;
    SetLastError(MARK);
    inside = 1;
    result = InvalidateRect(NULL, rect, erase);
    inside = 0;
    error = GetLastError();
    put("  result=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(error);
    put(" sent=");
    put_hex(sent);
    put("\r\n");
    drain(1);
}

void entry(void) {
    static const RECT rect = {15, 15, 25, 20};
    WNDCLASSA wc;
    int i;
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
    wc.class_name = "SakeInvalAll";
    RegisterClassA(&wc);
    for (i = 0; i < WINDOWS; i++) {
        windows[i] = CreateWindowExA(0, "SakeInvalAll", "all", WS_POPUP, 10 + 60 * i, 10, 40, 30, NULL, NULL, wc.instance, NULL);
    }
    ShowWindow(windows[0], SW_SHOWNORMAL);
    ShowWindow(windows[1], SW_SHOWNORMAL);
    run("erase", NULL, TRUE);
    run("keep", NULL, FALSE);
    run("rect", &rect, TRUE);
    for (i = 0; i < WINDOWS; i++) {
        DestroyWindow(windows[i]);
    }
    ExitProcess(42);
}
