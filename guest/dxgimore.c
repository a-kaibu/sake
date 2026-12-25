/*
 * IDXGIFactory2 と IDXGIAdapter2 の残りの方法。
 *
 * - 工場: GetParent・IsCurrent・CreateSoftwareAdapter・CreateSwapChain・GetSharedResourceAdapterLuid・画面の状態の知らせの登録と取り消し。
 * - アダプタ: CheckInterfaceSupport と GetDesc2 (二つのアダプタ)。
 */
#include "d3d11.h"

IMPORT HANDLE WINAPI CreateWindowExA(DWORD ex, const char *cls, const char *title, DWORD style, int x, int y, int w, int h, HANDLE parent, HANDLE menu, HANDLE instance, void *param);
IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);

static const IID IID_OBJECT = {0xaec22fb8, 0x76f3, 0x4639, {0x9b, 0xe0, 0x28, 0xeb, 0x43, 0xa6, 0x7a, 0x2e}};
static const IID IID_D3D10_DEVICE = {0x9b7e4c0f, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}};
static const IID IID_D3D10_DEVICE1 = {0x9b7e4c8f, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}};
static const IID IID_D3D11_DEVICE = {0xdb6f6ddb, 0xac77, 0x4e88, {0x82, 0x53, 0x81, 0x9d, 0xf9, 0xbb, 0xf1, 0x40}};
static const IID IID_CHAIN1 = {0x790a45f7, 0x0d42, 0x4876, {0x98, 0x3a, 0x0a, 0x55, 0xcf, 0xe6, 0xf4, 0xaa}};

typedef DWORD(WINAPI *TWO_OUT)(void *object, const void *a, void *b);
typedef DWORD(WINAPI *THREE_OUT)(void *object, const void *a, void *b, void *c);
typedef DWORD(WINAPI *ONE_IN)(void *object, DWORD value);
typedef DWORD(WINAPI *NOTHING_IN)(void *object);
typedef DWORD(WINAPI *REG_WINDOW)(void *object, HANDLE hwnd, DWORD msg, DWORD *cookie);
typedef void(WINAPI *UNREG)(void *object, DWORD cookie);
typedef DWORD(WINAPI *SOFT)(void *object, HANDLE module, void **out);

/* DXGI_SWAP_CHAIN_DESC。 */
typedef struct {
    DWORD width, height, numerator, denominator, format, scanline, scaling;
    DWORD samples, quality, usage, buffers;
    HANDLE window;
    BOOL windowed;
    DWORD effect, flags;
} LEGACY;

static void *factory;

typedef DWORD(WINAPI *GET_BY)(void *object, const IID *iid, void **out);
typedef struct {
    DWORD low, high;
} VERSION;

static void before(void) { SetLastError(1234u); }

static void say(const char *name, DWORD answer) {
    DWORD error = GetLastError();
    put(name);
    put_value("hr", answer);
    put_value("error", error);
}

static void parents(void) {
    static const struct {
        const char *name;
        const IID *iid;
    } ASKED[] = {{"unknown", &IID_UNKNOWN}, {"object", &IID_OBJECT}, {"factory", &IID_DXGI_FACTORY}, {"nothing", &IID_NOTHING}};
    DWORD i;
    for (i = 0; i < 4; i++) {
        void *parent = (void *)0x11;
        before();
        say("factory.parent", SLOT(GET_BY, factory, FACTORY2_GET_PARENT)(factory, ASKED[i].iid, &parent));
        put(" ");
        put(ASKED[i].name);
        put_value("null", parent == NULL);
        put_value("same", parent == factory);
        put_value("count", count(factory));
        done();
    }
    before();
    say("factory.parent.nullout", SLOT(GET_BY, factory, FACTORY2_GET_PARENT)(factory, &IID_UNKNOWN, NULL));
    done();
}

