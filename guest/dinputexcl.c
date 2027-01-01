/*
 * DirectInput 8 の排他の前面の取得 (DISCL_EXCLUSIVE | DISCL_FOREGROUND、全画面のゲームのマウスとキーボード): 取得の前・間・後の
 * カーソル (ShowCursor の数、GetCursorInfo、GetCursorPos、GetCapture)、ウィンドウに届く入力のメッセージ、GetAsyncKeyState、
 * 装置の状態を書く。同じ装置をもう一つ排他と非排他で取得した答えも書く。取得したまま前面を失ったとき、取得したまま
 * 放したときのカーソル、二つ取得して初めの方から放したときのカーソル、マウスを取得している間のキーボードの取得の最後のエラーも書く。ウィンドウは枠と見出しのあるもの (カーソルの移る先がウィンドウの中央かクライアントの中央かを分ける)。raw.*: 生の入力を登録しているときと、その後に登録を消したとき。
 *
 * 入力を送る前に前面がこのプロセスのウィンドウであることを確かめ、違えば送らずに終える。
 */
#include "out.h"
#include "input.h"
#include "dinput.h"

#define WM_INPUT 0x00FFu

typedef struct {
    DWORD size;
    DWORD flags;
    HANDLE cursor;
    POINT position;
} CURSORSTATE;

IMPORT int WINAPI ShowCursor(BOOL show);
IMPORT BOOL WINAPI GetCursorInfo(CURSORSTATE *info);
IMPORT HWND WINAPI GetCapture(void);

