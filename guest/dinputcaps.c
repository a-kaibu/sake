/*
 * DirectInput 8 と DirectInput (DINPUT.dll 版 0x500) のキーボードとマウスの Poll・GetCapabilities の測定。
 * 答えと、書かれたバイトを出す。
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
typedef HRESULT(WINAPI *CAPS)(void *self, void *caps);

IMPORT HRESULT WINAPI DirectInputCreateA(HINSTANCE instance, DWORD version, void **out, void *outer);

static void number(const char *before, DWORD v) {
    put(before);
    put_hex(v);
}

static void result(const char *name, HRESULT hr) {
    put(name);
    number(" ", (DWORD)hr);
    put("\r\n");
}

static DWORD words[160];

static void fill(DWORD size, DWORD header, DWORD object, DWORD how, DWORD data) {
    DWORD i;
    for (i = 0; i < 160; i++) {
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
    DWORD i;
    for (i = from; i < 160; i++) {
        if (words[i] != 0x55555555u) {
            number(" [", i);
            number("]=", words[i]);
        }
    }
    put("\r\n");
}



static void caps(void *d, DWORD size) {
    HRESULT hr;
    fill(size, 0, 0, 0, 0);
    words[1] = words[2] = words[3] = words[4] = 0x55555555u;
    hr = SLOT(d, 3, CAPS)(d, words);
    number("caps ", size);
    number(" ", (DWORD)hr);
    written(1);
}

static void probe(void *d) {
    static const DWORD sizes[4] = {0, 0x18, 0x2C, 0x20};
    DWORD i;
    result("poll.unformatted", SLOT(d, 25, PLAIN)(d));
    for (i = 0; i < 4; i++) {
        caps(d, sizes[i]);
    }
    result("caps.null", SLOT(d, 3, CAPS)(d, NULL));
}

static void states(void *d, HWND window) {
    result("poll.idle", SLOT(d, 25, PLAIN)(d));
    result("coop", SLOT(d, 13, SETCOOP)(d, window, 2u | 4u));
    result("acquire.unformatted", SLOT(d, 7, PLAIN)(d));
}

static void *device_of(void *input, const GUID *guid) {
    void *d = NULL;
    SLOT(input, 3, CREATEDEVICE)(input, guid, &d, NULL);
    return d;
}

static HWND peer;
static volatile LONG asked, done;

/* 別のスレッドのウィンドウ: 頼まれるたびに見せて前面になる。 */
static DWORD WINAPI peer_thread(LPVOID parameter) {
    MSG msg;
    BOOL shown = FALSE;
    peer = CreateWindowExA(0, "SakeDinputCaps", "other", WS_POPUP, 300, 60, 50, 50, NULL, NULL, (HINSTANCE)parameter, NULL);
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

static void run(const char *name, void *input, const GUID *guid, const DATAFORMAT *format, HWND window) {
    void *d = device_of(input, guid);
    put("== ");
    put(name);
    put("\r\n");
    probe(d);
    states(d, window);
    result("format", SLOT(d, 11, SETFORMAT)(d, format));
    result("acquire", SLOT(d, 7, PLAIN)(d));
    result("poll.acquired", SLOT(d, 25, PLAIN)(d));
    caps(d, 0x2C);
    to_peer();
    result("poll.lost", SLOT(d, 25, PLAIN)(d));
    result("poll.lost.again", SLOT(d, 25, PLAIN)(d));
    SetForegroundWindow(window);
    settle();
    result("unacquire", SLOT(d, 8, PLAIN)(d));
    result("poll.released", SLOT(d, 25, PLAIN)(d));
}

void entry(void) {
    WNDCLASSA wc = {0};
    HWND window;
    void *input = NULL, *classic = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeDinputCaps";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDinputCaps", "caps", WS_POPUP, 60, 60, 120, 90, NULL, NULL, wc.instance, NULL);
    line("window", window != NULL);
    line("input", (DWORD)DirectInput8Create(wc.instance, 0x800u, &INPUT8A, &input, NULL));
    line("classic", (DWORD)DirectInputCreateA(wc.instance, 0x500u, &classic, NULL));
    if (input == NULL || classic == NULL) {
        ExitProcess(1);
    }
    formats();
    bring(window);
    CreateThread(NULL, 0, peer_thread, wc.instance, 0, NULL);
    run("mouse8", input, &MOUSE, &c_mouse, window);
    run("keyboard8", input, &KEYS_DEVICE, &c_keys, window);
    run("mouse5", classic, &MOUSE, &c_mouse, window);
    run("keyboard5", classic, &KEYS_DEVICE, &c_keys, window);
    put("dinputcaps: end\r\n");
    ExitProcess(42);
}
