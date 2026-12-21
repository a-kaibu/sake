/*
 * DirectInput 8 のキーボードの状態と前面 (体験版 e155、NeXAS の使い方): 協調レベル DISCL_NONEXCLUSIVE | DISCL_FOREGROUND の
 * 装置を前面のウィンドウで取得し、SendInput で押したキーごとに GetDeviceState の変わった番号 (DIK_*) を書く。続けて、同じ
 * プロセスの別のスレッドのウィンドウへ前面を移したときの GetDeviceState と Acquire、戻してから取り直したとき、キーを押したまま
 * 取得したとき、DISCL_BACKGROUND の装置と協調レベルを据えていない装置が前面を失っても続くかを書く。
 *
 * キーを送る前に、前面がこのプロセスのウィンドウであることを毎回確かめ、違えば送らずに終える (人の使う機械で動かしても、
 * 他のアプリへキーを送らない)。
 */
#include "out.h"
#include "input.h"
#include "dinput.h"

typedef struct {
    const char *name;
    WORD vk;
    WORD scan;
    DWORD flags;
    DWORD presses;
} KEYCASE;

static const KEYCASE keys[] = {
    {"escape", 0x1B, 0x01, 0, 1},
    {"one", 0x31, 0x02, 0, 1},
    {"a", 0x41, 0x1E, 0, 1},
    {"return", 0x0D, 0x1C, 0, 1},
    {"left_control", 0xA2, 0x1D, 0, 1},
    {"left_shift", 0xA0, 0x2A, 0, 1},
    {"right_shift", 0xA1, 0x36, 0, 1},
    {"right_control", 0xA3, 0x1D, KEYEVENTF_EXTENDEDKEY, 1},
    {"space", 0x20, 0x39, 0, 1},
    {"f5", 0x74, 0x3F, 0, 1},
    {"f24", 0x87, 0x76, 0, 1},
    {"numpad_8", 0x68, 0x48, 0, 1},
    {"numpad_enter", 0x0D, 0x1C, KEYEVENTF_EXTENDEDKEY, 1},
    {"up", 0x26, 0x48, KEYEVENTF_EXTENDEDKEY, 1},
    {"left", 0x25, 0x4B, KEYEVENTF_EXTENDEDKEY, 1},
    {"right", 0x27, 0x4D, KEYEVENTF_EXTENDEDKEY, 1},
    {"down", 0x28, 0x50, KEYEVENTF_EXTENDEDKEY, 1},
    {"delete", 0x2E, 0x53, KEYEVENTF_EXTENDEDKEY, 1},
    {"num_lock", 0x90, 0x45, KEYEVENTF_EXTENDEDKEY, 2},
    {"pause", 0x13, 0x45, 0, 1},
    {"caps_lock", 0x14, 0x3A, 0, 2},
    {"vk_without_scan", 0x42, 0x00, 0, 1},
};

static OBJECTFORMAT objects[256];
static DATAFORMAT keyboard_format;
static BYTE state[256];
static HWND window;
static HWND peer;
static HANDLE idle;
static volatile LONG asked;
static volatile LONG answered;
static DWORD peer_result;

/* 活性でなくなるメッセージの手続きの中で状態を読む装置。NULL なら読まない。 */
static void *watched;

static void show_state(const char *name, void *device);

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (watched != NULL && hwnd == window && (wparam & 0xFFFFu) == 0 && (msg == WM_NCACTIVATE || msg == WM_ACTIVATE)) {
        show_state(msg == WM_ACTIVATE ? "lost.state.activate" : "lost.state.ncactivate", watched);
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 入力とフックの配達を待ち、届いたメッセージを配る。 */
static void settle(void) {
    MSG msg;
    int i;
    for (i = 0; i < 5; i++) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&msg);
        }
        WaitForSingleObject(idle, 10);
    }
}

static void result(const char *name, HRESULT hr) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void acquire(const char *name, void *device) {
    SetLastError(MARK);
    result(name, SLOT(device, 7, PLAIN)(device));
}