static const GUID MOUSE = {0x6f1d2b60, 0xd5a0, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID XAXIS = {0xa36d02e0, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID YAXIS = {0xa36d02e1, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID ZAXIS = {0xa36d02e2, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};

static OBJECTFORMAT mouse_objects[7];
static OBJECTFORMAT key_objects[256];
static DATAFORMAT mouse_format;
static DATAFORMAT keyboard_format;
static HWND window;
static HANDLE idle;
static BOOL recording;

typedef struct {
    WORD page;
    WORD usage;
    DWORD flags;
    HWND target;
} RAWDEVICE;

IMPORT BOOL WINAPI RegisterRawInputDevices(const RAWDEVICE *devices, UINT count, UINT size);

/* Windows はカーソルが動かなくても移動の通知を足して送ることがあり、その回数は実行のたびに違う。once の間は同じ
   メッセージを初めの一度だけ書く。 */
static BOOL once;
static UINT told[8];
static int tellings;

static BOOL repeated(UINT msg) {
    int i;
    for (i = 0; once && i < tellings; i++) {
        if (told[i] == msg) {
            return TRUE;
        }
    }
    if (once && tellings < 8) {
        told[tellings++] = msg;
    }
    return FALSE;
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (recording && ((msg >= WM_KEYFIRST && msg <= WM_KEYLAST) || (msg >= WM_MOUSEFIRST && msg <= WM_MOUSELAST) || msg == WM_SETCURSOR || msg == WM_NCHITTEST || msg == WM_INPUT) && !repeated(msg)) {
        line("  message", msg);
        /* WM_SETCURSOR の wparam はウィンドウのハンドル (値は環境で違う) なので、このウィンドウかを書く。 */
        line("    wparam", msg == WM_SETCURSOR ? (DWORD)((HWND)wparam == window) : (DWORD)wparam);
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void settle(void) {
    MSG msg;
    int i;
    for (i = 0; i < 5; i++) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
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

/* 表示の数は、初めに読んだ数との差を書く (始めの数は環境で違う)。`place` が偽なら位置を書かない (相対の動きの後の位置は
 * ポインタの速さと加速の設定で違う)。 */
static void cursor_at(const char *name, BOOL place) {
    static BOOL first = TRUE;
    static int base;
    CURSORSTATE info;
    POINT at;
    int count;
    info.size = sizeof info;
    info.flags = 0;
    GetCursorInfo(&info);
    GetCursorPos(&at);
    count = ShowCursor(TRUE);
    ShowCursor(FALSE);
    if (first) {
        first = FALSE;
        base = count;
    }
    put(name);
    put(":\r\n");
    line("  count", (DWORD)(count - base));
    if (place) {
        line("  x", (DWORD)at.x);
        line("  y", (DWORD)at.y);
    }
    line("  capture", GetCapture() == window ? 2 : GetCapture() != NULL);
}

static void cursor(const char *name) {
    cursor_at(name, TRUE);
}

static void require_front(void) {
    if (GetForegroundWindow() != window) {
        put("now=other\r\n");
        ExitProcess(3);
    }
}

static void send_mouse(LONG dx, LONG dy, DWORD data, DWORD flags) {
    INPUT input;
    settle();
    require_front();
    input.type = INPUT_MOUSE;
    input.u.mi.dx = dx;
    input.u.mi.dy = dy;
    input.u.mi.mouse_data = data;
    input.u.mi.flags = flags;
    input.u.mi.time = 0;
    input.u.mi.extra = 0;
    if (SendInput(1, &input, sizeof input) != 1) {
        put("send failed\r\n");
    }
    settle();
}

static void send_key(WORD vk, WORD scan, DWORD flags) {
    INPUT input;
    settle();
    require_front();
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

static void mouse_state(const char *name, void *device) {
    DWORD bytes[4] = {0x55555555u, 0x55555555u, 0x55555555u, 0x55555555u};
    DWORD i;
    SetLastError(MARK);
    result(name, SLOT(device, 9, GETSTATE)(device, sizeof bytes, bytes));
    for (i = 0; i < 4; i++) {
        line("  word", bytes[i]);
    }
}

static void key_state(const char *name, void *device) {
    static BYTE state[256];
    DWORD i;
    SetLastError(MARK);
    result(name, SLOT(device, 9, GETSTATE)(device, sizeof state, state));
    for (i = 0; i < sizeof state; i++) {
        if (state[i] != 0) {
            line("  key", i);
        }
    }
}

/* マウスを動かし、左を押して離し、回す。 */
static void play_mouse(const char *name, void *device) {
    put(name);
    put(":\r\n");
    recording = TRUE;
    send_mouse(3, 2, 0, 0x0001u);
    send_mouse(0, 0, 0, MOUSEEVENTF_LEFTDOWN);
    line("  async.left", (GetAsyncKeyState(1) & 0x8000) != 0);
    mouse_state("  state.down", device);
    send_mouse(0, 0, 0, MOUSEEVENTF_LEFTUP);
    send_mouse(0, 0, 120, MOUSEEVENTF_WHEEL);
    mouse_state("  state.up", device);
    recording = FALSE;
}

static void play_keys(const char *name, void *device, BOOL close) {
    put(name);
    put(":\r\n");
    recording = TRUE;
    send_key(0x41, 0x1E, 0);
    line("  async.a", (GetAsyncKeyState(0x41) & 0x8000) != 0);
    line("  sync.a", (GetKeyState(0x41) & 0x8000) != 0);
    key_state("  state.down", device);
    send_key(0x41, 0x1E, KEYEVENTF_KEYUP);
    if (close) {
        /* Alt+F4。排他の間だけ送る (排他でなければウィンドウが閉じる)。 */
        send_key(0x12, 0x38, 0);
        send_key(0x73, 0x3E, 0);
        send_key(0x73, 0x3E, KEYEVENTF_KEYUP);
        send_key(0x12, 0x38, KEYEVENTF_KEYUP);
    }
    recording = FALSE;
}

static void *create(void *input, const GUID *guid, const DATAFORMAT *format, const char *name, DWORD flags) {
    void *device = NULL;
    if (SLOT(input, 3, CREATEDEVICE)(input, guid, &device, NULL) != 0 || SLOT(device, 11, SETFORMAT)(device, format) != 0) {
        ExitProcess(2);
    }
    SetLastError(MARK);
    result(name, SLOT(device, 13, SETCOOP)(device, window, flags));
    return device;
}

static void acquire(const char *name, void *device) {
    SetLastError(MARK);
    result(name, SLOT(device, 7, PLAIN)(device));
}

static void unacquire(const char *name, void *device) {
    SetLastError(MARK);
    result(name, SLOT(device, 8, PLAIN)(device));
}

static void formats(void) {
    static const GUID *const axes[3] = {&XAXIS, &YAXIS, &ZAXIS};
    DWORD i;
    for (i = 0; i < 7; i++) {
        mouse_objects[i].guid = i < 3 ? axes[i] : NULL;
        mouse_objects[i].offset = i < 3 ? i * 4 : 12 + (i - 3);
        mouse_objects[i].type = i < 3 ? (i == 2 ? 0x80FFFF03u : 0x00FFFF03u) : (i < 5 ? 0x00FFFF0Cu : 0x80FFFF0Cu);
    }
    mouse_format.size = sizeof mouse_format;
    mouse_format.object_size = sizeof mouse_objects[0];
    mouse_format.flags = 2;
    mouse_format.data_size = 16;
    mouse_format.count = 7;
    mouse_format.objects = mouse_objects;
    for (i = 0; i < 256; i++) {
        key_objects[i].guid = &KEY;
        key_objects[i].offset = i;
        key_objects[i].type = 0x8000000Cu | (i << 8);
    }
    keyboard_format.size = sizeof keyboard_format;
    keyboard_format.object_size = sizeof key_objects[0];
    keyboard_format.flags = 2;
    keyboard_format.data_size = 256;
    keyboard_format.count = 256;
    keyboard_format.objects = key_objects;
}

static HANDLE ready;
static HANDLE finish;

/* 別のスレッドのウィンドウを見せて前面にし、終わりの合図までメッセージを配る。 */
static DWORD WINAPI peer_thread(LPVOID instance) {
    MSG msg;
    HWND other = CreateWindowExA(0, "SakeDinputExcl", "two", WS_POPUP, 400, 100, 200, 150, NULL, NULL, (HINSTANCE)instance, NULL);
    ShowWindow(other, SW_SHOWNORMAL);
    line("lose.foreground", (DWORD)SetForegroundWindow(other));
    SetEvent(ready);
    while (WaitForSingleObject(finish, 5) != 0) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&msg);
        }
    }
    DestroyWindow(other);
    return 0;
}

/* 取得したまま、別のスレッドのウィンドウに前面を移して戻す。 */
static void lose(void *device) {
    HANDLE thread;
    DWORD id;
    SetCursorPos(150, 180);
    acquire("lose.acquire", device);
    ready = CreateEventA(NULL, TRUE, FALSE, NULL);
    finish = CreateEventA(NULL, TRUE, FALSE, NULL);
    thread = CreateThread(NULL, 0, peer_thread, GetModuleHandleA(NULL), 0, &id);
    WaitForSingleObject(ready, 5000);
    cursor("lose.unpumped");
    settle();
    cursor("lost");
    mouse_state("lost.state", device);
    cursor("lost.read");
    acquire("lost.acquire", device);
    line("lose.return", (DWORD)SetForegroundWindow(window));
    settle();
    cursor("returned");
    acquire("returned.acquire", device);
    cursor("returned.acquired");
    SetEvent(finish);
    line("peer.ended", WaitForSingleObject(thread, 5000));
    settle();
}

static void play_keys_open(const char *name, void *device) {
    play_keys(name, device, FALSE);
}

/* アプリが生の入力を登録しているときの排他の取得 (使い道 6 はキーボード、2 はマウス)。 */
static void raw(void *device, WORD usage, void (*play)(const char *, void *)) {
    RAWDEVICE wanted = {1, 0, 0, NULL};
    wanted.usage = usage;
    wanted.target = window;
    line("raw.register", (DWORD)RegisterRawInputDevices(&wanted, 1, sizeof wanted));
    play("raw.exclusive", device);
    unacquire("raw.unacquire", device);
    play("raw.after", device);
    acquire("raw.acquire", device);
    play("raw.again", device);
    line("raw.register.again", (DWORD)RegisterRawInputDevices(&wanted, 1, sizeof wanted));
    wanted.flags = 1; /* RIDEV_REMOVE */
    wanted.target = NULL;
    line("raw.remove", (DWORD)RegisterRawInputDevices(&wanted, 1, sizeof wanted));
    play("raw.removed", device);
}

void entry(void) {
    WNDCLASSA wc = {0};
    void *input = NULL;
    void *mouse;
    void *second;
    void *shared;
    void *keys;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dinputexcl: start\r\n");
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeDinputExcl";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDinputExcl", "one", 0x00CF0000u, 100, 100, 320, 240, NULL, NULL, wc.instance, NULL);
    ShowWindow(window, SW_SHOWNORMAL);
    line("last_input", take_last_input());
    SetForegroundWindow(window);
    settle();
    require_front();
    if (DirectInput8Create(wc.instance, 0x0800u, &IID_DI8A, &input, NULL) != 0) {
        ExitProcess(1);
    }
    formats();
    SetCursorPos(150, 180);
    settle();
    cursor("before");
    mouse = create(input, &MOUSE, &mouse_format, "coop.mouse", 5u);
    cursor("cooperative");
    acquire("acquire", mouse);
    cursor("acquired");
    settle();
    cursor("pumped");
    mouse_state("first.state", mouse);
    play_mouse("exclusive", mouse);
    cursor_at("played", FALSE);
    recording = TRUE;
    put("set_cursor:\r\n");
    SetCursorPos(200, 180);
    settle();
    recording = FALSE;
    cursor("moved");
    mouse_state("moved.state", mouse);

    second = create(input, &MOUSE, &mouse_format, "coop.second", 5u);
    acquire("second.acquire", second);
    cursor("second.acquired");
    shared = create(input, &MOUSE, &mouse_format, "coop.shared", 6u);
    acquire("shared.acquire", shared);
    unacquire("shared.unacquire", shared);
    unacquire("second.unacquire", second);
    cursor("second.unacquired");
    SetCursorPos(210, 190);
    acquire("order.second", second);
    SetCursorPos(220, 200);
    unacquire("order.first", mouse);
    cursor("order.first.unacquired");
    unacquire("order.second.unacquire", second);
    cursor("order.second.unacquired");
    SetCursorPos(150, 180);
    acquire("order.again", mouse);
    keys = create(input, &KEYBOARD, &keyboard_format, "with.keyboard.coop", 6u);
    acquire("with.keyboard.acquire", keys);
    unacquire("with.keyboard.unacquire", keys);

    recording = TRUE;
    once = TRUE;
    unacquire("unacquire", mouse);
    cursor("unacquired");
    settle();
    recording = FALSE;
    once = FALSE;
    cursor("unacquired.pumped");
    play_mouse("after", shared);

    SetCursorPos(150, 180);
    keys = create(input, &KEYBOARD, &keyboard_format, "coop.keyboard", 5u);
    acquire("keyboard.acquire", keys);
    cursor("keyboard.acquired");
    play_keys("keyboard", keys, TRUE);
    unacquire("keyboard.unacquire", keys);
    play_keys("keyboard.after", keys, FALSE);
    acquire("raw.keyboard.start", keys);
    raw(keys, 6, play_keys_open);
    unacquire("raw.keyboard.end", keys);

    lose(mouse);
    raw(mouse, 2, play_mouse);
    line("release", SLOT(mouse, 2, REFFN)(mouse));
    cursor_at("released", FALSE);
    leave_keyboard_last();
    put("dinputexcl: end\r\n");
    ExitProcess(42);
}
