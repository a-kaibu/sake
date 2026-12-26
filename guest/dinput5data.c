
/*
 * DINPUT.dll の DirectInputCreateA (版 0x500 と 0x700) の装置の GetProperty・SetProperty・GetDeviceData・SetEventNotification。
 *
 * ウィンドウが前面にないときは、入力を送らずに now=other と書いて 3 で終わる。
 */
#include "out.h"
#include "input.h"
#include "dinput.h"

static const GUID MOUSE = {0x6f1d2b60, 0xd5a0, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID KEYS_DEVICE = {0x6f1d2b61, 0xd5a0, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};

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

static BOOL mouse_kind;

typedef struct {
    DWORD size, header, object, how, data, high;
} PROPDW;

typedef struct {
    DWORD ofs, data, time, seq, app;
} DATA;

typedef HRESULT(WINAPI *GETPROP)(void *self, const void *id, void *header);
typedef HRESULT(WINAPI *SETPROP)(void *self, const void *id, const void *header);
typedef HRESULT(WINAPI *GETDATA)(void *self, DWORD object_size, DATA *data, DWORD *count, DWORD flags);

static void number(const char *before, DWORD v) {
    put(before);
    put_hex(v);
}

static void result(const char *name, HRESULT hr) {
    put(name);
    number(" ", (DWORD)hr);
    put("\r\n");
}

static void set_prop(const char *name, void *d, DWORD id, DWORD size, DWORD header, DWORD object, DWORD how, DWORD data) {
    PROPDW p;
    p.size = size;
    p.header = header;
    p.object = object;
    p.how = how;
    p.data = data;
    p.high = data;
    result(name, SLOT(d, 6, SETPROP)(d, (const void *)id, &p));
}

static void get_prop(const char *name, void *d, DWORD id, DWORD size, DWORD header, DWORD object, DWORD how) {
    PROPDW p;
    HRESULT hr;
    p.size = size;
    p.header = header;
    p.object = object;
    p.how = how;
    p.data = 0x55555555u;
    p.high = 0x55555555u;
    hr = SLOT(d, 5, GETPROP)(d, (const void *)id, &p);
    put(name);
    number(" ", (DWORD)hr);
    number(" data ", p.data);
    number(" high ", p.high);
    put("\r\n");
}

static DWORD last_seq, last_time, axis_last[3];
static BOOL axis_seen[3];
static BOOL absolute_axes;

static void data(const char *name, void *d, DWORD object_size, BOOL with_data, DWORD capacity, BOOL with_count, DWORD flags) {
    static DATA items[64];
    DWORD count = capacity, i;
    HRESULT hr;
    for (i = 0; i < sizeof items; i++) {
        ((BYTE *)items)[i] = 0x55;
    }
    hr = SLOT(d, 10, GETDATA)(d, object_size, with_data ? items : NULL, with_count ? &count : NULL, flags);
    put(name);
    number(" ", (DWORD)hr);
    if (with_count) {
        number(" count ", count);
    }
    put("\r\n");
    if (hr < 0 || !with_count || !with_data) {
        return;
    }
    if (object_size != 16) {
        DWORD touched = 0;
        for (i = 0; i < sizeof items; i++) {
            touched += ((BYTE *)items)[i] != 0x55;
        }
        line("    touched", touched);
        return;
    }
    for (i = 0; i < count && i < 64; i++) {
        DATA *e = (DATA *)((BYTE *)items + 16 * i);
        number("    ofs ", e->ofs);
        if (absolute_axes && e->ofs < 12) {
            if (axis_seen[e->ofs / 4]) {
                number(" moved ", e->data - axis_last[e->ofs / 4]);
            } else {
                put(" first");
                axis_seen[e->ofs / 4] = TRUE;
            }
            axis_last[e->ofs / 4] = e->data;
        } else {
            number(" data ", e->data);
        }
        number(" dseq ", e->seq - last_seq);
        number(" later ", e->time >= last_time);
        put("\r\n");
        last_seq = e->seq;
        last_time = e->time;
    }
}


static void go(LONG x, LONG y) {
    send(x * 64 + 32, (y * 65536 + 32768) / 768, 0, 0x8001u);
}

/* マウスの事象を一通り: 動き (x と y を一度に)・ホイール・左ボタンの押し離し。 */
static void mouse_events(void) {
    go(120, 105);
    go(123, 110);
    send(0, 0, 240, MOUSEEVENTF_WHEEL);
    send(0, 0, 0, MOUSEEVENTF_LEFTDOWN);
    send(0, 0, 0, MOUSEEVENTF_LEFTUP);
}

static void keys(void) {
    key(0x1E, 0x41, TRUE);
    key(0x30, 0x42, TRUE);
    key(0x1E, 0x41, TRUE);
    key(0x1E, 0x41, FALSE);
    key(0x30, 0x42, FALSE);
}

static void *device_of(void *input, const GUID *guid) {
    void *d = NULL;
    SLOT(input, 3, CREATEDEVICE)(input, guid, &d, NULL);
    return d;
}


IMPORT HRESULT WINAPI DirectInputCreateA(HINSTANCE instance, DWORD version, void **out, void *outer);
typedef HRESULT(WINAPI *SETEVENT)(void *self, HANDLE event);

static void prop(const char *name, void *d, DWORD id, DWORD size, DWORD object, DWORD how) {
    get_prop(name, d, id, size, 16, object, how);
}

static void events(void) {
    if (mouse_kind) {
        mouse_events();
    } else {
        keys();
    }
}

static void signalled(const char *name, HANDLE event) {
    put(name);
    number(" ", WaitForSingleObject(event, 0));
    put("\r\n");
}

static void sequence(void *d, void *window) {
    HANDLE event = CreateEventA(NULL, FALSE, FALSE, NULL), other = CreateEventA(NULL, FALSE, FALSE, NULL);
    DWORD size;
    data("data.no_format", d, 16, TRUE, 16, TRUE, 0);
    data("data.size20.no_format", d, 20, TRUE, 16, TRUE, 0);
    result("event.no_format", SLOT(d, 12, SETEVENT)(d, event));
    result("event.clear", SLOT(d, 12, SETEVENT)(d, NULL));
    result("format", SLOT(d, 11, SETFORMAT)(d, mouse_kind ? &c_mouse : &c_keys));
    result("coop", SLOT(d, 13, SETCOOP)(d, window, 2u | 4u));
    prop("buffer.get.default", d, 1, 20, 0, 0);
    prop("mode.get.default", d, 2, 20, 0, 0);
    prop("gran.get", d, 3, 20, mouse_kind ? 8 : 0x1E, 1);
    prop("range.get", d, 4, 24, 0, 1);
    prop("gain.get", d, 7, 20, 0, 0);
    prop("keyname.get", d, 20, 536, mouse_kind ? 12 : 0x1E, 1);
    prop("scancode.get", d, 23, 20, mouse_kind ? 12 : 0x1E, 1);
    prop("appdata.get", d, 22, 20, mouse_kind ? 0 : 0x1E, 1);
    set_prop("appdata.set", d, 22, 20, 16, mouse_kind ? 0 : 0x1E, 1, 0x111);
    prop("username.get", d, 25, 536, 0, 0);
    set_prop("gain.set", d, 7, 20, 16, 0, 0, 100);
    prop("gain.after", d, 7, 20, 0, 0);
    set_prop("mode.set.bad", d, 2, 20, 16, 0, 0, 2);
    set_prop("mode.set.abs", d, 2, 20, 16, 0, 0, 0);
    prop("mode.get.abs", d, 2, 20, 0, 0);
    set_prop("mode.set.rel", d, 2, 20, 16, 0, 0, 1);
    set_prop("range.set", d, 4, 24, 16, 0, 1, 100);
    set_prop("gran.set", d, 3, 20, 16, mouse_kind ? 8 : 0x1E, 1, 100);
    set_prop("deadzone.set", d, 5, 20, 16, 0, 0, 100);
    set_prop("buffer.set", d, 1, 20, 16, 0, 0, 8);
    result("event.set", SLOT(d, 12, SETEVENT)(d, event));
    result("event.set.other", SLOT(d, 12, SETEVENT)(d, other));
    result("event.set.bad", SLOT(d, 12, SETEVENT)(d, (HANDLE)0x1234));
    go(120, 105);
    result("acquire", SLOT(d, 7, PLAIN)(d));
    signalled("event.after_acquire", event);
    result("event.set.acquired", SLOT(d, 12, SETEVENT)(d, NULL));
    data("data.empty", d, 16, TRUE, 16, TRUE, 0);
    data("data.bad_flags", d, 16, TRUE, 16, TRUE, 2);
    events();
    signalled("event.after_input", event);
    signalled("event.again", event);
    data("data.size0", d, 0, TRUE, 16, TRUE, 0);
    data("data.size12", d, 12, TRUE, 16, TRUE, 0);
    data("data.size24", d, 24, TRUE, 16, TRUE, 0);
    data("data.size20", d, 20, TRUE, 16, TRUE, 1);
    data("data.peek.two", d, 16, TRUE, 2, TRUE, 1);
    data("data.two", d, 16, TRUE, 2, TRUE, 0);
    data("data.rest", d, 16, TRUE, 16, TRUE, 0);
    data("data.after", d, 16, TRUE, 16, TRUE, 0);
    for (size = 0; size < 2; size++) {
        events();
        events();
    }
    data("data.overflow", d, 16, TRUE, 16, TRUE, 0);
    events();
    data("data.null", d, 16, FALSE, 0xFFFFFFFFu, TRUE, 0);
    if (mouse_kind) {
        go(130, 111);
    }
    data("data.moved", d, 16, TRUE, 16, TRUE, 0);
    result("unacquire", SLOT(d, 8, PLAIN)(d));
    data("data.size20.unacquired", d, 20, TRUE, 16, TRUE, 0);
    data("data.unacquired", d, 16, TRUE, 16, TRUE, 0);
    result("event.clear.after", SLOT(d, 12, SETEVENT)(d, NULL));
}

static void run(DWORD version, HWND window, HINSTANCE instance) {
    void *input = NULL, *mouse, *keys_device;
    line("version", version);
    line("create", (DWORD)DirectInputCreateA(instance, version, &input, NULL));
    if (input == NULL) {
        return;
    }
    mouse = device_of(input, &MOUSE);
    keys_device = device_of(input, &KEYS_DEVICE);
    put("== mouse\r\n");
    mouse_kind = TRUE;
    sequence(mouse, window);
    put("== keyboard\r\n");
    mouse_kind = FALSE;
    sequence(keys_device, window);
    SLOT(mouse, 2, PLAIN)(mouse);
    SLOT(keys_device, 2, PLAIN)(keys_device);
    SLOT(input, 2, PLAIN)(input);
}

void entry(void) {
    WNDCLASSA wc = {0};
    HWND window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeDinput5Data";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDinput5Data", "buffer", WS_POPUP, 60, 60, 120, 90, NULL, NULL, wc.instance, NULL);
    line("window", window != NULL);
    formats();
    bring(window);
    run(0x700u, window, wc.instance);
    run(0x500u, window, wc.instance);
    put("dinput5data: end\r\n");
    ExitProcess(42);
}
