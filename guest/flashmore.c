/*
 * FlashWindowEx の誤った引数、点滅の途中の呼び直し・FlashWindow・活性替え・前面の出入り、既定の間隔、別のスレッドのウィンドウ (user32)。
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
    HWND hwnd = CreateWindowExA(0, "flashmore", title, 0x00CF0000u, 0, 0, 200, 100, NULL, NULL, GetModuleHandleA(NULL), NULL);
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
    SetActiveWindow(a);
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

static void during(const char *name, DWORD flags, UINT count) {
    setup();
    put(name);
    put("\r\n");
    ex("  first", a, flags, count, 50);
}

static void after(void) {
    ex("  stop", a, 0, 0, 0);
    pump(100);
    row("  flash.after", (DWORD)FlashWindow(a, TRUE));
    done();
}

void entry(void) {
    WNDCLASSA wc = {0};
    FLASH info;
    HANDLE thread;
    DWORD id;
    DWORD i, start, gap;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("flashmore: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "flashmore";
    RegisterClassA(&wc);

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

    for (i = 0; i < 3; i++) {
        during("tray.zero", 2, 0);
        pump(100);
        ex("  second", a, 2, 0, 50);
        ex("  third", a, 2, 0, 50);
        after();
    }

    during("recount", 1, 3);
    pump_until(2, 450);
    put("  second\r\n");
    ex("  second", a, 1, 1, 50);
    pump_until(7, 450);
    after();

    during("plain.while", 5, 0);
    pump_until(2, 450);
    put("  plain\r\n");
    row("  plain", (DWORD)FlashWindow(a, TRUE));
    pump_until(4, 450);
    after();

    during("activate.while", 1, 3);
    pump_until(1, 450);
    put("  activate\r\n");
    SetActiveWindow(b);
    pump_until(7, 450);
    after();

    during("interval", 1, 1);
    after();

    setup();
    put("interval\r\n");
    ex("  first", a, 1, 1, 0);
    start = GetTickCount();
    pump_until(1, 2000);
    gap = GetTickCount() - start;
    line("  one", (DWORD)(gap > 400 && gap < 700));
    pump_until(1, 2000);
    gap = GetTickCount() - start;
    line("  two", (DWORD)(gap > 900 && gap < 1300));
    after();

    setup();
    put("background\r\n");
    SetForegroundWindow(GetDesktopWindow());
    pump(100);
    ex("  nofg", a, 13, 0, 50);
    pump_until(5, 2000);
    put("  front\r\n");
    take_last_input();
    SetForegroundWindow(a);
    pump_until(7, 450);
    after();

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
    logging = 0;
    put("flashmore: end\r\n");
    ExitProcess(42);
}
