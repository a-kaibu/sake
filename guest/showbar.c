/*
 * スクロールバーを出し入れする ShowScrollBar と、使えなくする EnableScrollBar の答えと最後のエラーと、
 * 範囲の覚えと様式の変化と、届くメッセージ。
 */
#include "out.h"
#include "user.h"

#define WS_VSCROLL 0x00200000u

typedef struct {
    UINT size;
    UINT mask;
    int min;
    int max;
    UINT page;
    int pos;
    int track;
} INFO;

IMPORT BOOL WINAPI SetScrollRange(HWND hwnd, int bar, int min, int max, BOOL redraw);
IMPORT BOOL WINAPI GetScrollRange(HWND hwnd, int bar, int *min, int *max);
IMPORT int WINAPI SetScrollPos(HWND hwnd, int bar, int pos, BOOL redraw);
IMPORT int WINAPI GetScrollPos(HWND hwnd, int bar);
IMPORT int WINAPI SetScrollInfo(HWND hwnd, int bar, const INFO *info, BOOL redraw);
IMPORT BOOL WINAPI GetScrollInfo(HWND hwnd, int bar, INFO *info);
IMPORT BOOL WINAPI ShowScrollBar(HWND hwnd, int bar, BOOL show);
IMPORT BOOL WINAPI EnableScrollBar(HWND hwnd, UINT bar, UINT arrows);
IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);

static LRESULT WINAPI proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

#define OPS 8

/* 1 つの操作をして、答えと最後のエラー (k は置いたまま、z は 0) と、後の縦の様式を書く */
static void act(HWND hwnd, int op) {
    DWORD got = 0, error;
    char name[2];
    name[0] = "SHRZEAPI"[op];
    name[1] = 0;
    SetLastError(1234);
    switch (op) {
    case 0: got = (DWORD)ShowScrollBar(hwnd, 1, TRUE); break;
    case 1: got = (DWORD)ShowScrollBar(hwnd, 1, FALSE); break;
    case 2: got = (DWORD)SetScrollRange(hwnd, 1, 0, 50, FALSE); break;
    case 3: got = (DWORD)SetScrollRange(hwnd, 1, 0, 0, FALSE); break;
    case 4: got = (DWORD)EnableScrollBar(hwnd, 1, 3); break;
    case 5: got = (DWORD)EnableScrollBar(hwnd, 1, 0); break;
    case 6: got = (DWORD)SetScrollPos(hwnd, 1, 3, FALSE); break;
    default: {
        INFO info;
        info.size = sizeof info;
        info.mask = 0x17;
        info.min = 0;
        info.max = 40;
        info.page = 4;
        info.pos = 7;
        info.track = 0;
        got = (DWORD)SetScrollInfo(hwnd, 1, &info, FALSE);
        break;
    }
    }
    error = GetLastError();
    put(" ");
    put(name);
    put(got == 0 ? "0" : got == 1 ? "1" : "+");
    put(error == 1234 ? "k" : error == 0 ? "z" : error == 1447 ? "n" : "?");
    put(((DWORD)GetWindowLongA(hwnd, -16) & WS_VSCROLL) ? "v" : "-");
}

static HWND made(void) {
    return CreateWindowExA(0, "SakeScrollClass", "", 0x00CF0000u, 100, 100, 200, 120, NULL, NULL, GetModuleHandleA(NULL), NULL);
}

void entry(void) {
    WNDCLASSA wc;
    int a, b, c;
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
    wc.class_name = "SakeScrollClass";
    RegisterClassA(&wc);
    act(made(), 0); /* 初めの呼び出しの最後のエラーはプロセスの用意のもの */
    put("\r\n");
    for (a = 0; a < OPS; a++) {
        for (b = 0; b < OPS; b++) {
            for (c = 0; c < OPS; c++) {
                HWND hwnd = made();
                act(hwnd, a);
                act(hwnd, b);
                act(hwnd, c);
                put("\r\n");
                DestroyWindow(hwnd);
            }
        }
    }
    ExitProcess(42);
}
