/*
 * DirectInput の装置の一覧の外の方法: GetDeviceStatus・Initialize・FindDevice と、力の返りの無いキーボードとマウスの
 * CreateEffect・EnumEffects・GetEffectInfo・GetForceFeedbackState・SendForceFeedbackCommand・EnumCreatedEffectObjects・Escape・
 * SendDeviceData。DirectInput 8 (A と W) と版 0x700、
 * キーボードとマウス。
 *
 * ウィンドウが前面にないときは now=other と書いて 3 で終わる。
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

static const GUID CONSTANT = {0x13541c20, 0x8e33, 0x11d0, {0x9a, 0xd0, 0x00, 0xa0, 0xc9, 0xa0, 0x6e, 0x35}};
static const GUID NOTHING = {0x01234567, 0x89ab, 0xcdef, {0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef}};

IMPORT HRESULT WINAPI DirectInputCreateA(HINSTANCE instance, DWORD version, void **out, void *outer);

typedef HRESULT(WINAPI *CAPS)(void *self, DWORD *caps);
typedef HRESULT(WINAPI *STATUS)(void *self, const GUID *guid);
typedef HRESULT(WINAPI *INIT)(void *self, HINSTANCE instance, DWORD version);
typedef HRESULT(WINAPI *FIND)(void *self, const GUID *kind, const char *name, GUID *found);
typedef HRESULT(WINAPI *DEVINIT)(void *self, HINSTANCE instance, DWORD version, const GUID *guid);
typedef HRESULT(WINAPI *CREATEEFFECT)(void *self, const GUID *guid, const void *effect, void **made, void *outer);
typedef BOOL(CALLBACK *EACH)(const void *item, void *context);
typedef HRESULT(WINAPI *ENUMEFFECTS)(void *self, EACH each, void *context, DWORD type);
typedef HRESULT(WINAPI *EFFECTINFO)(void *self, void *info, const GUID *guid);
typedef HRESULT(WINAPI *STATE)(void *self, DWORD *out);
typedef HRESULT(WINAPI *COMMAND)(void *self, DWORD flags);
typedef HRESULT(WINAPI *CREATED)(void *self, EACH each, void *context, DWORD flags);
typedef HRESULT(WINAPI *ESCAPE)(void *self, void *escape);
typedef HRESULT(WINAPI *SENDDATA)(void *self, DWORD size, void *data, DWORD *count, DWORD flags);

static DWORD called;
static BOOL wide;

static BOOL CALLBACK count_one(const void *item, void *context) {
    (void)item;
    (void)context;
    called++;
    return 1;
}

static void result(const char *name, HRESULT hr) {
    put(name);
    put(" ");
    put_hex((DWORD)hr);
    put("\r\n");
}

static void listed(const char *name, HRESULT hr) {
    put(name);
    put(" ");
    put_hex((DWORD)hr);
    put(" called ");
    put_hex(called);
    put("\r\n");
    called = 0;
}

static void input_methods(void *input, HINSTANCE instance, DWORD version) {
    GUID found;
    DWORD i;
    result("status.mouse", SLOT(input, 5, STATUS)(input, &MOUSE));
    result("status.keyboard", SLOT(input, 5, STATUS)(input, &KEYS_DEVICE));
    result("status.nothing", SLOT(input, 5, STATUS)(input, &NOTHING));
    result("init.same", SLOT(input, 7, INIT)(input, instance, version));
    result("init.0500", SLOT(input, 7, INIT)(input, instance, 0x0500u));
    result("init.0700", SLOT(input, 7, INIT)(input, instance, 0x0700u));
    result("init.0800", SLOT(input, 7, INIT)(input, instance, 0x0800u));
    result("init.0900", SLOT(input, 7, INIT)(input, instance, 0x0900u));
    result("init.0", SLOT(input, 7, INIT)(input, instance, 0));
    result("init.no_instance", SLOT(input, 7, INIT)(input, NULL, version));
    result("init.bad_instance", SLOT(input, 7, INIT)(input, (HINSTANCE)0x1234, version));
    for (i = 0; i < sizeof found; i++) {
        ((BYTE *)&found)[i] = 0x55;
    }
    result("find.mouse_class", SLOT(input, 8, FIND)(input, &MOUSE, wide ? (const char *)L"sake-no-such-device" : "sake-no-such-device", &found));
    result("find.nothing", SLOT(input, 8, FIND)(input, &NOTHING, "sake-no-such-device", &found));
    line("find.untouched", ((BYTE *)&found)[0] == 0x55);
    result("status.null", SLOT(input, 5, STATUS)(input, NULL));
    result("find.null_name", SLOT(input, 8, FIND)(input, &NOTHING, NULL, &found));
    result("find.null_out", SLOT(input, 8, FIND)(input, &NOTHING, "sake-no-such-device", NULL));
}

static void forces(const char *phase, void *d) {
    DWORD state = 0x55555555u, count, i;
    DWORD info[138];
    /* DIEFFESCAPE。番地の欄があるので x64 では 40 バイト。 */
    DWORD escape[10] = {sizeof(void *) == 8 ? 40u : 24u, 0, 0, 0, 0, 0, 0, 0, 0, 0};
    DWORD record[5] = {0, 0, 0, 0, 0};
    void *made = (void *)0x55555555u;
    static const DWORD commands[] = {0, 1, 2, 4, 8, 0x10, 0x20, 3, 0x40};
    put("-- ");
    put(phase);
    put("\r\n");
    called = 0;
    listed("effects.all", SLOT(d, 19, ENUMEFFECTS)(d, count_one, NULL, 0));
    listed("effects.constant", SLOT(d, 19, ENUMEFFECTS)(d, count_one, NULL, 1));
    listed("effects.bad_type", SLOT(d, 19, ENUMEFFECTS)(d, count_one, NULL, 0xF0));
    listed("effects.null_callback", SLOT(d, 19, ENUMEFFECTS)(d, NULL, NULL, 0));
    for (i = 0; i < 138; i++) {
        info[i] = 0x55555555u;
    }
    info[0] = wide ? 552 : 292;
    result("effect_info.constant", SLOT(d, 20, EFFECTINFO)(d, info, &CONSTANT));
    result("effect_info.nothing", SLOT(d, 20, EFFECTINFO)(d, info, &NOTHING));
    info[0] = wide ? 292 : 552;
    result("effect_info.other_size", SLOT(d, 20, EFFECTINFO)(d, info, &CONSTANT));
    result("effect_info.null", SLOT(d, 20, EFFECTINFO)(d, NULL, &CONSTANT));
    info[0] = 4;
    result("effect_info.bad_size", SLOT(d, 20, EFFECTINFO)(d, info, &CONSTANT));
    line("effect_info.untouched", info[1] == 0x55555555u);
    result("create_effect", SLOT(d, 18, CREATEEFFECT)(d, &CONSTANT, NULL, &made, NULL));
    line("create_effect.out", (DWORD)(__UINTPTR_TYPE__)made);
    made = (void *)0x55555555u;
    result("create_effect.nothing", SLOT(d, 18, CREATEEFFECT)(d, &NOTHING, NULL, &made, NULL));
    line("create_effect.nothing.out", (DWORD)(__UINTPTR_TYPE__)made);
    result("ff_state", SLOT(d, 21, STATE)(d, &state));
    line("ff_state.value", state);
    result("ff_state.null", SLOT(d, 21, STATE)(d, NULL));
    for (i = 0; i < sizeof commands / sizeof commands[0]; i++) {
        put("command ");
        put_hex(commands[i]);
        result("", SLOT(d, 22, COMMAND)(d, commands[i]));
    }
    listed("created", SLOT(d, 23, CREATED)(d, count_one, NULL, 0));
    listed("created.bad_flags", SLOT(d, 23, CREATED)(d, count_one, NULL, 1));
    listed("created.null_callback", SLOT(d, 23, CREATED)(d, NULL, NULL, 0));
    result("escape", SLOT(d, 24, ESCAPE)(d, escape));
    result("escape.null", SLOT(d, 24, ESCAPE)(d, NULL));
    escape[0] = 4;
    result("escape.bad_size", SLOT(d, 24, ESCAPE)(d, escape));
    result("create_effect.null_out", SLOT(d, 18, CREATEEFFECT)(d, &CONSTANT, NULL, NULL, NULL));
    result("create_effect.null_guid", SLOT(d, 18, CREATEEFFECT)(d, NULL, NULL, &made, NULL));
    count = 0;
    result("send.none", SLOT(d, 26, SENDDATA)(d, 20, record, &count, 0));
    line("send.none.count", count);
    count = 1;
    result("send.one", SLOT(d, 26, SENDDATA)(d, 20, record, &count, 0));
    line("send.one.count", count);
    count = 1;
    result("send.size16", SLOT(d, 26, SENDDATA)(d, 16, record, &count, 0));
    line("send.size16.count", count);
}

