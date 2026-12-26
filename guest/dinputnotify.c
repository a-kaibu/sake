
/*
 * DirectInput 8 のキーボードとマウスの SetEventNotification。
 *
 * ウィンドウが前面にないときは、入力を送らずに now=other と書いて 3 で終わる。
 */
#include "out.h"
#include "input.h"
#include "dinput.h"

static const GUID MOUSE = {0x6f1d2b60, 0xd5a0, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID KEYS_DEVICE = {0x6f1d2b61, 0xd5a0, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID INPUT8A = {0xbf798030, 0x483a, 0x4da2, {0xaa, 0x99, 0x5d, 0x64, 0xed, 0x36, 0x97, 0x00}};

static HANDLE idle;
static HWND front;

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

/*
 * ウィンドウを見せて前面にし、前面になったことを確かめる。入力を受けていないプロセスは前面を取れない (CI の Windows のコンソールの
 * ウィンドウが前面のまま残る) ので、取れなければ Alt を一度押して離し、入力を送ったプロセスになってからもう一度前面にする。
 */
static void bring(HWND window) {
    static INPUT alt[2];
    ShowWindow(window, SW_SHOWNORMAL);
    SetForegroundWindow(window);
    settle();
    if (GetForegroundWindow() != window) {
        alt[0].type = alt[1].type = INPUT_KEYBOARD;
        alt[0].u.ki.vk = alt[1].u.ki.vk = 0x12;
        alt[0].u.ki.scan = alt[1].u.ki.scan = 0x38;
        alt[1].u.ki.flags = KEYEVENTF_KEYUP;
        SendInput(2, alt, sizeof(INPUT));
        SetForegroundWindow(window);
        settle();
    }
    front = window;
    require_front();
}


static void key(WORD scan, WORD vk, BOOL down) {
    INPUT input;
    BYTE *bytes = (BYTE *)&input;
    DWORD i;
    require_front();
    for (i = 0; i < sizeof input; i++) {
        bytes[i] = 0;
    }
    input.type = INPUT_KEYBOARD;
    input.u.ki.vk = vk;
    input.u.ki.scan = scan;
    input.u.ki.flags = down ? 0 : KEYEVENTF_KEYUP;
    if (SendInput(1, &input, sizeof input) != 1) {
        put("send failed\r\n");
    }
    settle();
}



static OBJECTFORMAT mouse_objects[7];
static OBJECTFORMAT key_objects[256];
static DATAFORMAT c_mouse, c_keys;

static const GUID XAXIS = {0xa36d02e0, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID YAXIS = {0xa36d02e1, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID ZAXIS = {0xa36d02e2, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};

/* dinput.h の c_dfDIMouse と c_dfDIKeyboard。 */
static void formats(void) {
    static const GUID *const axes[3] = {&XAXIS, &YAXIS, &ZAXIS};
    DWORD i;
    for (i = 0; i < 7; i++) {
        mouse_objects[i].guid = i < 3 ? axes[i] : NULL;
        mouse_objects[i].offset = i < 3 ? i * 4 : 12 + (i - 3);
        mouse_objects[i].type = i < 3 ? (i == 2 ? 0x80FFFF03u : 0x00FFFF03u) : (i < 5 ? 0x00FFFF0Cu : 0x80FFFF0Cu);
        mouse_objects[i].flags = 0;
    }
    c_mouse.size = sizeof c_mouse;
    c_mouse.object_size = sizeof mouse_objects[0];
    c_mouse.flags = 2;
    c_mouse.data_size = 16;
    c_mouse.count = 7;
    c_mouse.objects = mouse_objects;
    for (i = 0; i < 256; i++) {
        key_objects[i].guid = &KEY;
        key_objects[i].offset = i;
        key_objects[i].type = 0x8000000Cu | (i << 8);
        key_objects[i].flags = 0;
    }
    c_keys.size = sizeof c_keys;
    c_keys.object_size = sizeof key_objects[0];
    c_keys.flags = 2;
    c_keys.data_size = 256;
    c_keys.count = 256;
    c_keys.objects = key_objects;
}

typedef HRESULT(WINAPI *NOTIFY)(void *self, HANDLE event);
typedef HRESULT(WINAPI *SETPROP)(void *self, const void *id, const void *header);
typedef struct {
    DWORD size, header, object, how, data;
} PROPDW;

IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT HANDLE WINAPI CreateMutexA(void *attributes, BOOL owned, const char *name);

static void number(const char *before, DWORD v) {
    put(before);
    put_hex(v);
}

static void result(const char *name, HRESULT hr) {
    put(name);
    number(" ", (DWORD)hr);
    put("\r\n");
}

static void signalled(const char *name, HANDLE event) {
    put(name);
    number(" ", WaitForSingleObject(event, 50));
    put("\r\n");
}

static void *device_of(void *input, const GUID *guid) {
    void *d = NULL;
    SLOT(input, 3, CREATEDEVICE)(input, guid, &d, NULL);
    return d;
}

static void buffer(void *d, DWORD size) {
    PROPDW p;
    p.size = 20;
    p.header = 16;
    p.object = 0;
    p.how = 0;
    p.data = size;
    result("buffer", SLOT(d, 6, SETPROP)(d, (const void *)1, &p));
}

#define NOTIFY_OF(d, e) SLOT(d, 12, NOTIFY)(d, e)
#define ACQUIRE(d) SLOT(d, 7, PLAIN)(d)
#define UNACQUIRE(d) SLOT(d, 8, PLAIN)(d)

static HWND peer;
static volatile LONG asked, done;

/* 別のスレッドのウィンドウ: 頼まれるたびに見せて前面になる。 */
static DWORD WINAPI peer_thread(LPVOID parameter) {
    MSG msg;
    BOOL shown = FALSE;
    peer = CreateWindowExA(0, "SakeDinputNotify", "other", WS_POPUP, 400, 60, 120, 90, NULL, NULL, (HINSTANCE)parameter, NULL);
    for (;;) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&msg);
        }
        if (asked != done) {
            if (!shown) {
                ShowWindow(peer, SW_SHOWNORMAL);
                shown = TRUE;
            }
            SetForegroundWindow(peer);
            done = asked;
        }
        WaitForSingleObject(idle, 5);
    }
}

/* 別のスレッドのウィンドウを前面にして、こちらのウィンドウを非活性にする。 */
static void to_peer(void) {
    asked++;
    while (done != asked) {
        WaitForSingleObject(idle, 5);
    }
    settle();
}

void entry(void) {
    WNDCLASSA wc = {0};
    HWND window;
    void *input = NULL, *mouse, *keys;
    HANDLE manual, second, automatic;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    manual = CreateEventA(NULL, TRUE, FALSE, NULL);
    second = CreateEventA(NULL, TRUE, FALSE, NULL);
    automatic = CreateEventA(NULL, FALSE, FALSE, NULL);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeDinputNotify";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDinputNotify", "notify", WS_POPUP, 60, 60, 120, 90, NULL, NULL, wc.instance, NULL);
    line("window", window != NULL);
    line("input", (DWORD)DirectInput8Create(wc.instance, 0x800u, &INPUT8A, &input, NULL));
    if (input == NULL) {
        ExitProcess(1);
    }
    formats();
    bring(window);
    CreateThread(NULL, 0, peer_thread, wc.instance, 0, NULL);
    send((120 * 64) + 32, (100 * 65536 + 32768) / 768, 0, 0x8001u);
    mouse = device_of(input, &MOUSE);
    keys = device_of(input, &KEYS_DEVICE);

    put("== checks\r\n");
    result("no_format.set", NOTIFY_OF(mouse, manual));
    result("no_format.clear", NOTIFY_OF(mouse, NULL));
    result("format", SLOT(mouse, 11, SETFORMAT)(mouse, &c_mouse));
    result("format", SLOT(keys, 11, SETFORMAT)(keys, &c_keys));
    result("coop", SLOT(mouse, 13, SETCOOP)(mouse, window, 2u | 4u));
    result("coop", SLOT(keys, 13, SETCOOP)(keys, window, 2u | 4u));
    result("clear.unset", NOTIFY_OF(mouse, NULL));
    result("bad.mutex", NOTIFY_OF(mouse, CreateMutexA(NULL, FALSE, NULL)));
    result("bad.stdout", NOTIFY_OF(mouse, out));
    result("bad.invalid", NOTIFY_OF(mouse, (HANDLE)-1));
    result("bad.zero_page", NOTIFY_OF(mouse, (HANDLE)0x1234));
    result("set", NOTIFY_OF(mouse, manual));
    result("set.other_event", NOTIFY_OF(mouse, second));
    result("set.second_device", NOTIFY_OF(keys, manual));
    signalled("set.signalled", manual);

    put("== unbuffered\r\n");
    result("acquire", ACQUIRE(mouse));
    result("acquire.again", ACQUIRE(mouse));
    signalled("acquired.signalled", manual);
    result("set.acquired", NOTIFY_OF(mouse, second));
    result("clear.acquired", NOTIFY_OF(mouse, NULL));
    send(3, 0, 0, 0x0001u);
    signalled("move", manual);
    ResetEvent(manual);
    signalled("after_reset", manual);
    send(0, 0, 0, MOUSEEVENTF_LEFTDOWN);
    signalled("down", manual);
    ResetEvent(manual);
    send(0, 0, 0, MOUSEEVENTF_LEFTDOWN);
    signalled("down.again", manual);
    ResetEvent(manual);
    send(0, 0, 0, MOUSEEVENTF_LEFTUP);
    ResetEvent(manual);
    send(0, 0, 120, MOUSEEVENTF_WHEEL);
    signalled("wheel", manual);
    ResetEvent(manual);
    key(0x1E, 0x41, TRUE);
    signalled("key.on_mouse", manual);
    key(0x1E, 0x41, FALSE);
    ResetEvent(manual);
    send((121 * 64) + 32, (100 * 65536 + 32768) / 768, 0, 0x8001u);
    signalled("absolute.first", manual);
    ResetEvent(manual);
    send((121 * 64) + 32, (100 * 65536 + 32768) / 768, 0, 0x8001u);
    signalled("absolute.same", manual);
    ResetEvent(manual);
    result("unacquire", UNACQUIRE(mouse));
    signalled("unacquired", manual);
    send(3, 0, 0, 0x0001u);
    signalled("move.unacquired", manual);

    put("== keyboard\r\n");
    buffer(keys, 8);
    result("acquire", ACQUIRE(keys));
    key(0x1E, 0x41, TRUE);
    signalled("key", manual);
    ResetEvent(manual);
    key(0x1E, 0x41, TRUE);
    signalled("repeat", manual);
    ResetEvent(manual);
    key(0x1E, 0x41, FALSE);
    signalled("release", manual);
    ResetEvent(manual);
    send(3, 0, 0, 0x0001u);
    signalled("move.on_keyboard", manual);
    result("unacquire", UNACQUIRE(keys));
    result("clear", NOTIFY_OF(keys, NULL));

    put("== auto\r\n");
    result("clear", NOTIFY_OF(mouse, NULL));
    result("set", NOTIFY_OF(mouse, automatic));
    result("acquire", ACQUIRE(mouse));
    send(3, 0, 0, 0x0001u);
    signalled("move", automatic);
    signalled("move.again", automatic);
    to_peer();
    line("lost.foreground_moved", GetForegroundWindow() == peer);
    signalled("lost", automatic);
    front = peer;
    send(3, 0, 0, 0x0001u);
    signalled("lost.move", automatic);
    result("lost.set", NOTIFY_OF(mouse, NULL));
    result("lost.unacquire", UNACQUIRE(mouse));
    result("clear", NOTIFY_OF(mouse, NULL));
    SetForegroundWindow(window);
    settle();
    front = window;

    put("== closed\r\n");
    result("set", NOTIFY_OF(mouse, second));
    result("close", (HRESULT)CloseHandle(second));
    result("acquire", ACQUIRE(mouse));
    send(3, 0, 0, 0x0001u);
    result("unacquire", UNACQUIRE(mouse));
    result("clear", NOTIFY_OF(mouse, NULL));
    put("dinputnotify: end\r\n");
    ExitProcess(42);
}
