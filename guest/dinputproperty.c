/*
 * DirectInput 8 のキーボードとマウスの GetProperty・SetProperty (番号で指す場合と書き込みを含む)。答えと、書かれた語を出す。
 */
#include "out.h"
#include "input.h"
#include "dinput.h"

static const GUID MOUSE_GUID = {0x6f1d2b60, 0xd5a0, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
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

typedef HRESULT(WINAPI *GETPROP)(void *self, const void *id, void *header);
typedef HRESULT(WINAPI *SETPROP)(void *self, const void *id, const void *header);

static void number(const char *before, DWORD v) {
    put(before);
    put_hex(v);
}

static void result(const char *name, HRESULT hr) {
    put(name);
    number(" ", (DWORD)hr);
    put("\r\n");
}

static DWORD words[300];

static void fill(DWORD size, DWORD header, DWORD object, DWORD how, DWORD data) {
    DWORD i;
    for (i = 0; i < 300; i++) {
        words[i] = 0x55555555u;
    }
    words[0] = size;
    words[1] = header;
    words[2] = object;
    words[3] = how;
    words[4] = data;
}

/* 0x55555555 でない語を、番地 (語の番号) とともに出す。 */
static void written(DWORD from) {
    DWORD i, rest = 0;
    for (i = from; i < 300; i++) {
        if (words[i] != 0x55555555u) {
            if (i < from + 6) {
                number(" [", i);
                number("]=", words[i]);
            } else {
                rest += words[i] == 0 ? 1u : 0x10000u;
            }
        }
    }
    if (rest != 0) {
        number(" rest ", rest);
    }
    put("\r\n");
}

static void get(void *d, DWORD id, DWORD size, DWORD object, DWORD how) {
    HRESULT hr;
    fill(size, 16, object, how, 0x55555555u);
    hr = SLOT(d, 5, GETPROP)(d, (const void *)id, words);
    number("get ", id);
    number(" size ", size);
    number(" obj ", object);
    number(" how ", how);
    number(" ", (DWORD)hr);
    written(4);
}

static void set(void *d, DWORD id, DWORD size, DWORD object, DWORD how, DWORD data) {
    HRESULT hr;
    fill(size, 16, object, how, data);
    words[5] = data;
    hr = SLOT(d, 6, SETPROP)(d, (const void *)id, words);
    number("set ", id);
    number(" size ", size);
    number(" obj ", object);
    number(" how ", how);
    number(" data ", data);
    number(" ", (DWORD)hr);
    put("\r\n");
}


/* プロパティ `id` の構造体の大きさ (前の測定で答えのあった大きさ)。 */
static DWORD size_of(DWORD id) {
    if (id == 4 || id == 18 || id == 19) {
        return 24;
    }
    if (id == 12) {
        return 552;
    }
    if (id == 13 || id == 14 || id == 16 || id == 20 || id == 25 || id == 26) {
        return 536;
    }
    return 20;
}

static void probe(void *d, BOOL mouse) {
    static const DWORD offsets[7] = {0, 1, 4, 8, 12, 0x10, 0x1E};
    static const DWORD mouse_ids[6] = {0x001, 0x101, 0x201, 0x304, 0x704, 0x401};
    static const DWORD key_ids[6] = {0x104, 0x1C04, 0x1E04, 0x3904, 0x001, 0xEE04};
    DWORD id, k;
    for (id = 1; id <= 26; id++) {
        DWORD size = size_of(id);
        get(d, id, size, 0, 0);
        for (k = 0; k < 6; k++) {
            get(d, id, size, mouse ? mouse_ids[k] : key_ids[k], 2);
        }
        if (id == 12 || id == 20) {
            for (k = 0; k < 7; k++) {
                get(d, id, size, offsets[k], 1);
            }
        }
    }
    for (id = 3; id <= 26; id++) {
        DWORD size = size_of(id);
        set(d, id, size, 0, 0, 100);
        set(d, id, size, mouse ? 0x001u : 0x104u, 2, 100);
        set(d, id, size, mouse ? 0x304u : 0x1E04u, 2, 100);
        set(d, id, size, 0, 1, 100);
        get(d, id, size, 0, 0);
        get(d, id, size, mouse ? 0x001u : 0x104u, 2);
    }
}

typedef struct {
    DWORD ofs, data, time, seq, app;
} DATA;

typedef HRESULT(WINAPI *GETDATA)(void *self, DWORD object_size, DATA *data, DWORD *count, DWORD flags);
typedef HRESULT(WINAPI *PLAIN)(void *self);
typedef HRESULT(WINAPI *SETCOOP)(void *self, HWND window, DWORD flags);
static DWORD last_seq, last_time, axis_last[3];
static BOOL axis_seen[3];
static BOOL absolute_axes;

static void data(const char *name, void *d, DWORD object_size, BOOL with_data, DWORD capacity, BOOL with_count, DWORD flags) {
    static DATA items[64];
    DWORD count = capacity, i;
    HRESULT hr;
    for (i = 0; i < 64; i++) {
        items[i].ofs = 0x55555555u;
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
    for (i = 0; i < count && i < 64; i++) {
        DATA *e = object_size == 16 ? (DATA *)((BYTE *)items + 16 * i) : &items[i];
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
        if (object_size == 20) {
            number(" app ", e->app);
        }
        put("\r\n");
        last_seq = e->seq;
        last_time = e->time;
    }
}


static void go(LONG x, LONG y) {
    send(x * 64 + 32, (y * 65536 + 32768) / 768, 0, 0x8001u);
}

/* マウスの事象を一通り: 動き (x と y を一度に)・ホイール・左ボタンの押し離し。 */
/* DIPROP_APPDATA を据えて、緩衝した出来事に出る値を見る。 */
static void appdata(void *d, BOOL mouse, HWND window) {
    put("appdata\r\n");
    result("coop", SLOT(d, 13, SETCOOP)(d, window, 2u | 4u));
    set(d, 1, 20, 0, 0, 16);
    if (mouse) {
        set(d, 22, 20, 0x001u, 2, 0x111);
        set(d, 22, 20, 0x304u, 2, 0x222);
        set(d, 22, 20, 4, 1, 0x333);
    } else {
        set(d, 22, 20, 0x104u, 2, 0x111);
        set(d, 22, 20, 0x1C04u, 2, 0x222);
        set(d, 22, 20, 0x1E, 1, 0x333);
    }
    result("acquire", SLOT(d, 7, PLAIN)(d));
    set(d, 22, 20, mouse ? 0x001u : 0x104u, 2, 0x444);
    get(d, 22, 20, mouse ? 0x001u : 0x104u, 2);
    if (mouse) {
        go(120, 105);
        go(130, 115);
        send(0, 0, 0, MOUSEEVENTF_LEFTDOWN);
        send(0, 0, 0, MOUSEEVENTF_LEFTUP);
    } else {
        key(0x01, 0x1B, TRUE);
        key(0x01, 0x1B, FALSE);
        key(0x1C, 0x0D, TRUE);
        key(0x1C, 0x0D, FALSE);
        key(0x1E, 0x41, TRUE);
        key(0x1E, 0x41, FALSE);
        key(0x02, 0x31, TRUE);
        key(0x02, 0x31, FALSE);
    }
    data("data", d, 20, TRUE, 16, TRUE, 0);
    result("unacquire", SLOT(d, 8, PLAIN)(d));
    result("format.again", SLOT(d, 11, SETFORMAT)(d, mouse ? &c_mouse : &c_keys));
    get(d, 22, 20, mouse ? 0x001u : 0x104u, 2);
}

static void run(const char *name, void *input, const GUID *guid, BOOL mouse, const DATAFORMAT *format, HWND window) {
    void *d = NULL;
    SLOT(input, 3, CREATEDEVICE)(input, guid, &d, NULL);
    put("== ");
    put(name);
    put("\r\n");
    result("format", SLOT(d, 11, SETFORMAT)(d, format));
    probe(d, mouse);
    appdata(d, mouse, window);
}

void entry(void) {
    static WNDCLASSA wc;
    HWND window;
    void *input = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("input", (DWORD)DirectInput8Create(GetModuleHandleA(NULL), 0x800u, &INPUT8A, &input, NULL));
    if (input == NULL) {
        ExitProcess(1);
    }
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeDinputProperty";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDinputProperty", "property", WS_POPUP, 60, 60, 120, 90, NULL, NULL, wc.instance, NULL);
    line("window", window != NULL);
    formats();
    bring(window);
    run("mouse", input, &MOUSE_GUID, TRUE, &c_mouse, window);
    run("keyboard", input, &KEYS_DEVICE, FALSE, &c_keys, window);
    put("dinputproperty: end\r\n");
    ExitProcess(42);
}
