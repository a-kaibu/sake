/*
 * Direct3D 11 の装置の縦断シナリオ (体験版 35b2 の Unity が装置を作って能力を調べる順)。
 *
 * - D3D11CreateDevice に「Microsoft Basic Render Driver」のアダプタと能力の段の並びを渡した答え。段の並びと旗の組。
 * - 装置と直ちの文脈の QueryInterface の通る形、参照の数、作った旗、段。
 * - CheckFeatureSupport の全ての番号と大きさ、CheckFormatSupport の全ての形、CheckMultisampleQualityLevels。
 */
#include "dxgi.h"

IMPORT DWORD WINAPI CreateDXGIFactory1(const IID *iid, void **out);
IMPORT DWORD WINAPI D3D11CreateDevice(void *adapter, DWORD type, HANDLE software, DWORD flags, const DWORD *levels, DWORD count, DWORD sdk, void **device, DWORD *level, void **context);

/* ID3D11Device。 */
enum { CHECK_FORMAT = 29, CHECK_MULTISAMPLE, CHECK_FEATURE = 33, GET_LEVEL = 37, GET_FLAGS, GET_REMOVED, GET_CONTEXT, SET_EXCEPTION, GET_EXCEPTION };
/* ID3D11DeviceChild・ID3D11DeviceContext。 */
enum { CHILD_DEVICE = 3, CONTEXT_TYPE = 112, CONTEXT_FLAGS = 113 };

typedef DWORD(WINAPI *TWO)(void *object, DWORD index, DWORD *out);
typedef DWORD(WINAPI *THREE)(void *object, DWORD format, DWORD samples, DWORD *out);
typedef DWORD(WINAPI *FEATURE)(void *object, DWORD feature, void *out, DWORD size);
typedef void(WINAPI *TAKE)(void *object, void **out);

typedef struct {
    const char *name;
    IID iid;
} NAMED;

static const NAMED NAMES[] = {
    {"unknown", {0x00000000, 0x0000, 0x0000, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}}},
    {"device", {0xdb6f6ddb, 0xac77, 0x4e88, {0x82, 0x53, 0x81, 0x9d, 0xf9, 0xbb, 0xf1, 0x40}}},
    {"device1", {0xa04bfb29, 0x08ef, 0x43d6, {0xa4, 0x9c, 0xa9, 0xbd, 0xbd, 0xcb, 0xe6, 0x86}}},
    {"device2", {0x9d06dffa, 0xd1e5, 0x4d07, {0x83, 0xa8, 0x1b, 0xb1, 0x23, 0xf2, 0xf8, 0x41}}},
    {"device3", {0xa05c8c37, 0xd2c6, 0x4732, {0xb3, 0xa0, 0x9c, 0xe0, 0xb0, 0xdc, 0x9a, 0xe6}}},
    {"context", {0xc0bfa96c, 0xe089, 0x44fb, {0x8e, 0xaf, 0x26, 0xf8, 0x79, 0x61, 0x90, 0xda}}},
    {"context1", {0xbb2c6faa, 0xb5fb, 0x4082, {0x8e, 0x6b, 0x38, 0x8b, 0x8c, 0xfa, 0x90, 0xe1}}},
    {"context2", {0x420d5b32, 0xb90c, 0x4da4, {0xbe, 0xf0, 0x35, 0x9f, 0x6a, 0x24, 0xa8, 0x3a}}},
    {"annotation", {0xb2daad8b, 0x03d4, 0x4dbf, {0x95, 0xeb, 0x32, 0xab, 0x4b, 0x63, 0xd0, 0xab}}},
    {"dxgi", {0x54ec77fa, 0x1377, 0x44e6, {0x8c, 0x32, 0x88, 0xfd, 0x5f, 0x44, 0xc8, 0x4c}}},
    {"dxgi1", {0x77db970f, 0x6276, 0x48ba, {0xba, 0x28, 0x07, 0x01, 0x43, 0xb4, 0x39, 0x2c}}},
    {"dxgi3", {0x6007896c, 0x3244, 0x4afd, {0xbf, 0x18, 0xa6, 0xd3, 0xbe, 0xda, 0x50, 0x23}}},
    {"multithread", {0x9b7e4e00, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}}},
    {"device10", {0x9b7e4c0f, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}}},
    {"debug", {0x79cf2233, 0x7536, 0x4948, {0x9d, 0x36, 0x1e, 0x46, 0x92, 0xdc, 0x57, 0x60}}},
    {"infoqueue", {0x6543dbb6, 0x1b48, 0x42f5, {0xab, 0x82, 0xe9, 0x7e, 0xc7, 0x43, 0x26, 0xf6}}},
    {"video", {0x10ec4d5b, 0x975a, 0x4689, {0xb9, 0xe4, 0xd0, 0xaa, 0xc3, 0x0f, 0xe3, 0x33}}},
    {"other", {0x3e1ff30b, 0xc951, 0x48c3, {0xb0, 0x10, 0x0f, 0xb4, 0x9f, 0x3d, 0xca, 0x71}}},
};

static const DWORD LEVELS[] = {0xB100, 0xB000, 0xA100, 0xA000, 0x9300, 0x9200, 0x9100};

static void names(const char *who, void *object) {
    DWORD i;
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        put(who);
        put(".");
        ask(NAMES[i].name, object, &NAMES[i].iid);
    }
}

