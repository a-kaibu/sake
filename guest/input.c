/*
 * 入力の縦断シナリオ (C4): 見えるポップアップを前面にしてフォーカスを与え、SendInput で
 * キー (仮想キー、Shift との組み合わせ、Unicode の文字) とマウス (ボタン、ホイール) を送り、
 * ウィンドウの手続きと取り出したメッセージ、キーの状態 (GetKeyState・GetAsyncKeyState)、
 * TranslateMessage が作る文字を書く。
 *
 * ウィンドウの手続きは受け取った全てのメッセージを書く。ハンドルとポインタの引数は値を書かず、
 * このウィンドウか・0 か・それ以外かだけを書く。時刻も書かない。
 */
#include "out.h"
#include "input.h"

static HWND window;
static HANDLE idle;

static void put_handle(const char *name, DWORD value) {
    put(name);
    put(value == 0 ? "=0" : value == (DWORD)window ? "=self" : "=other");
}

static void put_point(const char *name, LPARAM lparam) {
    put(name);
    put("=");
    put_hex((DWORD)(short)(lparam & 0xFFFF));
    put(",");
    put_hex((DWORD)(short)((lparam >> 16) & 0xFFFF));
}

static void key_state(void) {
    put(" shift=");
    put_hex((DWORD)(WORD)GetKeyState(0x10));
    put(" a=");
    put_hex((DWORD)(WORD)GetKeyState(0x41));
    put(" lbutton=");
    put_hex((DWORD)(WORD)GetKeyState(0x01));
}

