/*
 * DINPUT.dll のマウスに、回転の軸だけの自作の形式を据える使い方の測定 (体験版 9ecf、吉里吉里2 のホイール):
 * 軸を一つだけ持つ 4 バイトの形式の SetDataFormat、持ち主のあるウィンドウと子ウィンドウの SetCooperativeLevel、
 * 前面での Acquire と GetDeviceState (回転・動き・ボタン)、つながったジョイスティックの EnumDevices。
 *
 * マウスの部分は、マウスのつながった CI の Windows で測る (808 にはマウスが無く、CreateDevice が DIERR_DEVICENOTREG)。
 *
 * 出力には、実行のたびに変わる値 (アドレス) を含めない。ウィンドウが前面にないときは、入力を送らずに
 * now=other と書いて 3 で終わる (ほかのアプリへ入力を届けない)。
 */
#include "out.h"
#include "input.h"
#include "dinput.h"

#define ANY_AXIS 0x00FFFF03u
#define ANY_BUTTON 0x00FFFF0Cu
#define OPTIONAL 0x80000000u
#define WS_CHILD 0x40000000u

static const GUID MOUSE = {0x6f1d2b60, 0xd5a0, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID XAXIS = {0xa36d02e0, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID YAXIS = {0xa36d02e1, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID ZAXIS = {0xa36d02e2, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};

IMPORT HRESULT WINAPI DirectInputCreateA(HINSTANCE instance, DWORD version, void **out, void *outer);

static HANDLE idle;
static HWND front;
static DWORD called;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static BOOL CALLBACK found(const void *instance, void *context) {
    (void)instance;
    (void)context;
    called++;
    return TRUE;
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

static void simple(const char *name, void *device, int slot) {
    SetLastError(MARK);
    result(name, SLOT(device, slot, PLAIN)(device));
}

static void cooperate(const char *name, void *device, HWND hwnd, DWORD flags) {
    SetLastError(MARK);
    result(name, SLOT(device, 13, SETCOOP)(device, hwnd, flags));
}

/* 軸を一つだけ持つ形式を据える。 */
static HRESULT single(void *device, const GUID *guid, DWORD offset, DWORD type, DWORD data_size) {
    OBJECTFORMAT object;
    DATAFORMAT format;
    object.guid = guid;
    object.offset = offset;
    object.type = type;
    object.flags = 0;
    format.size = sizeof format;
    format.object_size = sizeof object;
    format.flags = 2u;
    format.data_size = data_size;
    format.count = 1u;
    format.objects = &object;
    return SLOT(device, 11, SETFORMAT)(device, &format);
}

/* size バイトの状態を読む (入れ物は 12 バイト)。 */
static void state(const char *name, void *device, DWORD size) {
    BYTE bytes[12];
    HRESULT hr;
    DWORD i;
    for (i = 0; i < sizeof bytes; i++) {
        bytes[i] = 0x55;
    }
    SetLastError(MARK);
    hr = SLOT(device, 9, GETSTATE)(device, size, bytes);
    result(name, hr);
    for (i = 0; i < sizeof bytes; i += 4) {
        put(i == 0 ? "  " : " ");
        put_hex(*(DWORD *)&bytes[i]);
    }
    put("\r\n");
}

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

/* 画素 (x, y) の真ん中を指す MOUSEEVENTF_ABSOLUTE の動き (画面は 1024x768)。 */
static void go(LONG x, LONG y) {
    send(x * 64 + 32, (y * 65536 + 32768) / 768, 0, 0x8001u);
}

static void *mouse_of(void *input) {
    void *device = NULL;
    SetLastError(MARK);
    result("mouse", SLOT(input, 3, CREATEDEVICE)(input, &MOUSE, &device, NULL));
    if (device == NULL) {
        ExitProcess(2);
    }
    return device;
}

static void enumerate(const char *name, void *input, DWORD type, ENUMPROC callback, DWORD flags) {
    called = 0;
    SetLastError(MARK);
    result(name, SLOT(input, 4, ENUMDEVICES)(input, type, callback, NULL, flags));
    line("  called", called);
}

/* 同じウィンドウの間の前面の移り: 一つを前面にして、装置を取得できるか確かめる。 */
static void bring(HWND window) {
    ShowWindow(window, SW_SHOWNORMAL);
    SetForegroundWindow(window);
    settle();
    front = window;
    require_front();
}

void entry(void) {
    WNDCLASSA wc = {0};
    HWND owner;
    HWND owned;
    HWND child;
    void *input = NULL;
    void *mouse;
    void *other;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeDinputWheel";
    line("class", RegisterClassA(&wc) != 0);
    owner = CreateWindowExA(0, "SakeDinputWheel", "owner", WS_POPUP, 60, 60, 120, 90, NULL, NULL, wc.instance, NULL);
    owned = CreateWindowExA(0, "SakeDinputWheel", "owned", WS_POPUP, 100, 100, 200, 150, owner, NULL, wc.instance, NULL);
    child = CreateWindowExA(0, "SakeDinputWheel", "child", WS_CHILD, 0, 0, 20, 20, owned, NULL, wc.instance, NULL);
    line("windows", owner != NULL && owned != NULL && child != NULL);
    SetLastError(MARK);
    result("input", DirectInputCreateA(wc.instance, 0x500u, &input, NULL));
    if (input == NULL) {
        ExitProcess(1);
    }
    enumerate("enum.joystick", input, 4u, found, 1u);
    enumerate("enum.joystick.no_callback", input, 4u, NULL, 1u);
    enumerate("enum.joystick.bad_flags", input, 4u, found, 0x80000001u);

    mouse = mouse_of(input);
    result("format.wheel.required", single(mouse, &ZAXIS, 0, ANY_AXIS, 4u));
    result("format.wheel.optional", single(mouse, &ZAXIS, 0, OPTIONAL | ANY_AXIS, 4u));
    result("format.wheel.short", single(mouse, &ZAXIS, 0, ANY_AXIS, 2u));
    result("format.wheel.zero", single(mouse, &ZAXIS, 0, ANY_AXIS, 0u));
    result("format.wheel.outside", single(mouse, &ZAXIS, 4u, ANY_AXIS, 4u));
    result("format.wheel.button", single(mouse, &ZAXIS, 0, ANY_BUTTON, 4u));
    result("format.key.required", single(mouse, &KEY, 0, ANY_BUTTON, 4u));
    result("format.key.optional", single(mouse, &KEY, 0, OPTIONAL | ANY_BUTTON, 4u));
    result("format.wheel", single(mouse, &ZAXIS, 0, ANY_AXIS, 4u));
    cooperate("coop.child", mouse, child, 6u);
    cooperate("coop.child.background", mouse, child, 10u);
    cooperate("coop.owned", mouse, owned, 6u);
    simple("hidden.acquire", mouse, 7);
    state("hidden.state", mouse, 4u);
    simple("hidden.unacquire", mouse, 8);

    /* Shift の切り替えの状態を変えないように二度 (nchit と同じ)。 */
    line("last_input", take_last_input());
    line("last_input.again", take_last_input());
    bring(owner);
    simple("owner.acquire", mouse, 7);
    bring(owned);
    put("now=it\r\n");
    send(0, 0, 120, MOUSEEVENTF_WHEEL);
    simple("acquire", mouse, 7);
    state("state.first", mouse, 4u);
    send(0, 0, 120, MOUSEEVENTF_WHEEL);
    state("wheel.up", mouse, 4u);
    state("wheel.up.again", mouse, 4u);
    send(0, 0, (DWORD)-120, MOUSEEVENTF_WHEEL);
    send(0, 0, (DWORD)-240, MOUSEEVENTF_WHEEL);
    state("wheel.down.twice", mouse, 4u);
    send(0, 0, 120, MOUSEEVENTF_WHEEL);
    state("state.0", mouse, 0u);
    state("state.3", mouse, 3u);
    state("state.8", mouse, 8u);
    state("state.after_bad", mouse, 4u);
    go(150, 150);
    state("moved", mouse, 4u);
    send(0, 0, 0, MOUSEEVENTF_LEFTDOWN);
    state("pressed", mouse, 4u);
    send(0, 0, 0, MOUSEEVENTF_LEFTUP);
    result("acquired.format", single(mouse, &ZAXIS, 0, ANY_AXIS, 4u));

    /* 縦と横の軸だけの形式と、8 バイトの後ろの半分に置いた回転。 */
    other = mouse_of(input);
    cooperate("other.coop", other, owned, 6u);
    result("other.format.x", single(other, &XAXIS, 0, ANY_AXIS, 4u));
    simple("other.acquire.x", other, 7);
    go(154, 153);
    state("other.x", other, 4u);
    state("first.x", mouse, 4u);
    simple("other.unacquire.x", other, 8);
    result("other.format.y", single(other, &YAXIS, 0, ANY_AXIS, 4u));
    simple("other.acquire.y", other, 7);
    go(158, 155);
    state("other.y", other, 4u);
    simple("other.unacquire.y", other, 8);
    result("other.format.late", single(other, &ZAXIS, 4u, ANY_AXIS, 8u));
    simple("other.acquire.late", other, 7);
    send(0, 0, 120, MOUSEEVENTF_WHEEL);
    state("other.late", other, 8u);
    line("other.release", SLOT(other, 2, REFFN)(other));

    /* 持ち主が前面になると取得を失う。 */
    bring(owner);
    state("lost.state", mouse, 4u);
    simple("lost.acquire", mouse, 7);
    bring(owned);
    simple("back.acquire", mouse, 7);
    state("back.state", mouse, 4u);
    simple("unacquire", mouse, 8);
    line("mouse.release", SLOT(mouse, 2, REFFN)(mouse));
    line("input.release", SLOT(input, 2, REFFN)(input));
    DestroyWindow(owner);
    leave_keyboard_last();
    ExitProcess(42);
}
