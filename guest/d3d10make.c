/*
 * Direct3D 10・10.1 の装置を作る答え: ドライバの種類・旗・版・能力の段の組と、装置の QueryInterface・参照の数・能力の段。
 */
#include "d3d11.h"

IMPORT DWORD WINAPI D3D10CreateDevice(void *adapter, DWORD type, void *software, DWORD flags, DWORD sdk, void **out_device);
IMPORT DWORD WINAPI D3D10CreateDevice1(void *adapter, DWORD type, void *software, DWORD flags, DWORD level, DWORD sdk, void **out_device);

typedef DWORD(WINAPI *LEVEL_OF)(void *object);

static const IID DEVICE10 = {0x9b7e4c0f, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}};
static const IID DEVICE10_1 = {0x9b7e4c8f, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}};
static const IID UNKNOWN = {0x00000000, 0x0000, 0x0000, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const IID DXGI_DEVICE = {0x54ec77fa, 0x1377, 0x44e6, {0x8c, 0x32, 0x88, 0xfd, 0x5f, 0x44, 0xc8, 0x4c}};
static const IID DEVICE11 = {0xdb6f6ddb, 0xac77, 0x4e88, {0x82, 0x53, 0x81, 0x9d, 0xf9, 0xbb, 0xf1, 0x40}};
static const IID MULTITHREAD = {0x9b7e4e00, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}};
static const IID OTHER = {0x3e1ff30b, 0xc951, 0x48c3, {0xb0, 0x10, 0x0f, 0xb4, 0x9f, 0x3d, 0xca, 0x71}};

static void queried(const char *name, void *made, const IID *iid) {
    void *got = (void *)0x11;
    DWORD answer = SLOT(QUERY, made, QUERY_INTERFACE)(made, iid, &got);
    put(" ");
    put(name);
    put_value("hr", answer);
    if (answer == 0) {
        put_value("same", got == made);
        put_value("count", SLOT(COUNT, got, RELEASE)(got));
    } else {
        put_value("null", got == NULL);
    }
}

static void looked(void *made) {
    put_value("count", SLOT(COUNT, made, ADD_REF)(made));
    SLOT(COUNT, made, RELEASE)(made);
    queried("unknown", made, &UNKNOWN);
    queried("device10", made, &DEVICE10);
    queried("device10_1", made, &DEVICE10_1);
    queried("dxgi", made, &DXGI_DEVICE);
    queried("device11", made, &DEVICE11);
    queried("multithread", made, &MULTITHREAD);
    queried("other", made, &OTHER);
}

static void plain(const char *name, void *adapter, DWORD type, void *software, DWORD flags, DWORD sdk) {
    void *made = (void *)0x11;
    DWORD answer;
    SetLastError(1234u);
    answer = D3D10CreateDevice(adapter, type, software, flags, sdk, &made);
    put("make.");
    put(name);
    put_value("hr", answer);
    put_value("error", GetLastError());
    put_value("made", made != NULL && made != (void *)0x11);
    put_value("null", made == NULL);
    if (answer == 0 && made != NULL) {
        put_value("featurelevel", SLOT(LEVEL_OF, made, 100)(made));
        looked(made);
        put_value("release", SLOT(COUNT, made, RELEASE)(made));
    }
    done();
}

static void later(const char *name, DWORD type, DWORD flags, DWORD level, DWORD sdk) {
    void *made = (void *)0x11;
    DWORD answer, error;
    SetLastError(1234u);
    answer = D3D10CreateDevice1(NULL, type, NULL, flags, level, sdk, &made);
    error = GetLastError();
    put("make1.");
    put(name);
    put_value("level", level);
    put_value("hr", answer);
    put_value("error", error);
    put_value("made", made != NULL && made != (void *)0x11);
    put_value("null", made == NULL);
    if (answer == 0 && made != NULL) {
        put_value("featurelevel", SLOT(LEVEL_OF, made, 100)(made));
        looked(made);
        put_value("release", SLOT(COUNT, made, RELEASE)(made));
    }
    done();
}

void entry(void) {
    static const DWORD LEVELS10[] = {0xa000, 0xa100, 0x9100, 0x9200, 0x9300, 0xb000, 0xb100, 0, 0xa001};
    void *factory = NULL, *adapter = NULL;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d10make: start\r\n");
    CreateDXGIFactory1(&IID_DXGI_FACTORY1, &factory);
    for (i = 0; SLOT(ENUM, factory, FACTORY2_ENUM_ADAPTERS1)(factory, i, &adapter) == 0; i++) {
        static DWORD desc[80];
        SLOT(GET, adapter, ADAPTER2_GET_DESC1)(adapter, desc);
        if (desc[73] & 2) {
            break;
        }
        SLOT(COUNT, adapter, RELEASE)(adapter);
        adapter = NULL;
    }
    put_value("basic", adapter != NULL);
    done();
    plain("adapter", adapter, 0, NULL, 0, 29);
    plain("warp", NULL, 5, NULL, 0, 29);
    plain("hardware", NULL, 0, NULL, 0, 29);
    plain("reference", NULL, 1, NULL, 0, 29);
    plain("null", NULL, 2, NULL, 0, 29);
    plain("software", NULL, 3, NULL, 0, 29);
    plain("type4", NULL, 4, NULL, 0, 29);
    plain("type6", NULL, 6, NULL, 0, 29);
    plain("adapter.warp", adapter, 5, NULL, 0, 29);
    plain("sdk0", NULL, 5, NULL, 0, 0);
    plain("sdk28", NULL, 5, NULL, 0, 28);
    plain("sdk30", NULL, 5, NULL, 0, 30);
    plain("singlethreaded", NULL, 5, NULL, 1, 29);
    plain("bgra", NULL, 5, NULL, 0x20, 29);
    plain("debug", NULL, 5, NULL, 2, 29);
    plain("strange", NULL, 5, NULL, 0x40000000, 29);
    {
        DWORD answer;
        SetLastError(1234u);
        answer = D3D10CreateDevice(NULL, 5, NULL, 0, 29, NULL);
        put_value("error", GetLastError());
        put(" make.noout");
        put_value("hr", answer);
        done();
    }
    for (i = 0; i < 9; i++) {
        later("warp", 5, 0, LEVELS10[i], 32);
    }
    later("sdk29", 5, 0, 0xa000, 29);
    later("sdk0", 5, 0, 0xa000, 0);
    later("hardware", 0, 0, 0xa100, 32);
    {
        DWORD answer;
        SetLastError(1234u);
        answer = D3D10CreateDevice1(NULL, 5, NULL, 0, 0xa100, 32, NULL);
        put_value("error", GetLastError());
        put(" make1.noout");
        put_value("hr", answer);
        done();
    }
    put("d3d10make: end\r\n");
    ExitProcess(42);
}