static void show_state(const char *name, void *device) {
    DWORD i;
    HRESULT hr;
    for (i = 0; i < sizeof state; i++) {
        state[i] = 0x55;
    }
    SetLastError(MARK);
    hr = SLOT(device, 9, GETSTATE)(device, sizeof state, state);
    result(name, hr);
    if (hr != 0) {
        line("  kept", state[0] == 0x55 && state[255] == 0x55);
        return;
    }
    for (i = 0; i < sizeof state; i++) {
        if (state[i] != 0) {
            put("  key ");
            put_hex(i);
            put("=");
            put_hex(state[i]);
            put("\r\n");
        }
    }
}

static void press(WORD vk, WORD scan, DWORD flags) {
    INPUT input;
    HWND front = GetForegroundWindow();
    if (front != window && front != peer) {
        put("guard: not foreground, no key sent\r\n");
        ExitProcess(3);
    }
    input.type = INPUT_KEYBOARD;
    input.u.ki.vk = vk;
    input.u.ki.scan = scan;
    input.u.ki.flags = flags;
    input.u.ki.time = 0;
    input.u.ki.extra = 0;
    if (SendInput(1, &input, sizeof input) != 1) {
        put("send failed\r\n");
    }
    settle();
}

static void foreground(const char *name, HWND hwnd) {
    DWORD result = (DWORD)SetForegroundWindow(hwnd);
    line(name, result);
    put(GetForegroundWindow() == hwnd ? "  now=it\r\n" : "  now=other\r\n");
}

/* 別のスレッドのウィンドウ: 初めて頼まれたときに見せ、頼まれるたびに前面になる。頼みが負なら壊して終わる。 */
static DWORD WINAPI peer_thread(LPVOID parameter) {
    MSG msg;
    LONG done;
    DWORD shown = 0;
    peer = CreateWindowExA(0, "SakeDinputFg", "two", WS_POPUP, 300, 100, 200, 150, NULL, NULL, (HINSTANCE)parameter, NULL);
    answered = 1;
    done = 1;
    for (;;) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&msg);
        }
        if (asked < 0) {
            break;
        }
        if (asked > done) {
            done = asked;
            if (!shown) {
                ShowWindow(peer, SW_SHOWNORMAL);
                shown = 1;
            }
            peer_result = (DWORD)SetForegroundWindow(peer);
            while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
                DispatchMessageA(&msg);
            }
            answered = done;
        }
        WaitForSingleObject(idle, 5);
    }
    DestroyWindow(peer);
    return 0;
}

/* 別のスレッドのウィンドウを前面にする。届いたメッセージは配らずに待つ。 */
static void to_peer(const char *name) {
    LONG turn = answered + 1;
    asked = turn;
    while (answered != turn) {
        WaitForSingleObject(idle, 5);
    }
    line(name, peer_result);
    put(GetForegroundWindow() == peer ? "  now=it\r\n" : "  now=other\r\n");
}

static void *keyboard(void *input, DWORD flags) {
    void *device = NULL;
    if (SLOT(input, 3, CREATEDEVICE)(input, &KEYBOARD, &device, NULL) != 0 || SLOT(device, 11, SETFORMAT)(device, &keyboard_format) != 0) {
        ExitProcess(2);
    }
    if (flags != 0) {
        SetLastError(MARK);
        result("coop", SLOT(device, 13, SETCOOP)(device, window, flags));
    }
    return device;
}

