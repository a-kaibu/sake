/*
 * FlashWindow(FALSE) と FlashWindowEx を混ぜた呼び出し、回数とタイマーの指定の無い呼び直し、FLASHW_TIMER の無い FLASHW_TIMERNOFG (user32)。
 *
 * 前面で活性のウィンドウ a と活性でないウィンドウ b を、場合ごとに作り直す。呼び出しごとの戻り値と最後のエラーと、呼び出しの中と
 * その後の取り出しで受けた WM_NCACTIVATE の wparam を書く。
 */
#include "out.h"
#include "user.h"
#include "input.h"

typedef struct {
    UINT size;
    HWND hwnd;
    DWORD flags;
    UINT count;
    DWORD timeout;
} FLASH;

IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT DWORD WINAPI GetTickCount(void);
IMPORT void WINAPI Sleep(DWORD ms);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT BOOL WINAPI FlashWindow(HWND hwnd, BOOL invert);
IMPORT BOOL WINAPI FlashWindowEx(FLASH *info);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT HWND WINAPI SetActiveWindow(HWND hwnd);

#define MARK 1234u

static int logging;
static int seen;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && msg == 0x86u) {
        line("  nc", (DWORD)wparam);
        seen++;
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

static void pump(DWORD time) {
    DWORD start = GetTickCount();
    MSG m;
    do {
        while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&m);
        }
        Sleep(5);
    } while (GetTickCount() - start < time);
    SetLastError(MARK);
}

/* 知らせが `count` 本になるか `time` が過ぎるまで取り出す (止まらない点滅の本数を時刻によらず決める)。 */
static void pump_until(int count, DWORD time) {
    DWORD start = GetTickCount();
    MSG m;
    seen = 0;
    do {
        while (seen < count && PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&m);
        }
        Sleep(5);
    } while (seen < count && GetTickCount() - start < time);
    SetLastError(MARK);
}

static HWND create(const char *title, int show) {
    HWND hwnd = CreateWindowExA(0, "flashoff", title, 0x00CF0000u, 0, 0, 200, 100, NULL, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(hwnd, show);
    return hwnd;
}

static HWND a, b;

static void setup(void) {
    take_last_input();
    a = create("a", 5);
    SetForegroundWindow(a);
    b = create("b", 8);
    pump(100);
    SetLastError(MARK);
    logging = 1;
}

static void done(void) {
    logging = 0;
    DestroyWindow(b);
    DestroyWindow(a);
    pump(50);
}

static void ex(const char *name, HWND hwnd, DWORD flags, UINT count, DWORD timeout) {
    FLASH info;
    info.size = sizeof(info);
    info.hwnd = hwnd;
    info.flags = flags;
    info.count = count;
    info.timeout = timeout;
    row(name, (DWORD)FlashWindowEx(&info));
}

static void after(void) {
    ex("  stop", a, 0, 0, 0);
    pump(100);
    row("  flash.after", (DWORD)FlashWindow(a, TRUE));
    done();
}

void entry(void) {
    static const DWORD ALONE[] = {8, 9, 10, 11};
    WNDCLASSA wc = {0};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("flashoff: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "flashoff";
    RegisterClassA(&wc);

    setup();
    put("doused\r\n");
    row("  off", (DWORD)FlashWindow(a, FALSE));
    ex("  all", a, 3, 0, 0);
    after();

    setup();
    put("off.after\r\n");
    ex("  all", a, 3, 0, 0);
    row("  off", (DWORD)FlashWindow(a, FALSE));
    after();

    setup();
    put("off.while\r\n");
    ex("  first", a, 5, 0, 50);
    pump_until(2, 450);
    row("  off", (DWORD)FlashWindow(a, FALSE));
    pump_until(4, 450);
    after();

    setup();
    put("zero.while\r\n");
    ex("  first", a, 1, 3, 50);
    pump_until(2, 450);
    ex("  zero", a, 1, 0, 50);
    pump_until(7, 450);
    after();

    for (i = 0; i < sizeof(ALONE) / sizeof(ALONE[0]); i++) {
        setup();
        line("alone", ALONE[i]);
        ex("  call", a, ALONE[i], 3, 50);
        pump_until(7, 450);
        ex("  again", a, ALONE[i], 0, 50);
        pump_until(7, 450);
        after();
    }
    put("flashoff: end\r\n");
    ExitProcess(42);
}
