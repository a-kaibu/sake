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
static int seen;
static int SILENT;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && msg == 0x86u) {
        line("  nc", (DWORD)wparam);
        seen++;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void row(const char *name, DWORD value) {
    DWORD error = GetLastError();
    if (SILENT) {
        SetLastError(MARK);
        return;
    }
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
    HWND hwnd = CreateWindowExA(0, "flashex2", title, 0x00CF0000u, 0, 0, 200, 100, NULL, NULL, GetModuleHandleA(NULL), NULL);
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
    /* 回数の無い止まらない点滅は五打ち、回数のある点滅は終わるまで待つ。 */
    pump_until(count == 0 ? 5 : 7, count == 0 ? 2000 : 600);
    put("  called\r\n");
    /* タスクバーだけの止まらない点滅は知らせが無く、呼んだときに点いているかは打った数で決まる。 */
    if (flags == 6 && count == 0) {
        SILENT = 1;
    }
    ex("  again", hwnd, flags, count, 50);
    pump_until(count == 0 ? 5 : 7, count == 0 ? 2000 : 600);
    ex("  stop", hwnd, 0, 0, 0);
    SILENT = 0;
    pump(100);
    row("  flash.after", (DWORD)FlashWindow(hwnd, TRUE));
    done();
}

static const DWORD FLAGS[] = {7, 12, 13, 14, 15, 0x10};
static const UINT COUNTS[] = {0, 1, 3};

void entry(void) {
    WNDCLASSA wc = {0};
    DWORD i, j, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("flashex2: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "flashex2";
    RegisterClassA(&wc);
    for (i = 0; i < sizeof(FLAGS) / sizeof(FLAGS[0]); i++) {
        for (j = 0; j < sizeof(COUNTS) / sizeof(COUNTS[0]); j++) {
            for (k = 0; k < 2; k++) {
                flags_case(FLAGS[i], COUNTS[j], (int)k);
            }
        }
    }
    put("flashex2: end\r\n");
    ExitProcess(42);
}
