/*
 * DirectInput 8 の縦の測定 (体験版 e155、NeXAS の使い方): DirectInput8Create の行列 (版・IID・NULL)、照会と参照の数、
 * EnumDevices (DI8DEVCLASS_GAMECTRL、DIEDFL_ATTACHEDONLY)、キーボードの CreateDevice・SetDataFormat・SetCooperativeLevel・
 * Acquire・GetDeviceState・Unacquire。協調レベルは体験版の DISCL_NONEXCLUSIVE | DISCL_FOREGROUND (隠れたウィンドウは前面でない) と
 * DISCL_NONEXCLUSIVE | DISCL_BACKGROUND の両方。
 *
 * 出力には、実行のたびに変わる値 (アドレス) と、機械につながった装置で変わる値を含めない。
 */
#include "out.h"
#include "user.h"
#include "ddraw.h"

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
    OBJECTFORMAT *objects;
} DATAFORMAT;

static const GUID IID_UNKNOWN = {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID IID_DI8A = {0xbf798030, 0x483a, 0x4da2, {0xaa, 0x99, 0x5d, 0x64, 0xed, 0x36, 0x97, 0x00}};
static const GUID IID_DI8W = {0xbf798031, 0x483a, 0x4da2, {0xaa, 0x99, 0x5d, 0x64, 0xed, 0x36, 0x97, 0x00}};
static const GUID IID_DEV8A = {0x54d41080, 0xdc15, 0x4833, {0xa4, 0x1b, 0x74, 0x8f, 0x73, 0xa3, 0x81, 0x79}};
static const GUID IID_DEV8W = {0x54d41081, 0xdc15, 0x4833, {0xa4, 0x1b, 0x74, 0x8f, 0x73, 0xa3, 0x81, 0x79}};
static const GUID KEYBOARD = {0x6f1d2b61, 0xd5a0, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID KEY = {0x55728220, 0xd33c, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};

IMPORT HRESULT WINAPI DirectInput8Create(HINSTANCE instance, DWORD version, const GUID *iid, void **out, void *outer);

typedef HRESULT(WINAPI *QIFN)(void *self, const GUID *iid, void **out);
typedef DWORD(WINAPI *REFFN)(void *self);
typedef HRESULT(WINAPI *CREATEDEVICE)(void *self, const GUID *guid, void **out, void *outer);
typedef BOOL(CALLBACK *ENUMPROC)(const void *instance, void *context);
typedef HRESULT(WINAPI *ENUMDEVICES)(void *self, DWORD type, ENUMPROC proc, void *context, DWORD flags);
typedef HRESULT(WINAPI *PLAIN)(void *self);
typedef HRESULT(WINAPI *GETSTATE)(void *self, DWORD size, void *data);
typedef HRESULT(WINAPI *SETFORMAT)(void *self, const DATAFORMAT *format);
typedef HRESULT(WINAPI *SETCOOP)(void *self, HWND hwnd, DWORD flags);

#define SLOT(object, index, type) ((type)(*(void ***)(object))[index])
#define MARK 1234u
#define DIRECTINPUT_VERSION 0x0800u

static OBJECTFORMAT objects[256];
static DATAFORMAT keyboard_format;
static BYTE state[260];
static DWORD seen;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static BOOL CALLBACK on_device(const void *instance, void *context) {
    (void)instance;
    (void)context;
    seen++;
    return 1;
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
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(" error=");
    put_hex(error);
    put(" out=");
    put_hex(got == NULL ? 0u : (got == (const void *)0x1234 ? 2u : 1u));
    put("\r\n");
    SetLastError(MARK);
}

static void create(const char *name, HINSTANCE instance, DWORD version, const GUID *iid) {
    void *got = (void *)0x1234;
    HRESULT hr;
    SetLastError(MARK);
    hr = DirectInput8Create(instance, version, iid, &got, NULL);
    made(name, hr, got);
    if (hr == 0) {
        line("  release", SLOT(got, 2, REFFN)(got));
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

static void get_state(const char *name, void *device, DWORD size) {
    DWORD i;
    DWORD changed = 0;
    HRESULT hr;
    for (i = 0; i < sizeof state; i++) {
        state[i] = 0x55;
    }
    SetLastError(MARK);
    hr = SLOT(device, 9, GETSTATE)(device, size, state);
    result(name, hr);
    for (i = 0; i < sizeof state; i++) {
        if (state[i] != 0x55) {
            changed++;
        }
    }
    line("  written", changed);
    line("  first", state[0]);
    line("  last", state[255]);
}

static void simple(const char *name, void *device, int slot) {
    HRESULT hr;
    SetLastError(MARK);
    hr = SLOT(device, slot, PLAIN)(device);
    result(name, hr);
}

static void cooperate(const char *name, void *device, HWND hwnd, DWORD flags) {
    HRESULT hr;
    SetLastError(MARK);
    hr = SLOT(device, 13, SETCOOP)(device, hwnd, flags);
    result(name, hr);
}

static void format(const char *name, void *device, const DATAFORMAT *value) {
    HRESULT hr;
    SetLastError(MARK);
    hr = SLOT(device, 11, SETFORMAT)(device, value);
    result(name, hr);
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    HWND window;
    void *input = NULL;
    void *device = NULL;
    void *second = NULL;
    DATAFORMAT bad;
    HRESULT hr;
    DWORD i;
    BYTE *zero;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dinput8: start\r\n");
    module = GetModuleHandleA(NULL);
    zero = (BYTE *)&wc;
    for (i = 0; i < sizeof wc; i++) {
        zero[i] = 0;
    }
    wc.proc = proc;
    wc.instance = module;
    wc.class_name = "SakeDinput";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDinput", "SakeDinput", 0x02CA0000u, 0, 0, 640, 480, NULL, NULL, module, NULL);
    line("window", window != NULL);

    create("create", module, DIRECTINPUT_VERSION, &IID_DI8A);
    create("create.again", module, DIRECTINPUT_VERSION, &IID_DI8A);
    create("create.wide", module, DIRECTINPUT_VERSION, &IID_DI8W);
    create("create.unknown", module, DIRECTINPUT_VERSION, &IID_UNKNOWN);
    create("create.other_iid", module, DIRECTINPUT_VERSION, &IID_DEV8A);
    create("create.version_0700", module, 0x0700u, &IID_DI8A);
    create("create.version_0801", module, 0x0801u, &IID_DI8A);
    create("create.version_0", module, 0u, &IID_DI8A);
    create("create.no_instance", NULL, DIRECTINPUT_VERSION, &IID_DI8A);
    SetLastError(MARK);
    result("create.no_out", DirectInput8Create(module, DIRECTINPUT_VERSION, &IID_DI8A, NULL, NULL));

    SetLastError(MARK);
    hr = DirectInput8Create(module, DIRECTINPUT_VERSION, &IID_DI8A, &input, NULL);
    result("input", hr);
    if (hr != 0) {
        ExitProcess(1);
    }
    line("input.addref", SLOT(input, 1, REFFN)(input));
    line("input.release", SLOT(input, 2, REFFN)(input));
    query("input.query.a", input, &IID_DI8A);
    query("input.query.w", input, &IID_DI8W);
    query("input.query.unknown", input, &IID_UNKNOWN);
    query("input.query.other", input, &IID_DEV8A);

    SetLastError(MARK);
    hr = SLOT(input, 4, ENUMDEVICES)(input, 4u, on_device, NULL, 1u);
    result("enum.gamectrl", hr);
    line("  seen", seen);
    SetLastError(MARK);
    result("enum.no_proc", SLOT(input, 4, ENUMDEVICES)(input, 4u, NULL, NULL, 1u));
    SetLastError(MARK);
    result("enum.bad_flags", SLOT(input, 4, ENUMDEVICES)(input, 4u, on_device, NULL, 0x80000000u));
    seen = 0;

    device = (void *)0x1234;
    SetLastError(MARK);
    hr = SLOT(input, 3, CREATEDEVICE)(input, &KEY, &device, NULL);
    made("device.bad_guid", hr, device);
    SetLastError(MARK);
    result("device.no_guid", SLOT(input, 3, CREATEDEVICE)(input, NULL, &device, NULL));
    SetLastError(MARK);
    result("device.no_out", SLOT(input, 3, CREATEDEVICE)(input, &KEYBOARD, NULL, NULL));
    device = NULL;
    SetLastError(MARK);
    hr = SLOT(input, 3, CREATEDEVICE)(input, &KEYBOARD, &device, NULL);
    made("device", hr, device);
    if (hr != 0) {
        ExitProcess(2);
    }
    SetLastError(MARK);
    hr = SLOT(input, 3, CREATEDEVICE)(input, &KEYBOARD, &second, NULL);
    made("device.second", hr, second);
    line("  same", second == device);
    line("  release", SLOT(second, 2, REFFN)(second));
    line("device.addref", SLOT(device, 1, REFFN)(device));
    line("device.release", SLOT(device, 2, REFFN)(device));
    query("device.query.a", device, &IID_DEV8A);
    query("device.query.w", device, &IID_DEV8W);
    query("device.query.unknown", device, &IID_UNKNOWN);
    query("device.query.other", device, &IID_DI8A);

    get_state("fresh.state", device, 256u);
    simple("fresh.acquire", device, 7);
    simple("fresh.unacquire", device, 8);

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
    bad = keyboard_format;
    bad.size = 20u;
    format("format.bad_size", device, &bad);
    bad = keyboard_format;
    bad.data_size = 255u;
    format("format.bad_data_size", device, &bad);
    format("format.null", device, NULL);
    format("format", device, &keyboard_format);
    format("format.again", device, &keyboard_format);

    simple("nocoop.acquire", device, 7);
    get_state("nocoop.state", device, 256u);
    simple("nocoop.unacquire", device, 8);

    cooperate("coop.0", device, window, 0u);
    cooperate("coop.nonexclusive", device, window, 2u);
    cooperate("coop.foreground", device, window, 4u);
    cooperate("coop.both_exclusive", device, window, 7u);
    cooperate("coop.both_ground", device, window, 14u);
    cooperate("coop.exclusive_background", device, window, 9u);
    cooperate("coop.no_window", device, NULL, 6u);
    cooperate("coop.no_window_background", device, NULL, 10u);
    cooperate("coop.trial", device, window, 6u);
    simple("trial.acquire", device, 7);
    simple("trial.acquire.again", device, 7);
    get_state("trial.state", device, 256u);
    get_state("trial.state.again", device, 256u);
    simple("trial.unacquire", device, 8);

    cooperate("coop.background", device, window, 10u);
    get_state("background.state.before", device, 256u);
    simple("background.acquire", device, 7);
    simple("background.acquire.again", device, 7);
    get_state("background.state", device, 256u);
    get_state("background.state.255", device, 255u);
    get_state("background.state.257", device, 257u);
    get_state("background.state.0", device, 0u);
    SetLastError(MARK);
    result("background.state.null", SLOT(device, 9, GETSTATE)(device, 256u, NULL));
    format("background.format", device, &keyboard_format);
    cooperate("background.coop", device, window, 6u);
    simple("background.unacquire", device, 8);
    simple("background.unacquire.again", device, 8);
    get_state("background.state.after", device, 256u);

    simple("last.acquire", device, 7);
    line("input.release", SLOT(input, 2, REFFN)(input));
    get_state("orphan.state", device, 256u);
    line("device.release", SLOT(device, 2, REFFN)(device));
    line("destroy", (DWORD)DestroyWindow(window));
    put("dinput8: end\r\n");
    ExitProcess(42);
}