static void message(const char *where, UINT msg, WPARAM wparam, LPARAM lparam) {
    put(where);
    put(" msg=");
    put_hex(msg);
    if (msg >= WM_KEYFIRST && msg <= WM_KEYLAST) {
        put(" wparam=");
        put_hex(wparam);
        put(" lparam=");
        put_hex((DWORD)lparam);
        key_state();
    } else if (msg >= WM_MOUSEFIRST && msg <= WM_MOUSELAST) {
        put(" wparam=");
        put_hex(wparam);
        put_point(" at", lparam);
        key_state();
    } else {
        switch (msg) {
        case WM_SETFOCUS:
        case WM_KILLFOCUS:
            put_handle(" wparam", wparam);
            put(" lparam=");
            put_hex((DWORD)lparam);
            break;
        default:
            put(" wparam=");
            put_hex(wparam);
            break;
        }
    }
    put("\r\n");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    message("proc", msg, wparam, lparam);
    if (msg == WM_DESTROY) {
        PostQuitMessage(7);
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 入力が届くのを待ってから、列のメッセージを全て取り出して配る。 */
static void pump(const char *phase) {
    MSG msg;
    WaitForSingleObject(idle, 200);
    put(phase);
    put("\r\n");
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        put("get");
        put_handle(" hwnd", (DWORD)msg.hwnd);
        put(" msg=");
        put_hex(msg.message);
        put(" pt=");
        put_hex((DWORD)msg.pt.x);
        put(",");
        put_hex((DWORD)msg.pt.y);
        put("\r\n");
        line("translate", (DWORD)TranslateMessage(&msg));
        DispatchMessageA(&msg);
    }
}

static void key(INPUT *input, WORD vk, WORD scan, DWORD flags) {
    input->type = INPUT_KEYBOARD;
    input->u.ki.vk = vk;
    input->u.ki.scan = scan;
    input->u.ki.flags = flags;
    input->u.ki.time = 0;
    input->u.ki.extra = 0;
}

static void mouse(INPUT *input, DWORD flags, DWORD data) {
    input->type = INPUT_MOUSE;
    input->u.mi.dx = 0;
    input->u.mi.dy = 0;
    input->u.mi.mouse_data = data;
    input->u.mi.flags = flags;
    input->u.mi.time = 0;
    input->u.mi.extra = 0;
}

void entry(void) {
    WNDCLASSA wc = {0};
    static INPUT inputs[8];
    POINT cursor;
    MSG msg;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    put("input: start\r\n");
    line("sizeof.input", sizeof(INPUT));

    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeInput";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeInput", "input", WS_POPUP, 100, 100, 200, 150, NULL, NULL, wc.instance, NULL);
    line("window", window != NULL);

    line("show", (DWORD)ShowWindow(window, SW_SHOW));
    pump("after.show");
    line("foreground", (DWORD)SetForegroundWindow(window));
    pump("after.foreground");
    put_handle("focus.before", (DWORD)GetFocus());
    put("\r\n");
    put_handle("focus.set", (DWORD)SetFocus(window));
    put("\r\n");
    put_handle("focus.after", (DWORD)GetFocus());
    put("\r\n");
    put_handle("foreground.window", (DWORD)GetForegroundWindow());
    put("\r\n");
    pump("after.focus");

    line("cursor.set", (DWORD)SetCursorPos(150, 160));
    line("cursor.get", (DWORD)GetCursorPos(&cursor));
    line("cursor.x", (DWORD)cursor.x);
    line("cursor.y", (DWORD)cursor.y);
    pump("after.cursor");

    key(&inputs[0], 0x41, 0x1E, 0);
    key(&inputs[1], 0x41, 0x1E, KEYEVENTF_KEYUP);
    line("send.a", SendInput(2, inputs, sizeof(INPUT)));
    pump("after.a");

    key(&inputs[0], 0x10, 0x2A, 0);
    key(&inputs[1], 0x41, 0x1E, 0);
    key(&inputs[2], 0x41, 0x1E, 0);
    key(&inputs[3], 0x41, 0x1E, KEYEVENTF_KEYUP);
    line("send.shift_a", SendInput(4, inputs, sizeof(INPUT)));
    pump("after.shift_a");
    line("async.shift", (DWORD)(WORD)GetAsyncKeyState(0x10));
    key(&inputs[0], 0x10, 0x2A, KEYEVENTF_KEYUP);
    line("send.shift_up", SendInput(1, inputs, sizeof(INPUT)));
    pump("after.shift_up");
    line("async.shift", (DWORD)(WORD)GetAsyncKeyState(0x10));

    key(&inputs[0], 0x2E, 0x53, KEYEVENTF_EXTENDEDKEY);
    key(&inputs[1], 0x2E, 0x53, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP);
    line("send.delete", SendInput(2, inputs, sizeof(INPUT)));
    pump("after.delete");

    key(&inputs[0], 0, 'x', KEYEVENTF_UNICODE);
    key(&inputs[1], 0, 'x', KEYEVENTF_UNICODE | KEYEVENTF_KEYUP);
    key(&inputs[2], 0, 0x3042, KEYEVENTF_UNICODE);
    key(&inputs[3], 0, 0x3042, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP);
    line("send.unicode", SendInput(4, inputs, sizeof(INPUT)));
    pump("after.unicode");

    mouse(&inputs[0], MOUSEEVENTF_LEFTDOWN, 0);
    mouse(&inputs[1], MOUSEEVENTF_LEFTUP, 0);
    line("send.left", SendInput(2, inputs, sizeof(INPUT)));
    pump("after.left");
    mouse(&inputs[0], MOUSEEVENTF_RIGHTDOWN, 0);
    mouse(&inputs[1], MOUSEEVENTF_RIGHTUP, 0);
    mouse(&inputs[2], MOUSEEVENTF_WHEEL, (DWORD)-120);
    line("send.right_wheel", SendInput(3, inputs, sizeof(INPUT)));
    pump("after.right_wheel");

    line("send.bad_size", SendInput(1, inputs, sizeof(INPUT) - 1));
    line("send.bad_size.error", GetLastError());
    line("send.none", SendInput(0, inputs, sizeof(INPUT)));
    line("send.none.error", GetLastError());

    line("destroy", (DWORD)DestroyWindow(window));
    while (GetMessageA(&msg, NULL, 0, 0)) {
        DispatchMessageA(&msg);
    }
    line("quit", msg.wparam);
    line("unregister", (DWORD)UnregisterClassA("SakeInput", wc.instance));
    put("input: done\r\n");
    ExitProcess(42);
}