static void device_methods(void *d, const GUID *own, const GUID *other, HINSTANCE instance, DWORD version, HWND window, const DATAFORMAT *format) {
    DWORD caps[11], i;
    result("device.init.same", SLOT(d, 17, DEVINIT)(d, instance, version, own));
    result("device.init.other", SLOT(d, 17, DEVINIT)(d, instance, version, other));
    result("device.init.nothing", SLOT(d, 17, DEVINIT)(d, instance, version, &NOTHING));
    result("device.init.bad_version", SLOT(d, 17, DEVINIT)(d, instance, 0x0900u, own));
    result("device.init.0500", SLOT(d, 17, DEVINIT)(d, instance, 0x0500u, own));
    result("device.init.0700", SLOT(d, 17, DEVINIT)(d, instance, 0x0700u, own));
    result("device.init.0800", SLOT(d, 17, DEVINIT)(d, instance, 0x0800u, own));
    result("device.init.0", SLOT(d, 17, DEVINIT)(d, instance, 0, own));
    result("device.init.no_instance", SLOT(d, 17, DEVINIT)(d, NULL, version, own));
    result("device.init.bad_instance", SLOT(d, 17, DEVINIT)(d, (HINSTANCE)0x1234, version, own));
    result("device.init.null_guid", SLOT(d, 17, DEVINIT)(d, instance, version, NULL));
    for (i = 0; i < 11; i++) {
        caps[i] = 0;
    }
    caps[0] = sizeof caps;
    result("device.caps", SLOT(d, 3, CAPS)(d, caps));
    line("device.type", caps[2]);
    forces("fresh", d);
    result("format", SLOT(d, 11, SETFORMAT)(d, format));
    result("coop.background", SLOT(d, 13, SETCOOP)(d, window, 2u | 8u));
    result("acquire", SLOT(d, 7, PLAIN)(d));
    forces("background", d);
    result("device.init.acquired", SLOT(d, 17, DEVINIT)(d, instance, version, own));
    result("unacquire", SLOT(d, 8, PLAIN)(d));
}