static void basics(void) {
    void *out = (void *)0x11;
    DWORD cookie = 0xCCCCCCCC, luid[2] = {0xCCCCCCCC, 0xCCCCCCCC}, i;
    HANDLE window = CreateWindowExA(0, "static", "w", 0x00CF0000, 0, 0, 100, 80, NULL, NULL, GetModuleHandleA(NULL), NULL);
    before();
    say("current", SLOT(NOTHING_IN, factory, FACTORY2_IS_CURRENT)(factory));
    done();
    before();
    say("software.null", SLOT(SOFT, factory, FACTORY2_CREATE_SOFTWARE_ADAPTER)(factory, NULL, &out));
    put_value("null", out == NULL);
    put_value("untouched", out == (void *)0x11);
    done();
    before();
    say("software.null.nullout", SLOT(SOFT, factory, FACTORY2_CREATE_SOFTWARE_ADAPTER)(factory, NULL, NULL));
    done();
    out = (void *)0x11;
    before();
    say("software.self", SLOT(SOFT, factory, FACTORY2_CREATE_SOFTWARE_ADAPTER)(factory, GetModuleHandleA(NULL), &out));
    put_value("null", out == NULL);
    done();
    out = (void *)0x11;
    before();
    say("software.kernel32", SLOT(SOFT, factory, FACTORY2_CREATE_SOFTWARE_ADAPTER)(factory, GetModuleHandleA("kernel32.dll"), &out));
    put_value("null", out == NULL);
    done();
    before();
    say("luid.zero", SLOT(TWO_OUT, factory, FACTORY2_GET_SHARED_RESOURCE_ADAPTER_LUID)(factory, NULL, luid));
    put_value("low", luid[0]);
    put_value("high", luid[1]);
    done();
    luid[0] = luid[1] = 0xCCCCCCCC;
    before();
    say("luid.junk", SLOT(TWO_OUT, factory, FACTORY2_GET_SHARED_RESOURCE_ADAPTER_LUID)(factory, (void *)0x1234, luid));
    put_value("low", luid[0]);
    put_value("high", luid[1]);
    done();
    before();
    say("luid.nullout", SLOT(TWO_OUT, factory, FACTORY2_GET_SHARED_RESOURCE_ADAPTER_LUID)(factory, (void *)0x1234, NULL));
    done();
    {
        static const DWORD SLOTS[2][2] = {
            {FACTORY2_REGISTER_STEREO_STATUS_WINDOW, FACTORY2_UNREGISTER_STEREO_STATUS},
            {FACTORY2_REGISTER_OCCLUSION_STATUS_WINDOW, FACTORY2_UNREGISTER_OCCLUSION_STATUS},
        };
        for (i = 0; i < 2; i++) {
            DWORD k;
            for (k = 0; k < 3; k++) {
                cookie = 0xCCCCCCCC;
                before();
                say("status.window", SLOT(REG_WINDOW, factory, SLOTS[i][0])(factory, window, 0x400, &cookie));
                put_value("kind", i);
                put_value("cookie", cookie);
                done();
            }
            before();
            say("status.window.nullhwnd", SLOT(REG_WINDOW, factory, SLOTS[i][0])(factory, NULL, 0x400, &cookie));
            put_value("cookie", cookie);
            done();
            before();
            say("status.window.junk", SLOT(REG_WINDOW, factory, SLOTS[i][0])(factory, (HANDLE)0x1234, 0x400, &cookie));
            done();
            before();
            say("status.window.nullout", SLOT(REG_WINDOW, factory, SLOTS[i][0])(factory, window, 0x400, NULL));
            done();
            before();
            SLOT(UNREG, factory, SLOTS[i][1])(factory, 1);
            say("status.unregister", 0);
            done();
            before();
            SLOT(UNREG, factory, SLOTS[i][1])(factory, 0x1234);
            say("status.unregister.junk", 0);
            done();
        }
    }
    {
        static const DWORD EVENTS[2] = {FACTORY2_REGISTER_STEREO_STATUS_EVENT, FACTORY2_REGISTER_OCCLUSION_STATUS_EVENT};
        HANDLE event = CreateEventA(NULL, 1, 0, NULL);
        for (i = 0; i < 2; i++) {
            cookie = 0xCCCCCCCC;
            before();
            say("status.event", SLOT(TWO_OUT, factory, EVENTS[i])(factory, event, &cookie));
            put_value("kind", i);
            put_value("cookie", cookie);
            done();
            cookie = 0xCCCCCCCC;
            before();
            say("status.event.null", SLOT(TWO_OUT, factory, EVENTS[i])(factory, NULL, &cookie));
            put_value("cookie", cookie);
            done();
            put("status.event.signalled");
            put_value("wait", WaitForSingleObject(event, 0));
            done();
        }
    }
}

static void show_chain(const char *name, void *chain) {
    LEGACY got;
    fill(&got, sizeof got, 0xCC);
    before();
    say(name, SLOT(GET, chain, SWAP_CHAIN3_GET_DESC)(chain, &got));
    {
        const DWORD *words = (const DWORD *)&got;
        put_words(words, sizeof got / 4);
    }
    done();
}

static void create(const char *name, void *for_device, LEGACY *desc) {
    void *made = (void *)0x11;
    DWORD devices = count(device), factories = count(factory);
    before();
    say(name, SLOT(THREE_OUT, factory, FACTORY2_CREATE_SWAP_CHAIN)(factory, for_device, desc, &made));
    put_value("null", made == NULL);
    put_value("untouched", made == (void *)0x11);
    put_value("device", count(device) - devices);
    put_value("factory", count(factory) - factories);
    done();
    if (made != NULL && made != (void *)0x11) {
        show_chain(name, made);
        SLOT(COUNT, made, RELEASE)(made);
    }
}

