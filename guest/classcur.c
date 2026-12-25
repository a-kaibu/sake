/*
 * クラスのカーソルを使う WM_SETCURSOR の既定の処理 (user32)。体験版 4025 は IDC_ARROW のクラスのウィンドウで WM_SETCURSOR を
 * 既定の処理へ渡す。クラスのカーソルが有るものと無いものへ、当たりの番号ごとに、別のカーソル (IDC_WAIT) を今のカーソルにしてから
 * DefWindowProcA を呼び、答えと最後のエラー (前に 1234 にする) と、後のカーソルがクラスの・IDC_ARROW の・前のもののどれかを書く。
 */
#include "out.h"
#include "user.h"
#include "input.h"

IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI SetCursor(HCURSOR cursor);
IMPORT HCURSOR WINAPI GetCursor(void);

#define WM_SETCURSOR 0x0020u
#define MOVE 0x0200u
#define DOWN 0x0201u

#define MARK 1234u

static HCURSOR arrow;
static HCURSOR cross;
static HCURSOR wait;

static void hit(const char *name, HWND window, UINT hit_code, UINT message) {
    HCURSOR got;
    LRESULT result;
    DWORD error;
    SetCursor(wait);
    SetLastError(MARK);
    result = DefWindowProcA(window, WM_SETCURSOR, (WPARAM)window, (LPARAM)(message << 16 | (hit_code & 0xFFFFu)));
    error = GetLastError();
    got = GetCursor();
    put(name);
    put(" hit=");
    put_hex(hit_code);
    put(" message=");
    put_hex(message);
    put(" result=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(error);
    put(got == cross ? " cursor=class" : got == arrow ? " cursor=arrow" : got == wait ? " cursor=same" : got == NULL ? " cursor=none" : " cursor=other");
    put("\r\n");
}

static void all(const char *name, HCURSOR cursor) {
    WNDCLASSA wc;
    HWND window;
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = cursor;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = name;
    RegisterClassA(&wc);
    window = CreateWindowExA(0, name, name, 0x80000000u, 0, 0, 100, 100, NULL, NULL, wc.instance, NULL);
    hit(name, window, 1, MOVE);
    hit(name, window, 1, DOWN);
    hit(name, window, 1, 0);
    hit(name, window, 0, MOVE);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("classcur: start\r\n");
    arrow = LoadCursorA(NULL, (LPCSTR)32512);
    wait = LoadCursorA(NULL, (LPCSTR)32514);
    cross = LoadCursorA(NULL, (LPCSTR)32515);
    all("own", cross);
    all("none", NULL);
    put("classcur: end\r\n");
    ExitProcess(42);
}