static OBJECTFORMAT key_objects[256];
static DATAFORMAT c_keys;
static OBJECTFORMAT mouse_objects[7];
static DATAFORMAT c_mouse;

static const GUID XAXIS = {0xa36d02e0, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID YAXIS = {0xa36d02e1, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID ZAXIS = {0xa36d02e2, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};

static OBJECTFORMAT key_objects[256];
static DATAFORMAT c_keys;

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

static void one_device(void *input, const char *name, const GUID *own, const GUID *other, DWORD version, HWND window, HINSTANCE instance, const DATAFORMAT *format) {
    void *d = NULL;
    put("== ");
    put(name);
    put("\r\n");
    result("device.create", SLOT(input, 3, CREATEDEVICE)(input, own, &d, NULL));
    if (d == NULL) {
        return;
    }
    device_methods(d, own, other, instance, version, window, format);
    SLOT(d, 2, PLAIN)(d);
}

static void run(void *input, DWORD version, HWND window, HINSTANCE instance) {
    line("version", version);
    if (input == NULL) {
        put("no input\r\n");
        return;
    }
    input_methods(input, instance, version);
    one_device(input, "keyboard", &KEYS_DEVICE, &MOUSE, version, window, instance, &c_keys);
    one_device(input, "mouse", &MOUSE, &KEYS_DEVICE, version, window, instance, &c_mouse);
    SLOT(input, 2, PLAIN)(input);
}

void entry(void) {
    WNDCLASSA wc = {0};
    HWND window;
    void *input = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeDinputMethods";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDinputMethods", "methods", WS_POPUP, 60, 60, 120, 90, NULL, NULL, wc.instance, NULL);
    line("window", window != NULL);
    formats();
    bring(window);
    line("create8", (DWORD)DirectInput8Create(wc.instance, DIRECTINPUT_VERSION, &IID_DI8A, &input, NULL));
    run(input, DIRECTINPUT_VERSION, window, wc.instance);
    input = NULL;
    wide = 1;
    line("create8w", (DWORD)DirectInput8Create(wc.instance, DIRECTINPUT_VERSION, &IID_DI8W, &input, NULL));
    run(input, DIRECTINPUT_VERSION, window, wc.instance);
    wide = 0;
    input = NULL;
    line("create7", (DWORD)DirectInputCreateA(wc.instance, 0x0700u, &input, NULL));
    run(input, 0x0700u, window, wc.instance);
    put("dinputmethods: end\r\n");
    ExitProcess(42);
}
