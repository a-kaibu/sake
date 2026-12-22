/*
 * 入力の追加の語 (user32 の SendInput の dwExtraInfo と GetMessageExtraInfo)。
 *
 * 前面の WS_POPUP へキー・マウスの動き・ボタンを、それぞれ違う追加の語で入れ、番号の範囲で一つずつ取り出した後の GetMessageExtraInfo を書く。
 * 取り除かずに見た後、SetMessageExtraInfo の後、投函したメッセージの後も。
 */
#include "wintree.h"
#include "input.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT LONG WINAPI GetMessageExtraInfo(void);
IMPORT LONG WINAPI SetMessageExtraInfo(LONG value);
IMPORT void WINAPI Sleep(DWORD ms);

static HWND win;

static void send(DWORD type, DWORD a, DWORD flags, DWORD extra) {
    INPUT input;
    if (GetForegroundWindow() != win) {
        put("guard: not foreground, nothing sent\r\n");
        ExitProcess(3);
    }
    input.type = type;
    if (type == INPUT_MOUSE) {
        input.u.mi.dx = (LONG)a;
        input.u.mi.dy = (LONG)a;
        input.u.mi.mouse_data = 0;
        input.u.mi.flags = flags;
        input.u.mi.time = 0;
        input.u.mi.extra = extra;
    } else {
        input.u.ki.vk = (WORD)a;
        input.u.ki.scan = 0;
        input.u.ki.flags = flags;
        input.u.ki.time = 0;
        input.u.ki.extra = extra;
    }
    SendInput(1, &input, sizeof input);
    Sleep(60);
}

static void take(const char *name, UINT first, UINT last, UINT how) {
    MSG m;
    m.message = 0;
    PeekMessageA(&m, NULL, first, last, how);
    put(name);
    put(" message=");
    put_hex(m.message);
    put(" extra=");
    put_hex((DWORD)GetMessageExtraInfo());
    put("\r\n");
}

void entry(void) {
    MSG m;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    plant();
    put("inputextra: start\r\n");
    take_last_input();
    win = CreateWindowExA(0, "SakeTreeClass", "", WS_POPUP, 0, 0, 300, 300, NULL, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(win, 5);
    SetForegroundWindow(win);
    Sleep(300);
    send(INPUT_MOUSE, 50, 0x8001, 0x70);
    while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&m);
    }
    send(INPUT_KEYBOARD, 0x7C, 0, 0x71);
    take("key.look", 0x100, 0x101, PM_NOREMOVE);
    SetMessageExtraInfo(0x1234);
    take("key.set", 0x600, 0x601, PM_REMOVE);
    take("key.take", 0x100, 0x101, PM_REMOVE);
    send(INPUT_KEYBOARD, 0x7C, KEYEVENTF_KEYUP, 0x72);
    take("key.up", 0x100, 0x101, PM_REMOVE);
    send(INPUT_MOUSE, 500, 0x8001, 0x73);
    take("move", 0x200, 0x200, PM_REMOVE);
    send(INPUT_MOUSE, 0, MOUSEEVENTF_LEFTDOWN, 0x74);
    take("down", 0x201, 0x20E, PM_REMOVE);
    send(INPUT_MOUSE, 0, MOUSEEVENTF_LEFTUP, 0x75);
    take("up", 0x201, 0x20E, PM_REMOVE);
    PostMessageA(win, 0x401, 0, 0);
    take("post", 0x401, 0x401, PM_REMOVE);
    leave_keyboard_last();
    put("inputextra: end\r\n");
    ExitProcess(42);
}