static void chains(void) {
    HANDLE window = CreateWindowExA(0, "static", "c", 0x00CF0000, 0, 0, 200, 120, NULL, NULL, GetModuleHandleA(NULL), NULL);
    LEGACY good = {64, 32, 60, 1, 28, 0, 0, 1, 0, 0x20, 1, 0, 1, 0, 0};
    LEGACY desc;
    void *made = (void *)0x11;
    good.window = window;
    before();
    say("chain.nulldevice", SLOT(THREE_OUT, factory, FACTORY2_CREATE_SWAP_CHAIN)(factory, NULL, &good, &made));
    put_value("null", made == NULL);
    done();
    made = (void *)0x11;
    before();
    say("chain.nulldesc", SLOT(THREE_OUT, factory, FACTORY2_CREATE_SWAP_CHAIN)(factory, device, NULL, &made));
    put_value("null", made == NULL);
    done();
    before();
    say("chain.nullout", SLOT(THREE_OUT, factory, FACTORY2_CREATE_SWAP_CHAIN)(factory, device, &good, NULL));
    done();
    desc = good;
    create("chain.good", device, &desc);
    desc = good;
    desc.width = 0;
    desc.height = 0;
    create("chain.zerosize", device, &desc);
    desc = good;
    desc.buffers = 0;
    create("chain.zerobuffers", device, &desc);
    desc = good;
    desc.buffers = 2;
    desc.effect = 3;
    create("chain.flip", device, &desc);
    desc = good;
    desc.window = NULL;
    create("chain.nowindow", device, &desc);
    desc = good;
    desc.format = 0;
    create("chain.noformat", device, &desc);
    desc = good;
    desc.format = 87;
    desc.samples = 4;
    create("chain.msaa", device, &desc);
    desc = good;
    desc.usage = 0;
    create("chain.nousage", device, &desc);
    desc = good;
    desc.scanline = 3;
    desc.scaling = 2;
    desc.numerator = 30000;
    desc.denominator = 1001;
    desc.flags = 2;
    create("chain.modes", device, &desc);
    desc = good;
    create("chain.factoryasdevice", factory, &desc);
}

static void adapters(void) {
    static DWORD desc[96];
    static const struct {
        const char *name;
        const IID *iid;
    } ASKED[] = {{"d3d10", &IID_D3D10_DEVICE}, {"d3d101", &IID_D3D10_DEVICE1}, {"d3d11", &IID_D3D11_DEVICE}, {"unknown", &IID_UNKNOWN}, {"nothing", &IID_NOTHING}};
    void *adapter = NULL;
    DWORD a, i;
    for (a = 0; a < 2; a++) {
        SLOT(ENUM, factory, FACTORY2_ENUM_ADAPTERS1)(factory, a, &adapter);
        for (i = 0; i < 5; i++) {
            VERSION version;
            version.low = 0xCCCCCCCC;
            version.high = 0xCCCCCCCC;
            before();
            say("support", SLOT(TWO_OUT, adapter, ADAPTER2_CHECK_INTERFACE_SUPPORT)(adapter, ASKED[i].iid, &version));
            put_value("adapter", a);
            put(" ");
            put(ASKED[i].name);
            put_value("low", version.low);
            put_value("high", version.high);
            done();
        }
        before();
        say("support.nullout", SLOT(TWO_OUT, adapter, ADAPTER2_CHECK_INTERFACE_SUPPORT)(adapter, &IID_D3D10_DEVICE, NULL));
        done();
        before();
        say("support.nulliid", SLOT(TWO_OUT, adapter, ADAPTER2_CHECK_INTERFACE_SUPPORT)(adapter, NULL, desc));
        done();
        fill(desc, sizeof desc, 0xCC);
        before();
        say("desc2", SLOT(GET, adapter, ADAPTER2_GET_DESC2)(adapter, desc));
        put_value("adapter", a);
        /* 名前 128 文字の後ろ: 製造元から LUID まで、旗、二つの細かさ、その次の語。 */
        put_words(desc + 64, 4);
        put_words(desc + 68, 3);
        put_words(desc + 73, 4);
        done();
        before();
        say("desc2.null", SLOT(GET, adapter, ADAPTER2_GET_DESC2)(adapter, NULL));
        done();
        SLOT(COUNT, adapter, RELEASE)(adapter);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_device();
    CreateDXGIFactory1(&IID_DXGI_FACTORY1, &factory);
    parents();
    basics();
    chains();
    adapters();
    put("dxgimore: end\r\n");
    ExitProcess(42);
}
