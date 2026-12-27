/*
 * FlashWindowEx の旗と回数、FlashWindow の途中の活性替え、別のスレッドのウィンドウの点滅 (user32)。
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

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && msg == 0x86u) {
        line("  nc", (DWORD)wparam);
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
}

static HWND create(const char *title, int show) {
    HWND hwnd = CreateWindowExA(0, "flashex", title, 0x00CF0000u, 0, 0, 200, 100, NULL, NULL, GetModuleHandleA(NULL), NULL);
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

/* 旗 `flags`・回数 `count` の FlashWindowEx の後、時間を置き、止める。 */
static void flags_case(DWORD flags, UINT count, int inactive) {
    HWND hwnd;
    setup();
    hwnd = inactive ? b : a;
    line("case.flags", flags);
    line("case.count", count);
    line("case.inactive", (DWORD)inactive);
    ex("  call", hwnd, flags, count, 50);
    put("  wait\r\n");
    pump(600);
    ex("  again", hwnd, flags, count, 50);
    pump(600);
    ex("  stop", hwnd, 0, 0, 0);
    pump(200);
    row("  flash.after", (DWORD)FlashWindow(hwnd, TRUE));
    done();
}

static HWND other;
static HANDLE ready;

static DWORD WINAPI owner(LPVOID parameter) {
    MSG m;
    (void)parameter;
    other = create("c", 8);
    SetEvent(ready);
    while (GetMessageA(&m, NULL, 0, 0) > 0) {
        DispatchMessageA(&m);
    }
    return 0;
}

static const DWORD FLAGS[] = {1, 2, 3, 4, 5, 6, 7, 12, 13, 14, 15, 0x10, 0x80000000u};
static const UINT COUNTS[] = {0, 1, 3};

void entry(void) {
    WNDCLASSA wc = {0};
    FLASH info;
    HANDLE thread;
    DWORD id;
    DWORD i, j, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("flashex: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "flashex";
    RegisterClassA(&wc);
    for (i = 0; i < sizeof(FLAGS) / sizeof(FLAGS[0]); i++) {
        for (j = 0; j < sizeof(COUNTS) / sizeof(COUNTS[0]); j++) {
            for (k = 0; k < 2; k++) {
                flags_case(FLAGS[i], COUNTS[j], (int)k);
            }
        }
    }
    setup();
    info.size = 4;
    info.hwnd = a;
    info.flags = 3;
    info.count = 0;
    info.timeout = 0;
    row("bad.size", (DWORD)FlashWindowEx(&info));
    row("bad.null", (DWORD)FlashWindowEx(NULL));
    ex("bad.window", NULL, 3, 0, 0);
    done();

    setup();
    put("activation\r\n");
    row("  a.on", (DWORD)FlashWindow(a, TRUE));
    SetActiveWindow(b);
    pump(100);
    row("  a.on", (DWORD)FlashWindow(a, TRUE));
    row("  a.on", (DWORD)FlashWindow(a, TRUE));
    row("  a.on", (DWORD)FlashWindow(a, TRUE));
    row("  b.on", (DWORD)FlashWindow(b, TRUE));
    SetActiveWindow(a);
    pump(100);
    row("  a.on", (DWORD)FlashWindow(a, TRUE));
    row("  b.on", (DWORD)FlashWindow(b, TRUE));
    row("  a.off", (DWORD)FlashWindow(a, FALSE));
    row("  b.off", (DWORD)FlashWindow(b, FALSE));
    done();

    setup();
    put("thread\r\n");
    ready = CreateEventA(NULL, FALSE, FALSE, NULL);
    thread = CreateThread(NULL, 0, owner, NULL, 0, &id);
    WaitForSingleObject(ready, 0xFFFFFFFFu);
    pump(100);
    SetLastError(MARK);
    row("  c.on", (DWORD)FlashWindow(other, TRUE));
    row("  c.on", (DWORD)FlashWindow(other, TRUE));
    row("  c.on", (DWORD)FlashWindow(other, TRUE));
    ex("  c.all", other, 3, 0, 0);
    ex("  c.stop", other, 0, 0, 0);
    CloseHandle(thread);
    done();
    put("flashex: end\r\n");
    ExitProcess(42);
}
