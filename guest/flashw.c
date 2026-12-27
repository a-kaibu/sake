/*
 * FlashWindow・FlashWindowEx・IsDialogMessageW・DrawIcon の、戻り値と最後のエラーと手続きが受けるメッセージ (user32)。
 *
 * - flash.*: 活性のウィンドウ a と活性でないウィンドウ b の点滅。呼んだ後の戻り値、受けた WM_NCACTIVATE などを書く。
 * - dialog.*: ダイアログのクラスでないウィンドウへの IsDialogMessageW。
 */
#include "out.h"
#include "user.h"
#include "input.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT BOOL WINAPI FlashWindow(HWND hwnd, BOOL invert);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetForegroundWindow(void);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT BOOL WINAPI IsDialogMessageW(HWND dialog, MSG *message);

typedef struct {
    UINT size;
    HWND hwnd;
    DWORD flags;
    UINT count;
    DWORD timeout;
} FLASH;

IMPORT BOOL WINAPI FlashWindowEx(FLASH *info);

#define MARK 1234u
#define WM_APP 0x8000u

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

static HWND create(const char *title) {
    HWND hwnd = CreateWindowExA(0, "flashw", title, 0x00CF0000u, 0, 0, 200, 100, NULL, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(hwnd, 5);
    return hwnd;
}

static void flashes(const char *which, HWND hwnd) {
    FLASH info;
    put(which);
    put("\r\n");
    line("  foreground", (DWORD)(GetForegroundWindow() == hwnd));
    line("  active", (DWORD)(GetActiveWindow() == hwnd));
    SetLastError(MARK);
    row("  on", (DWORD)FlashWindow(hwnd, TRUE));
    row("  on.again", (DWORD)FlashWindow(hwnd, TRUE));
    row("  on.third", (DWORD)FlashWindow(hwnd, TRUE));
    row("  off", (DWORD)FlashWindow(hwnd, FALSE));
    row("  off.again", (DWORD)FlashWindow(hwnd, FALSE));
    row("  on.after.off", (DWORD)FlashWindow(hwnd, TRUE));
    row("  off.after", (DWORD)FlashWindow(hwnd, FALSE));
    info.size = sizeof(info);
    info.hwnd = hwnd;
    info.flags = 3;
    info.count = 0;
    info.timeout = 0;
    row("  ex.all", (DWORD)FlashWindowEx(&info));
    row("  ex.active", (DWORD)(GetActiveWindow() == hwnd));
    info.flags = 0;
    row("  ex.stop", (DWORD)FlashWindowEx(&info));
    drain();
}

void entry(void) {
    WNDCLASSA wc = {0};
    HWND a, b;
    MSG m;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("flashw: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "flashw";
    RegisterClassA(&wc);
    b = create("b");
    take_last_input();
    a = create("a");
    drain();
    logging = 1;
    flashes("active", a);
    flashes("inactive", b);
    logging = 0;

    SetLastError(MARK);
    row("flash.null", (DWORD)FlashWindow(NULL, TRUE));
    row("flash.null.ex", (DWORD)FlashWindowEx(NULL));

    m.hwnd = a;
    m.message = WM_APP;
    m.wparam = 7;
    m.lparam = 0;
    logging = 1;
    row("dialog.own", (DWORD)IsDialogMessageW(a, &m));
    row("dialog.other", (DWORD)IsDialogMessageW(b, &m));
    m.hwnd = NULL;
    row("dialog.thread", (DWORD)IsDialogMessageW(a, &m));
    m.hwnd = a;
    row("dialog.null", (DWORD)IsDialogMessageW(NULL, &m));
    logging = 0;
    DestroyWindow(b);
    SetLastError(MARK);
    row("dialog.gone", (DWORD)IsDialogMessageW(b, &m));
    put("flashw: end\r\n");
    ExitProcess(42);
}