void entry(void) {
    WNDCLASSA wc = {0};
    void *input = NULL;
    void *front;
    void *back;
    void *plain;
    HANDLE thread;
    DWORD id;
    DWORD i;
    DWORD press_index;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dinputfg: start\r\n");
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeDinputFg";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDinputFg", "one", WS_POPUP, 100, 100, 200, 150, NULL, NULL, wc.instance, NULL);
    thread = CreateThread(NULL, 0, peer_thread, wc.instance, 0, &id);
    while (answered == 0) {
        WaitForSingleObject(idle, 5);
    }
    line("windows", window != NULL && peer != NULL);
    if (DirectInput8Create(wc.instance, 0x0800u, &IID_DI8A, &input, NULL) != 0) {
        ExitProcess(1);
    }
    for (i = 0; i < 256; i++) {
        objects[i].guid = &KEY;
        objects[i].offset = i;
        objects[i].type = 0x8000000Cu | (i << 8);
        objects[i].flags = 0;
    }
    keyboard_format.size = sizeof keyboard_format;
    keyboard_format.object_size = sizeof objects[0];
    keyboard_format.flags = 2u;
    keyboard_format.data_size = 256u;
    keyboard_format.count = 256u;
    keyboard_format.objects = objects;
    front = keyboard(input, 6u);
    acquire("hidden.acquire", front);

    ShowWindow(window, SW_SHOWNORMAL);
    settle();
    line("last_input", take_last_input());
    foreground("foreground", window);
    settle();
    show_state("before.state", front);
    acquire("acquire", front);
    acquire("acquire.again", front);
    settle();
    show_state("idle.state", front);
    for (i = 0; i < sizeof keys / sizeof keys[0]; i++) {
        for (press_index = 0; press_index < keys[i].presses; press_index++) {
            press(keys[i].vk, keys[i].scan, keys[i].flags);
            show_state(keys[i].name, front);
            press(keys[i].vk, keys[i].scan, keys[i].flags | KEYEVENTF_KEYUP);
        }
    }
    show_state("released.state", front);

    press(0x41, 0x1E, 0);
    press(0xA0, 0x2A, 0);
    show_state("two.state", front);
    SetLastError(MARK);
    result("held.unacquire", SLOT(front, 8, PLAIN)(front));
    show_state("held.state.unacquired", front);
    acquire("held.acquire", front);
    show_state("held.state", front);
    settle();
    show_state("held.state.later", front);
    press(0x41, 0x1E, KEYEVENTF_KEYUP);
    show_state("held.a_up", front);
    press(0xA0, 0x2A, KEYEVENTF_KEYUP);
    show_state("held.shift_up", front);

    back = keyboard(input, 10u);
    acquire("back.acquire", back);
    plain = keyboard(input, 0u);
    acquire("plain.acquire", plain);
    press(0x41, 0x1E, 0);
    show_state("both.front", front);
    show_state("both.back", back);
    show_state("both.plain", plain);

    to_peer("peer.foreground");
    show_state("lost.state.unpumped", front);
    watched = front;
    settle();
    watched = NULL;
    show_state("lost.back", back);
    show_state("lost.plain", plain);
    show_state("lost.state", front);
    show_state("lost.state.again", front);
    settle();
    show_state("lost.state.later", front);
    acquire("lost.acquire", front);
    show_state("lost.state.after", front);
    press(0x41, 0x1E, KEYEVENTF_KEYUP);
    show_state("lost.back.up", back);
    show_state("lost.plain.up", plain);

    foreground("return.foreground", window);
    settle();
    show_state("return.state", front);
    acquire("return.acquire", front);
    show_state("return.state.acquired", front);

    to_peer("again.peer");
    settle();
    foreground("again.window", window);
    settle();
    show_state("again.state", front);
    show_state("again.state.again", front);
    acquire("again.acquire", front);
    to_peer("third.peer");
    settle();
    acquire("third.acquire", front);
    foreground("third.window", window);
    settle();
    acquire("third.acquire.back", front);
    to_peer("fourth.peer");
    settle();
    SetLastError(MARK);
    result("fourth.unacquire", SLOT(front, 8, PLAIN)(front));
    show_state("fourth.state", front);

    line("front.release", SLOT(front, 2, REFFN)(front));
    line("back.release", SLOT(back, 2, REFFN)(back));
    line("plain.release", SLOT(plain, 2, REFFN)(plain));
    line("input.release", SLOT(input, 2, REFFN)(input));
    foreground("last.window", window);
    settle();
    asked = -1;
    line("peer.ended", WaitForSingleObject(thread, 5000));
    settle();
    line("destroy.window", (DWORD)DestroyWindow(window));
    put("dinputfg: end\r\n");
    ExitProcess(42);
}
