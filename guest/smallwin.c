/*
 * 小さいウィンドウの API (user32): FlashWindow、RegisterHotKey と UnregisterHotKey と、押したキーの WM_HOTKEY。
 *
 * 呼び出しごとに、受けたメッセージ、答え、最後のエラーを書く。a は前面の重なるウィンドウ、b は隠れたポップアップ。
 */
#include "out.h"
#include "user.h"
#include "input.h"

IMPORT BOOL WINAPI FlashWindow(HWND hwnd, BOOL invert);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT BOOL WINAPI RegisterHotKey(HWND hwnd, int id, UINT modifiers, UINT key);
IMPORT BOOL WINAPI UnregisterHotKey(HWND hwnd, int id);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT UINT WINAPI SendInput(UINT count, const INPUT *inputs, int size);

#define MARK 1234u
#define VK_SHIFT_ 0x10u
#define VK_CONTROL_ 0x11u
#define VK_F8_ 0x77u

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

/* 積まれたメッセージを配り、キーと WM_HOTKEY を書く。 */
static void drain(void) {
    MSG msg;
    int left = 64;
    while (left > 0 && PeekMessageA(&msg, NULL, 0, 0, 1)) {
        left--;
        if (msg.message == 0x312u || (msg.message >= 0x100u && msg.message <= 0x109u)) {
            put(" got ");
            put(msg.hwnd == a ? "a" : (msg.hwnd == b ? "b" : "-"));
            put(":");
            put_hex(msg.message);
            put("(");
            put_hex((DWORD)msg.wparam);
            put(",");
            put_hex((DWORD)msg.lparam);
            put(")");
        }
        DispatchMessageA(&msg);
    }
}

static void key(INPUT *input, WORD vk, DWORD flags) {
    INPUT blank = {0};
    *input = blank;
    input->type = INPUT_KEYBOARD;
    input->u.ki.vk = vk;
    input->u.ki.flags = flags;
}

/* `first` と `second` (0 なら無し) を押しながら `vk` を二度打ちせず一回打つ。 */
static void press(WORD first, WORD second, WORD vk, const char *what) {
    INPUT inputs[6];
    UINT count = 0;
    key(&inputs[count++], first, 0);
    if (second != 0) {
        key(&inputs[count++], second, 0);
    }
    key(&inputs[count++], vk, 0);
    key(&inputs[count++], vk, KEYEVENTF_KEYUP);
    if (second != 0) {
        key(&inputs[count++], second, KEYEVENTF_KEYUP);
    }
    key(&inputs[count++], first, KEYEVENTF_KEYUP);
    put(what);
    put(":");
    watching = FALSE;
    SendInput(count, inputs, sizeof(INPUT));
    Sleep(100);
    drain();
    put("\r\n");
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

    call("flash.a.0");
    answered(FlashWindow(a, TRUE));
    drain();
    call("flash.a.1");
    answered(FlashWindow(a, TRUE));
    drain();
    call("flash.a.2");
    answered(FlashWindow(a, TRUE));
    drain();
    call("flash.a.3");
    answered(FlashWindow(a, FALSE));
    drain();
    call("flash.a.4");
    answered(FlashWindow(a, FALSE));
    drain();
    call("flash.a.5");
    answered(FlashWindow(a, TRUE));
    drain();
    call("flash.a.6");
    answered(FlashWindow(a, FALSE));
    drain();
    call("flash.a.7");
    answered(FlashWindow(a, TRUE));
    drain();
    call("flash.b.0");
    answered(FlashWindow(b, TRUE));
    drain();
    call("flash.b.1");
    answered(FlashWindow(b, TRUE));
    drain();
    call("flash.b.2");
    answered(FlashWindow(b, TRUE));
    drain();
    call("flash.b.3");
    answered(FlashWindow(b, FALSE));
    drain();
    call("flash.b.4");
    answered(FlashWindow(b, FALSE));
    drain();
    call("flash.b.5");
    answered(FlashWindow(b, TRUE));
    drain();
    call("flash.b.6");
    answered(FlashWindow(b, FALSE));
    drain();
    call("flash.b.7");
    answered(FlashWindow(b, TRUE));
    drain();

    call("hotkey.register");
    answered(RegisterHotKey(a, 1, 0x0006u, 'Q'));
    call("hotkey.same.id");
    answered(RegisterHotKey(a, 1, 0x0006u, 'W'));
    call("hotkey.same.keys");
    answered(RegisterHotKey(a, 2, 0x0006u, 'W'));
    call("hotkey.thread");
    answered(RegisterHotKey(NULL, 3, 0x0006u, 'E'));
    call("hotkey.old.keys");
    answered(RegisterHotKey(a, 4, 0x0006u, 'Q'));
    call("hotkey.shift");
    answered(RegisterHotKey(a, 5, 0x0004u, VK_F8_));
    call("hotkey.thread.repeat");
    answered(RegisterHotKey(NULL, 6, 0x4002u, 'R'));
    press(VK_CONTROL_, VK_SHIFT_, 'W', "press.w");
    press(VK_CONTROL_, VK_SHIFT_, 'Q', "press.q");
    press(VK_CONTROL_, VK_SHIFT_, 'E', "press.e");
    press(VK_SHIFT_, 0, VK_F8_, "press.f8");
    press(VK_CONTROL_, VK_SHIFT_, VK_F8_, "press.f8.ctrl");
    press(VK_CONTROL_, 0, 'R', "press.r");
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