/* 装置を作って閉じる答え。 */
static void make(const char *name, void *adapter, DWORD type, DWORD flags, const DWORD *levels, DWORD count_of, DWORD sdk) {
    void *device = (void *)0x11, *context = (void *)0x11;
    DWORD level = 0xCCCCCCCC, answer;
    answer = D3D11CreateDevice(adapter, type, NULL, flags, levels, count_of, sdk, &device, &level, &context);
    put("make.");
    put(name);
    put_value("hr", answer);
    put_value("device", device != NULL);
    put_value("context", context != NULL);
    put_value("level", level);
    if (answer == 0) {
        put_value("context.release", SLOT(COUNT, context, RELEASE)(context));
        put_value("device.release", SLOT(COUNT, device, RELEASE)(device));
    }
    put("\r\n");
}

static void features(void *device) {
    static DWORD data[24];
    DWORD feature, size, i;
    for (feature = 0; feature <= 24; feature++) {
        DWORD refused = 0;
        put("feature");
        put_value("index", feature);
        for (size = 1; size <= 80; size++) {
            DWORD answer;
            for (i = 0; i < 24; i++) {
                data[i] = 0xCCCCCCCC;
            }
            data[0] = feature == 2 || feature == 3 ? 28 : 0xCCCCCCCC;
            answer = SLOT(FEATURE, device, CHECK_FEATURE)(device, feature, data, size);
            if (answer != 0) {
                refused = answer;
                continue;
            }
            put_value("size", size);
            for (i = 0; i < size / 4; i++) {
                put(" ");
                put_hex(data[i]);
            }
            put_value("beyond", data[size / 4]);
        }
        put_value("refused", refused);
        put("\r\n");
    }
}

static void formats(void *device) {
    DWORD format, samples;
    for (format = 0; format <= 0x85; format++) {
        DWORD support = 0xCCCCCCCC;
        DWORD answer = SLOT(TWO, device, CHECK_FORMAT)(device, format, &support);
        put("format");
        put_value("index", format);
        put_value("hr", answer);
        put_value("support", support);
        put(" levels");
        for (samples = 1; samples <= 16; samples *= 2) {
            DWORD levels = 0xCCCCCCCC;
            answer = SLOT(THREE, device, CHECK_MULTISAMPLE)(device, format, samples, &levels);
            put(answer == 0 ? " " : " !");
            put_hex(answer == 0 ? levels : answer);
        }
        put("\r\n");
    }
}

void entry(void) {
    void *factory = NULL, *adapter = NULL, *device = NULL, *context = NULL, *again = NULL;
    DWORD level = 0, i, answer, before;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11device: start\r\n");
    CreateDXGIFactory1(&IID_DXGI_FACTORY1, &factory);
    for (i = 0; SLOT(ENUM, factory, ENUM_ADAPTERS)(factory, i, &adapter) == 0; i++) {
        static DWORD desc[80];
        SLOT(GET, adapter, ADAPTER_GET_DESC)(adapter, desc);
        if (desc[64] == 0x1414) {
            break;
        }
        SLOT(COUNT, adapter, RELEASE)(adapter);
        adapter = NULL;
    }
    line("adapter", adapter != NULL);
    before = count(adapter);
    SetLastError(1234u);
    answer = D3D11CreateDevice(adapter, 0, NULL, 1, LEVELS, 4, 7, &device, &level, &context);
    put("create");
    put_value("hr", answer);
    put_value("level", level);
    put_value("error", GetLastError());
    put_value("device", count(device));
    put_value("context", count(context));
    put_value("adapter", count(adapter) - before);
    put("\r\n");
    line("level", SLOT(COUNT, device, GET_LEVEL)(device));
    line("flags", SLOT(COUNT, device, GET_FLAGS)(device));
    line("removed", SLOT(COUNT, device, GET_REMOVED)(device));
    line("exception", SLOT(COUNT, device, GET_EXCEPTION)(device));
    line("context.type", SLOT(COUNT, context, CONTEXT_TYPE)(context));
    line("context.flags", SLOT(COUNT, context, CONTEXT_FLAGS)(context));
    SLOT(TAKE, device, GET_CONTEXT)(device, &again);
    put("immediate");
    put_value("same", again == context);
    put_value("context", count(context));
    put_value("device", count(device));
    put_value("release", SLOT(COUNT, again, RELEASE)(again));
    SLOT(TAKE, context, CHILD_DEVICE)(context, &again);
    put_value("owner.same", again == device);
    put_value("owner.release", SLOT(COUNT, again, RELEASE)(again));
    put("\r\n");
    names("device", device);
    names("context", context);
    features(device);
    formats(device);
    put_value("context.release", SLOT(COUNT, context, RELEASE)(context));
    put_value("device.release", SLOT(COUNT, device, RELEASE)(device));
    put_value("adapter", count(adapter) - before);
    put("\r\n");
    make("null_levels", adapter, 0, 0, NULL, 0, 7);
    for (i = 0; i < 7; i++) {
        make("one_level", adapter, 0, 0, LEVELS + i, 1, 7);
    }
    make("all_levels", adapter, 0, 0, LEVELS, 7, 7);
    make("hardware_with_adapter", adapter, 1, 0, NULL, 0, 7);
    make("unknown_no_adapter", NULL, 0, 0, NULL, 0, 7);
    make("warp", NULL, 5, 0, NULL, 0, 7);
    make("sdk6", adapter, 0, 0, NULL, 0, 6);
    for (i = 1; i != 0x2000; i <<= 1) {
        put_value("flag", i);
        put(" ");
        make("flag", adapter, 0, i, NULL, 0, 7);
    }
    put_value("adapter.release", SLOT(COUNT, adapter, RELEASE)(adapter));
    put_value("factory.release", SLOT(COUNT, factory, RELEASE)(factory));
    put("\r\nd3d11device: end\r\n");
    ExitProcess(42);
}
