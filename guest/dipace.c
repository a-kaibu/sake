/*
 * DINPUT.dll の DirectInputCreateA の縦の測定 (体験版 0b71、椎名里緒の使い方): 版と NULL の行列、照会と参照の数、
 * GUID_SysKeyboard と GUID_SysMouse の CreateDevice・SetDataFormat (c_dfDIKeyboard と c_dfDIMouse)・SetCooperativeLevel
 * (DISCL_NONEXCLUSIVE | DISCL_FOREGROUND)・Acquire・GetDeviceState・Unacquire を、隠れたウィンドウと前面のウィンドウで。
 * 前面では、マウスを SendInput で動かし・回し・押したときの状態 (読むたびに動きが 0 へ戻るか) を書く。
 *
 * 前面のマウスの行列は、マウスのつながった CI の Windows で測る (808 にはマウスが無く、CreateDevice が DIERR_DEVICENOTREG)。
 *
 * 出力には、実行のたびに変わる値 (アドレス) を含めない。ウィンドウが前面にないときは、入力を送らずに
 * now=other と書いて 3 で終わる (ほかのアプリへ入力を届けない)。
 */
#include "out.h"
#include "input.h"
#include "ddraw.h"

#define MARK 1234u

typedef struct {
    const GUID *guid;
    DWORD offset;
    DWORD type;
    DWORD flags;
} OBJECTFORMAT;

typedef struct {
    DWORD size;
    DWORD object_size;
    DWORD flags;
    DWORD data_size;
    DWORD count;
    const OBJECTFORMAT *objects;
} DATAFORMAT;

