/*
 * 小さいウィンドウの API (user32): MessageBeep、FlashWindow、LockWindowUpdate、RegisterHotKey と UnregisterHotKey。
 *
 * 呼び出しごとに、受けたメッセージ、答え、最後のエラーを書く。a は前面の重なるウィンドウ、b は隠れたポップアップ。
 */
#include "out.h"
#include "user.h"
#include "input.h"

IMPORT BOOL WINAPI MessageBeep(UINT type);
IMPORT BOOL WINAPI FlashWindow(HWND hwnd, BOOL invert);
IMPORT BOOL WINAPI LockWindowUpdate(HWND hwnd);
IMPORT BOOL WINAPI RegisterHotKey(HWND hwnd, int id, UINT modifiers, UINT key);
IMPORT BOOL WINAPI UnregisterHotKey(HWND hwnd, int id);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);

#define MARK 1234u

static BOOL watching;
static HWND a, b;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (watching && msg != 0x7Fu) {
        put(" ");
        put(hwnd == a ? "a" : "b");
        put(":");
        put_hex(msg);
        put("(");
        put_hex((DWORD)wparam);
        put(")");
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void call(const char *what) {
    put(what);
    put(":");
    watching = TRUE;
    SetLastError(MARK);
}

static void answered(BOOL got) {
    DWORD error = GetLastError();
    watching = FALSE;
    put(got ? " = 1 " : " = 0 ");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc = {0};
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "Small";
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("smallwin: start\r\n");
    RegisterClassA(&wc);
    take_last_input();
    a = CreateWindowExA(0, "Small", "a", 0x00CF0000u, 10, 10, 120, 90, NULL, NULL, wc.instance, NULL);
    ShowWindow(a, 5);
    SetForegroundWindow(a);
    b = CreateWindowExA(0, "Small", "b", 0x80000000u, 10, 10, 120, 90, NULL, NULL, wc.instance, NULL);

    call("beep.ok");
    answered(MessageBeep(0));
    call("beep.simple");
    answered(MessageBeep(0xFFFFFFFFu));
    call("beep.icon");
    answered(MessageBeep(0x10u));
    call("beep.unknown");
    answered(MessageBeep(0x7Bu));

    call("flash.active.on");
    answered(FlashWindow(a, TRUE));
    call("flash.active.again");
    answered(FlashWindow(a, TRUE));
    call("flash.active.off");
    answered(FlashWindow(a, FALSE));
    call("flash.hidden.on");
    answered(FlashWindow(b, TRUE));
    call("flash.hidden.off");
    answered(FlashWindow(b, FALSE));

    call("lock.a");
    answered(LockWindowUpdate(a));
    call("lock.a.again");
    answered(LockWindowUpdate(a));
    call("lock.b.while.a");
    answered(LockWindowUpdate(b));
    call("unlock");
    answered(LockWindowUpdate(NULL));
    call("unlock.again");
    answered(LockWindowUpdate(NULL));
    call("lock.b");
    answered(LockWindowUpdate(b));
    call("unlock.b");
    answered(LockWindowUpdate(NULL));

    call("hotkey.register");
    answered(RegisterHotKey(a, 1, 0x0006u, 'Q'));
    call("hotkey.same.id");
    answered(RegisterHotKey(a, 1, 0x0006u, 'W'));
    call("hotkey.same.keys");
    answered(RegisterHotKey(a, 2, 0x0006u, 'W'));
    call("hotkey.thread");
    answered(RegisterHotKey(NULL, 3, 0x0006u, 'E'));
    call("hotkey.unregister");
    answered(UnregisterHotKey(a, 1));
    call("hotkey.unregister.again");
    answered(UnregisterHotKey(a, 1));
    call("hotkey.unregister.other");
    answered(UnregisterHotKey(a, 2));
    call("hotkey.unregister.thread");
    answered(UnregisterHotKey(NULL, 3));
    put("smallwin: end\r\n");
    ExitProcess(42);
}
