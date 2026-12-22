/* 仮想のコントローラをつないだときの DirectInput 8 の答え。 */
#include "out.h"
#include "dinput.h"
IMPORT void WINAPI Sleep(DWORD ms);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
#include "pad.h"

typedef HRESULT(WINAPI *ENUMOBJECTS)(void *self, ENUMPROC proc, void *context, DWORD flags);
typedef HRESULT(WINAPI *PROPERTY)(void *self, const GUID *which, DWORD *header);
typedef HRESULT(WINAPI *GETDATA)(void *self, DWORD size, void *data, DWORD *count, DWORD flags);
typedef HRESULT(WINAPI *OBJECTINFO)(void *self, void *info, DWORD object, DWORD how);
typedef HRESULT(WINAPI *STATUS)(void *self, const GUID *guid);
typedef HRESULT(WINAPI *WITHOUT)(void *self, void *out);

static GUID found[4];
static DWORD count;
static BYTE seen[8192];
static OBJECTFORMAT objects[48];
static DATAFORMAT format;
static const GUID X = {0xA36D02E0, 0xC9F3, 0x11CF, {0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID Y = {0xA36D02E1, 0xC9F3, 0x11CF, {0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID Z = {0xA36D02E2, 0xC9F3, 0x11CF, {0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID RX = {0xA36D02F4, 0xC9F3, 0x11CF, {0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID RY = {0xA36D02F5, 0xC9F3, 0x11CF, {0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID RZ = {0xA36D02E3, 0xC9F3, 0x11CF, {0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID SLIDER = {0xA36D02E4, 0xC9F3, 0x11CF, {0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID POV = {0xA36D02F2, 0xC9F3, 0x11CF, {0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void answer(const char *name, HRESULT hr) {
    DWORD error = GetLastError();
    put(name);
    put(" hr=");
    put_hex((DWORD)hr);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static void paint(DWORD bytes) {
    DWORD i;
    for (i = 0; i < bytes; i++) {
        seen[i] = 0xEE;
    }
    SetLastError(MARK);
}

static void text(const char *name, const BYTE *at) {
    put(name);
    put("=[");
    put((const char *)at);
    put("]\r\n");
}

static void instance(const BYTE *bytes) {
    line("  size", *(const DWORD *)bytes);
    hex_bytes("  product", bytes + 20, 16);
    hex_bytes("  type", bytes + 36, 4);
    text("  name", bytes + 40);
    text("  product.name", bytes + 300);
    hex_bytes("  driver", bytes + 560, 16);
    hex_bytes("  usage", bytes + 576, 4);
}

static BOOL CALLBACK on_device(const void *data, void *context) {
    const BYTE *bytes = data;
    line("device context", (DWORD)context);
    if (count < 4) {
        found[count] = *(const GUID *)(bytes + 4);
        line("  known", count > 0 && found[count].data1 == found[count - 1].data1);
        line("  product.is.instance", found[count].data1 == *(const DWORD *)(bytes + 20));
        count++;
    }
    instance(bytes);
    return 1;
}

static BOOL CALLBACK on_object(const void *data, void *context) {
    const BYTE *bytes = data;
    line("object context", (DWORD)context);
    hex_bytes("  head", bytes, 32);
    text("  name", bytes + 32);
    hex_bytes("  tail", bytes + 292, 24);
    return 1;
}

static void enumerate(void *input, DWORD type, DWORD flags) {
    HRESULT hr;
    count = 0;
    line("enumerate type", type);
    line("enumerate flags", flags);
    SetLastError(MARK);
    hr = SLOT(input, 4, ENUMDEVICES)(input, type, on_device, (void *)7, flags);
    answer("enumerate", hr);
}

static void read_property(void *device, DWORD which, DWORD size, DWORD object, DWORD how) {
    DWORD *header = (DWORD *)seen;
    HRESULT hr;
    paint(size + 8);
    header[0] = size;
    header[1] = 16;
    header[2] = object;
    header[3] = how;
    hr = SLOT(device, 5, PROPERTY)(device, (const GUID *)which, header);
    line("property", which);
    line(" object", object);
    line(" how", how);
    answer(" get", hr);
    hex_bytes(" data", seen + 16, 8);
}

static void write_property(void *device, DWORD which, DWORD object, DWORD how, DWORD first, DWORD second, DWORD size) {
    DWORD header[6];
    HRESULT hr;
    header[0] = size;
    header[1] = 16;
    header[2] = object;
    header[3] = how;
    header[4] = first;
    header[5] = second;
    SetLastError(MARK);
    hr = SLOT(device, 6, PROPERTY)(device, (const GUID *)which, header);
    line("property.set", which);
    line(" object", object);
    line(" first", first);
    line(" second", second);
    answer(" set", hr);
}

static void properties(void *device) {
    static const DWORD axes[] = {0, 4, 8, 12, 16, 20, 24, 28, 32, 48, 80};
    DWORD i;
    for (i = 1; i <= 10; i++) {
        read_property(device, i, 20, 0, 0);
    }
    read_property(device, 15, 20, 0, 0);
    read_property(device, 24, 20, 0, 0);
    for (i = 0; i < sizeof axes / sizeof axes[0]; i++) {
        read_property(device, 3, 20, axes[i], 1);
        read_property(device, 4, 24, axes[i], 1);
        read_property(device, 5, 20, axes[i], 1);
        read_property(device, 6, 20, axes[i], 1);
        read_property(device, 18, 24, axes[i], 1);
        read_property(device, 19, 24, axes[i], 1);
    }
}

static void state(const char *name, void *device) {
    HRESULT hr;
    paint(96);
    hr = SLOT(device, 9, GETSTATE)(device, 80, seen);
    answer(name, hr);
    hex_bytes(" state", seen, 84);
}

static void send(void *pad, void *device, const char *name, unsigned short buttons, BYTE lt, BYTE rt, short lx, short ly, short rx, short ry) {
    pad_send(pad, buttons, lt, rt, lx, ly, rx, ry);
    Sleep(40);
    put("-- ");
    put(name);
    put("\r\n");
    state("read", device);
}

static void sweep(void *pad, void *device) {
    static const short values[] = {-32768, -32767, -32000, -24576, -16385, -16384, -8192, -4096, -3277, -3276, -1639, -1638, -256, -129, -128, -127, -2, -1, 0, 1, 2, 127, 128, 129, 255, 256, 1638, 1639, 3276, 3277, 4096, 8192, 16383, 16384, 24576, 32000, 32766, 32767};
    static const BYTE pulls[] = {0, 1, 2, 3, 12, 13, 64, 127, 128, 129, 200, 254, 255};
    DWORD i;
    for (i = 0; i < sizeof values / sizeof values[0]; i++) {
        line("value", (DWORD)(int)values[i]);
        send(pad, device, "sticks", 0, 0, 0, values[i], values[i], values[i], values[i]);
    }
    for (i = 0; i < sizeof pulls / sizeof pulls[0]; i++) {
        line("pull", pulls[i]);
        send(pad, device, "left", 0, pulls[i], 0, 0, 0, 0, 0);
        send(pad, device, "right", 0, 0, pulls[i], 0, 0, 0, 0);
        send(pad, device, "both", 0, 255, pulls[i], 0, 0, 0, 0);
    }
    send(pad, device, "centre", 0, 0, 0, 0, 0, 0, 0);
}

static void data(const char *name, void *device, DWORD room, DWORD flags) {
    DWORD wanted = room;
    DWORD i;
    HRESULT hr;
    paint(20 * 40);
    hr = SLOT(device, 10, GETDATA)(device, 20, seen, &wanted, flags);
    answer(name, hr);
    line(" count", wanted);
    for (i = 0; i < wanted && i < room && i < 40; i++) {
        const DWORD *item = (const DWORD *)(seen + i * 20);
        const DWORD *before = i == 0 ? item : item - 5;
        line("  offset", item[0]);
        line("  data", item[1]);
        line("  same.time", item[2] == before[2]);
        line("  sequence.step", item[3] - before[3]);
        line("  app", item[4]);
    }
}

static void axis(DWORD index, const GUID *guid, DWORD offset) {
    objects[index].guid = guid;
    objects[index].offset = offset;
    objects[index].type = 0x80FFFF03;
    objects[index].flags = 0x100;
}

void entry(void) {
    WNDCLASSA wc = {0};
    void *input = NULL;
    void *device = NULL;
    void *pad;
    void *second;
    HWND window;
    HRESULT hr;
    DWORD i;
    static const unsigned short keys[] = {1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200, 0x400, 0x800, 0x1000, 0x2000, 0x4000, 0x8000, 5, 9, 6, 10, 3, 12, 7, 11, 13, 14, 15};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    if (!bus_open()) {
        ExitProcess(1);
    }
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "padd";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "padd", "padd", 0, 0, 0, 100, 100, NULL, NULL, wc.instance, NULL);
    answer("create", DirectInput8Create(wc.instance, DIRECTINPUT_VERSION, &IID_DI8A, &input, NULL));
    enumerate(input, 4, 1);
    pad = pad_plug();
    Sleep(4000);
    enumerate(input, 4, 1);
    enumerate(input, 4, 0);
    enumerate(input, 0, 1);
    enumerate(input, 0x15, 1);
    enumerate(input, 0x14, 1);
    enumerate(input, 4, 0x101);
    enumerate(input, 4, 1);
    if (count == 0) {
        put("no pad\r\n");
        ExitProcess(2);
    }
    answer("status", SLOT(input, 5, STATUS)(input, &found[0]));
    answer("device", SLOT(input, 3, CREATEDEVICE)(input, &found[0], &device, NULL));
    paint(64);
    *(DWORD *)seen = 44;
    hr = SLOT(device, 3, WITHOUT)(device, seen);
    answer("caps", hr);
    hex_bytes(" caps", seen, 48);
    paint(600);
    *(DWORD *)seen = 580;
    hr = SLOT(device, 15, WITHOUT)(device, seen);
    answer("info", hr);
    instance(seen);
    SetLastError(MARK);
    answer("objects", SLOT(device, 4, ENUMOBJECTS)(device, on_object, (void *)9, 0));
    state("early", device);
    answer("acquire.early", SLOT(device, 7, PLAIN)(device));
    axis(0, &X, 0);
    axis(1, &Y, 4);
    axis(2, &Z, 8);
    axis(3, &RX, 12);
    axis(4, &RY, 16);
    axis(5, &RZ, 20);
    axis(6, &SLIDER, 24);
    axis(7, &SLIDER, 28);
    for (i = 0; i < 4; i++) {
        objects[8 + i].guid = &POV;
        objects[8 + i].offset = 32 + i * 4;
        objects[8 + i].type = 0x80FFFF10;
    }
    for (i = 0; i < 32; i++) {
        objects[12 + i].offset = 48 + i;
        objects[12 + i].type = 0x80FFFF0C;
    }
    format.size = sizeof format;
    format.object_size = sizeof(OBJECTFORMAT);
    format.flags = 1;
    format.data_size = 80;
    format.count = 44;
    format.objects = objects;
    SetLastError(MARK);
    answer("format", SLOT(device, 11, SETFORMAT)(device, &format));
    answer("cooperative", SLOT(device, 13, SETCOOP)(device, window, 0x0A));
    properties(device);
    for (i = 0; i < 84; i += 4) {
        paint(340);
        *(DWORD *)seen = 316;
        hr = SLOT(device, 14, OBJECTINFO)(device, seen, i, 1);
        line("object at", i);
        answer(" object", hr);
        if (hr == 0) {
            on_object(seen, NULL);
        }
    }
    state("unacquired", device);
    answer("poll.unacquired", SLOT(device, 25, PLAIN)(device));
    answer("acquire", SLOT(device, 7, PLAIN)(device));
    answer("acquire.again", SLOT(device, 7, PLAIN)(device));
    answer("poll", SLOT(device, 25, PLAIN)(device));
    state("first", device);
    properties(device);
    for (i = 0; i < sizeof keys / sizeof keys[0]; i++) {
        line("key", keys[i]);
        send(pad, device, "press", keys[i], 0, 0, 0, 0, 0, 0);
    }
    sweep(pad, device);
    write_property(device, 4, 0, 1, 0, 100, 24);
    answer("unacquire", SLOT(device, 8, PLAIN)(device));
    answer("unacquire.again", SLOT(device, 8, PLAIN)(device));
    write_property(device, 4, 0, 1, (DWORD)-1000, 1000, 24);
    write_property(device, 4, 4, 1, (DWORD)-10, 10, 24);
    write_property(device, 4, 8, 1, 0, 255, 24);
    write_property(device, 4, 12, 1, 1000, (DWORD)-1000, 24);
    write_property(device, 4, 16, 1, 5, 5, 24);
    write_property(device, 5, 0, 1, 1000, 0, 20);
    write_property(device, 5, 4, 1, 2000, 0, 20);
    write_property(device, 5, 8, 1, 10001, 0, 20);
    write_property(device, 6, 0, 1, 9000, 0, 20);
    write_property(device, 6, 16, 1, 5000, 0, 20);
    write_property(device, 1, 0, 0, 16, 0, 20);
    answer("acquire", SLOT(device, 7, PLAIN)(device));
    properties(device);
    sweep(pad, device);
    data("data.many", device, 40, 0);
    data("data.empty", device, 40, 0);
    pad_send(pad, 0x1001, 10, 0, 1000, 0, 0, 0);
    Sleep(40);
    pad_send(pad, 0x0009, 0, 0, 1000, 5000, 0, 0);
    Sleep(40);
    data("data.peek", device, 40, 1);
    data("data.two", device, 2, 0);
    data("data.rest", device, 40, 0);
    answer("unacquire", SLOT(device, 8, PLAIN)(device));
    write_property(device, 4, 0, 0, (DWORD)-100, 100, 24);
    write_property(device, 5, 0, 0, 500, 0, 20);
    write_property(device, 2, 0, 0, 1, 0, 20);
    properties(device);
    answer("acquire", SLOT(device, 7, PLAIN)(device));
    state("relative", device);
    send(pad, device, "move", 0, 0, 0, 20000, 0, 0, 0);
    state("still", device);
    send(pad, device, "back", 0, 0, 0, 0, 0, 0, 0);
    second = pad_plug();
    Sleep(4000);
    enumerate(input, 4, 1);
    pad_unplug(pad);
    Sleep(1500);
    state("gone", device);
    state("gone.again", device);
    answer("gone.poll", SLOT(device, 25, PLAIN)(device));
    answer("gone.acquire", SLOT(device, 7, PLAIN)(device));
    data("gone.data", device, 40, 0);
    enumerate(input, 4, 1);
    pad_unplug(second);
    line("release", SLOT(device, 2, REFFN)(device));
    line("release", SLOT(input, 2, REFFN)(input));
    put("padd: end\r\n");
    ExitProcess(42);
}