static const GUID IID_UNKNOWN = {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID IID_DIA = {0x89521360, 0xaa8a, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID IID_DIW = {0x89521361, 0xaa8a, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID IID_DI2A = {0x5944e662, 0xaa8a, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID IID_DI7A = {0x9a4cb684, 0x236d, 0x11d3, {0x8e, 0x9d, 0x00, 0xc0, 0x4f, 0x68, 0x44, 0xae}};
static const GUID IID_DEVA = {0x5944e680, 0xc92e, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID IID_DEVW = {0x5944e681, 0xc92e, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID IID_DEV2A = {0x5944e682, 0xc92e, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID KEYBOARD = {0x6f1d2b61, 0xd5a0, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID MOUSE = {0x6f1d2b60, 0xd5a0, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID KEY = {0x55728220, 0xd33c, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID XAXIS = {0xa36d02e0, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID YAXIS = {0xa36d02e1, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID ZAXIS = {0xa36d02e2, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};

static const OBJECTFORMAT mouse_objects[] = {
    {&XAXIS, 0, 0x00FFFF03u, 0},  {&YAXIS, 4, 0x00FFFF03u, 0},  {&ZAXIS, 8, 0x80FFFF03u, 0},  {NULL, 12, 0x00FFFF0Cu, 0},
    {NULL, 13, 0x00FFFF0Cu, 0},   {NULL, 14, 0x80FFFF0Cu, 0},   {NULL, 15, 0x80FFFF0Cu, 0},
};
static const DATAFORMAT mouse_format = {sizeof(DATAFORMAT), sizeof(OBJECTFORMAT), 2, 16, 7, mouse_objects};
static OBJECTFORMAT key_objects[256];
static DATAFORMAT keyboard_format;

IMPORT HRESULT WINAPI DirectInputCreateA(HINSTANCE instance, DWORD version, void **out, void *outer);
IMPORT BOOL WINAPI SetCursorPos(int x, int y);

typedef HRESULT(WINAPI *QIFN)(void *self, const GUID *iid, void **out);
typedef DWORD(WINAPI *REFFN)(void *self);
typedef HRESULT(WINAPI *CREATEDEVICE)(void *self, const GUID *guid, void **out, void *outer);
typedef HRESULT(WINAPI *PLAIN)(void *self);
typedef HRESULT(WINAPI *GETSTATE)(void *self, DWORD size, void *data);
typedef HRESULT(WINAPI *SETFORMAT)(void *self, const DATAFORMAT *format);
typedef HRESULT(WINAPI *SETCOOP)(void *self, HWND hwnd, DWORD flags);

#define SLOT(object, index, type) ((type)(*(void ***)(object))[index])

static HANDLE idle;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 入力の配達を待ち、届いたメッセージを配る。 */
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
    SetLastError(MARK);
}

static void made(const char *name, HRESULT hr, const void *got) {
    result(name, hr);
    line("  out", got == NULL ? 0u : (got == (const void *)0x1234 ? 2u : 1u));
    SetLastError(MARK);
}

static void create(const char *name, HINSTANCE instance, DWORD version) {
    void *got = (void *)0x1234;
    HRESULT hr;
    SetLastError(MARK);
    hr = DirectInputCreateA(instance, version, &got, NULL);
    made(name, hr, got);
    if (hr == 0) {
        line("  release", SLOT(got, 2, REFFN)(got));
    }
}

/* 1 から 0x7FF までの版のうち、作れるもの。 */
static void versions(HINSTANCE instance) {
    DWORD version;
    for (version = 1; version < 0x800u; version++) {
        void *got = NULL;
        if (DirectInputCreateA(instance, version, &got, NULL) == 0) {
            line("version", version);
            SLOT(got, 2, REFFN)(got);
        }
    }
}

static void query(const char *name, void *self, const GUID *iid) {
    void *got = (void *)0x1234;
    HRESULT hr;
    SetLastError(MARK);
    hr = SLOT(self, 0, QIFN)(self, iid, &got);
    made(name, hr, got);
    if (hr == 0) {
        line("  same", got == self);
        line("  release", SLOT(got, 2, REFFN)(got));
    }
}

static void simple(const char *name, void *device, int slot) {
    SetLastError(MARK);
    result(name, SLOT(device, slot, PLAIN)(device));
}

static void cooperate(const char *name, void *device, HWND hwnd, DWORD flags) {
    SetLastError(MARK);
    result(name, SLOT(device, 13, SETCOOP)(device, hwnd, flags));
}

static void format(const char *name, void *device, const DATAFORMAT *value) {
    SetLastError(MARK);
    result(name, SLOT(device, 11, SETFORMAT)(device, value));
}

/* マウスの状態を読む (size が 20 までの入れ物)。 */
static void mouse_state(const char *name, void *device, DWORD size) {
    BYTE state[20];
    HRESULT hr;
    DWORD i;
    for (i = 0; i < sizeof state; i++) {
        state[i] = 0x55;
    }
    SetLastError(MARK);
    hr = SLOT(device, 9, GETSTATE)(device, size, state);
    result(name, hr);
    put("  x=");
    put_hex(*(DWORD *)&state[0]);
    put(" y=");
    put_hex(*(DWORD *)&state[4]);
    put(" z=");
    put_hex(*(DWORD *)&state[8]);
    put(" buttons=");
    put_hex(*(DWORD *)&state[12]);
    put(" after=");
    put_hex(*(DWORD *)&state[16]);
    put("\r\n");
}

/* カーソルの位置。 */
static void cursor(const char *name) {
    POINT at;
    GetCursorPos(&at);
    put(name);
    put(" x=");
    put_hex((DWORD)at.x);
    put(" y=");
    put_hex((DWORD)at.y);
    put("\r\n");
}

static void keyboard_state(const char *name, void *device, DWORD size) {
    static BYTE state[260];
    HRESULT hr;
    DWORD i;
    DWORD changed = 0;
    for (i = 0; i < sizeof state; i++) {
        state[i] = 0x55;
    }
    SetLastError(MARK);
    hr = SLOT(device, 9, GETSTATE)(device, size, state);
    result(name, hr);
    for (i = 0; i < sizeof state; i++) {
        changed += state[i] != 0x55;
    }
    line("  written", changed);
}

/* 入力を受け取るウィンドウ。 */
static HWND front;

/* 入力を送る前に、受け取るのが自分のウィンドウだと確かめる。 */
static void require_front(void) {
    if (GetForegroundWindow() != front) {
        put("now=other\r\n");
        ExitProcess(3);
    }
}

static void send(LONG dx, LONG dy, DWORD data, DWORD flags) {
    INPUT input;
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

/* 画素 (x, y) の真ん中を指す MOUSEEVENTF_ABSOLUTE の動き。画面は 1024x768 (gui の測定と同じ)。相対の動きは
 * ポインタの加速で変わるので使わない。 */
static void go(LONG x, LONG y) {
    send(x * 64 + 32, (y * 65536 + 32768) / 768, 0, 0x8001u);
}

/* 動きを一行で書く。 */
static void moved(const char *name, DWORD by, void *device) {
    LONG state[4];
    HRESULT hr = SLOT(device, 9, GETSTATE)(device, 16u, state);
    put(name);
    put(" by=");
    put_hex(by);
    put(" hr=");
    put_hex((DWORD)hr);
    put(" x=");
    put_hex((DWORD)state[0]);
    put(" y=");
    put_hex((DWORD)state[1]);
    put("\r\n");
}

/* 軸ごとに 1 から 24 画素の動きと戻り: 装置が大きな動きを半分にする境目。もう一方の軸は 1 画素だけ動かす。
 * 続けて、読まずに二度動かしたときの端数。 */
__attribute__((unused)) static void steps(void *device) {
    LONG by;
    go(300, 300);
    moved("step.start", 0, device);
    for (by = 1; by <= 24; by++) {
        go(300 + by, 301);
        moved("step.right", (DWORD)by, device);
        go(300, 300);
        moved("step.left", (DWORD)by, device);
        go(301, 300 + by);
        moved("step.down", (DWORD)by, device);
        go(300, 300);
        moved("step.up", (DWORD)by, device);
    }
    go(321, 325);
    go(342, 350);
    moved("step.twice", 21, device);
    go(300, 300);
    moved("step.back", 42, device);
}

/* 0 から 65535 の座標の、カーソルの画素への対応。 */
__attribute__((unused)) static void corner(void *device, LONG x, LONG y) {
    send(x, y, 0, 0x8001u);
    cursor("absolute");
    mouse_state("absolute.state", device, 16u);
}

static void *device_of(void *input, const char *name, const GUID *guid) {
    void *device = NULL;
    HRESULT hr;
    SetLastError(MARK);
    hr = SLOT(input, 3, CREATEDEVICE)(input, guid, &device, NULL);
    made(name, hr, device);
    if (hr != 0) {
        ExitProcess(2);
    }
    return device;
}

void entry(void) {
    WNDCLASSA wc = {0};
    HWND window;
    void *input = NULL;
    void *keyboard;
    void *mouse;
    void *other;
    void *got;
    DATAFORMAT bad;
    HRESULT hr;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeDinput5";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDinput5", "five", WS_POPUP, 100, 100, 200, 150, NULL, NULL, wc.instance, NULL);
    line("window", window != NULL);

    create("create.500", wc.instance, 0x500u);
    create("create.300", wc.instance, 0x300u);
    create("create.50a", wc.instance, 0x50Au);
    create("create.700", wc.instance, 0x700u);
    create("create.800", wc.instance, 0x800u);
    create("create.400", wc.instance, 0x400u);
    create("create.0", wc.instance, 0u);
    create("create.200", wc.instance, 0x200u);
    create("create.301", wc.instance, 0x301u);
    create("create.4ff", wc.instance, 0x4FFu);
    create("create.501", wc.instance, 0x501u);
    create("create.5b2", wc.instance, 0x5B2u);
    create("create.600", wc.instance, 0x600u);
    create("create.701", wc.instance, 0x701u);
    create("create.7ff", wc.instance, 0x7FFu);
    versions(wc.instance);
    create("create.no_instance", NULL, 0x500u);
    SetLastError(MARK);
    result("create.no_out", DirectInputCreateA(wc.instance, 0x500u, NULL, NULL));
    got = (void *)0x1234;
    SetLastError(MARK);
    hr = DirectInputCreateA(wc.instance, 0x500u, &got, (void *)&wc);
    made("create.outer", hr, got);

    SetLastError(MARK);
    hr = DirectInputCreateA(wc.instance, 0x500u, &input, NULL);
    result("input", hr);
    if (hr != 0) {
        ExitProcess(1);
    }
    line("input.addref", SLOT(input, 1, REFFN)(input));
    line("input.release", SLOT(input, 2, REFFN)(input));
    query("input.query.a", input, &IID_DIA);
    query("input.query.w", input, &IID_DIW);
    query("input.query.2a", input, &IID_DI2A);
    query("input.query.7a", input, &IID_DI7A);
    query("input.query.unknown", input, &IID_UNKNOWN);
    query("input.query.other", input, &IID_DEVA);

    got = (void *)0x1234;
    SetLastError(MARK);
    hr = SLOT(input, 3, CREATEDEVICE)(input, &KEY, &got, NULL);
    made("device.bad_guid", hr, got);
    keyboard = device_of(input, "keyboard", &KEYBOARD);
    mouse = device_of(input, "mouse", &MOUSE);
    query("mouse.query.a", mouse, &IID_DEVA);
    query("mouse.query.w", mouse, &IID_DEVW);
    query("mouse.query.2a", mouse, &IID_DEV2A);
    query("mouse.query.unknown", mouse, &IID_UNKNOWN);
    query("mouse.query.other", mouse, &IID_DIA);

    for (i = 0; i < 256; i++) {
        key_objects[i].guid = &KEY;
        key_objects[i].offset = i;
        key_objects[i].type = 0x8000000Cu | (i << 8);
        key_objects[i].flags = 0;
    }
    keyboard_format.size = sizeof keyboard_format;
    keyboard_format.object_size = sizeof key_objects[0];
    keyboard_format.flags = 2u;
    keyboard_format.data_size = 256u;
    keyboard_format.count = 256u;
    keyboard_format.objects = key_objects;

    mouse_state("mouse.fresh.state", mouse, 16u);
    simple("mouse.fresh.acquire", mouse, 7);
    bad = mouse_format;
    bad.data_size = 15u;
    format("mouse.format.bad_size", mouse, &bad);
    format("mouse.format.null", mouse, NULL);
    format("mouse.format", mouse, &mouse_format);
    format("keyboard.format", keyboard, &keyboard_format);
    cooperate("early.mouse.coop", mouse, window, 10u);
    simple("early.mouse.acquire", mouse, 7);
    simple("early.mouse.unacquire", mouse, 8);
    cooperate("mouse.coop", mouse, window, 6u);
    cooperate("keyboard.coop", keyboard, window, 6u);

    simple("hidden.mouse.acquire", mouse, 7);
    mouse_state("hidden.mouse.state", mouse, 16u);
    simple("hidden.mouse.unacquire", mouse, 8);
    simple("hidden.keyboard.acquire", keyboard, 7);
    keyboard_state("hidden.keyboard.state", keyboard, 256u);
    simple("hidden.keyboard.unacquire", keyboard, 8);

    /* Shift の切り替えの状態を変えないように二度 (nchit と同じ)。 */
    line("last_input", take_last_input());
    line("last_input.again", take_last_input());
    ShowWindow(window, SW_SHOWNORMAL);
    SetForegroundWindow(window);
    settle();
    front = window;
    require_front();
    SetCursorPos(200, 170);
    settle();
    put("now=it\r\n");
    mouse_state("front.mouse.state.before", mouse, 16u);
    simple("front.mouse.acquire", mouse, 7);
    simple("front.mouse.acquire.again", mouse, 7);
    mouse_state("front.mouse.state", mouse, 16u);
    mouse_state("front.mouse.state.15", mouse, 15u);
    mouse_state("front.mouse.state.20", mouse, 20u);
    format("front.mouse.format", mouse, &mouse_format);
    cooperate("front.mouse.coop", mouse, window, 6u);
    go(205, 173);
    cursor("move.cursor");
    mouse_state("move", mouse, 16u);
    mouse_state("move.again", mouse, 16u);
    go(207, 172);
    go(208, 171);
    cursor("move.twice.cursor");
    mouse_state("move.twice", mouse, 16u);
    send(0, 0, 120, MOUSEEVENTF_WHEEL);
    mouse_state("wheel", mouse, 16u);
    mouse_state("wheel.again", mouse, 16u);
    send(0, 0, 0, MOUSEEVENTF_LEFTDOWN);
    mouse_state("left.down", mouse, 16u);
    mouse_state("left.held", mouse, 16u);
    send(0, 0, 0, MOUSEEVENTF_LEFTUP);
    mouse_state("left.up", mouse, 16u);
    send(0, 0, 0, MOUSEEVENTF_RIGHTDOWN);
    mouse_state("right.down", mouse, 16u);
    send(0, 0, 0, MOUSEEVENTF_RIGHTUP);
    mouse_state("right.up", mouse, 16u);
    SetCursorPos(210, 180);
    settle();
    mouse_state("cursor_pos", mouse, 16u);
    go(213, 181);
    cursor("after_cursor_pos.cursor");
    mouse_state("after_cursor_pos", mouse, 16u);
    simple("front.mouse.unacquire", mouse, 8);
    simple("front.mouse.unacquire.again", mouse, 8);
    mouse_state("front.mouse.state.after", mouse, 16u);
    simple("front.mouse.reacquire", mouse, 7);
    mouse_state("front.mouse.reacquired", mouse, 16u);
    simple("held.unacquire", mouse, 8);
    send(0, 0, 0, MOUSEEVENTF_LEFTDOWN);
    go(217, 183);
    simple("held.acquire", mouse, 7);
    mouse_state("held.state", mouse, 16u);
    send(0, 0, 0, MOUSEEVENTF_LEFTUP);
    mouse_state("held.up", mouse, 16u);
    simple("front.keyboard.acquire", keyboard, 7);
    keyboard_state("front.keyboard.state", keyboard, 256u);

    /* 最後のエラーの行列: 二つの装置の取得と解放の順。 */
    simple("both.mouse.unacquire", mouse, 8);
    simple("alone.keyboard.unacquire", keyboard, 8);
    simple("alone.keyboard.acquire", keyboard, 7);
    simple("alone.keyboard.unacquire", keyboard, 8);
    simple("alone.keyboard.acquire", keyboard, 7);
    simple("second.mouse.acquire", mouse, 7);
    simple("second.keyboard.unacquire", keyboard, 8);
    simple("second.keyboard.acquire", keyboard, 7);
    simple("first.mouse.unacquire", mouse, 8);
    simple("again.mouse.acquire", mouse, 7);
    other = device_of(input, "other", &MOUSE);
    format("other.format", other, &mouse_format);
    cooperate("other.coop", other, window, 6u);
    simple("other.acquire", other, 7);
    go(219, 184);
    mouse_state("other.state", other, 16u);
    mouse_state("other.first.state", mouse, 16u);
    simple("other.unacquire", other, 8);
    cooperate("back.coop", other, window, 10u);
    simple("back.acquire", other, 7);
    simple("back.unacquire", other, 8);
    simple("back.mouse.unacquire", mouse, 8);
    simple("back.keyboard.unacquire", keyboard, 8);
    simple("back.alone.acquire", other, 7);
    simple("back.alone.unacquire", other, 8);
    simple("back.keyboard.acquire", keyboard, 7);
    simple("back.mouse.acquire", mouse, 7);
    line("other.release", SLOT(other, 2, REFFN)(other));

    for (i = 0; i < 4; i++) {
        DWORD n, lost = 0;
        for (n = 0; n < 150; n++) {
            LONG state[4];
            go(219, 184);
            SLOT(mouse, 8, PLAIN)(mouse);
            SLOT(mouse, 7, PLAIN)(mouse);
            if (i & 2) {
                SLOT(mouse, 8, PLAIN)(mouse);
                SLOT(mouse, 7, PLAIN)(mouse);
            }
            if (i & 1) {
                settle();
            }
            send(0, 0, 0, 0x8001u);
            SLOT(mouse, 9, GETSTATE)(mouse, 16u, state);
            if (state[0] == 0 && state[1] == 0) {
                lost++;
            }
        }
        line("mode", i);
        line("lost", lost);
    }
    line("keyboard.release", SLOT(keyboard, 2, REFFN)(keyboard));
    line("input.release.first", SLOT(input, 2, REFFN)(input));
    mouse_state("mouse.after_input", mouse, 16u);
    line("mouse.release", SLOT(mouse, 2, REFFN)(mouse));
    DestroyWindow(window);
    leave_keyboard_last();
    ExitProcess(42);
}
