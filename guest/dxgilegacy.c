/*
 * DXGI_SWAP_CHAIN_DESC (古い形の説明) で作る鎖: IDXGIFactory::CreateSwapChain と D3D11CreateDeviceAndSwapChain。
 *
 * - 受ける説明と拒む説明の答え・最後のエラー・出力先、装置と工場の参照の数。
 * - 作った鎖の説明 (GetDesc・GetDesc1・GetFullscreenDesc・GetHwnd) と、使い道ごとの裏の面の説明。
 * - D3D11CreateDeviceAndSwapChain の省ける引数と、鎖の説明が拒まれたときの装置と文脈。
 */
#include "user.h"
#include "d3d11.h"

IMPORT DWORD WINAPI D3D11CreateDeviceAndSwapChain(void *adapter, DWORD type, HANDLE software, DWORD flags, const DWORD *levels, DWORD count, DWORD sdk, const DWORD *desc, void **chain, void **device, DWORD *level, void **context);

typedef void(WINAPI *FLUSH_CALL)(void *context);
typedef DWORD(WINAPI *CREATE_LEGACY)(void *factory, void *device, const DWORD *desc, void **chain);
typedef DWORD(WINAPI *GET_BY)(void *object, const IID *iid, void **out);
typedef DWORD(WINAPI *BUFFER_BY)(void *chain, DWORD index, const IID *iid, void **out);

static const IID IID_TEXTURE2D = {0x6f15aaf2, 0xd208, 0x4e89, {0x9a, 0xb4, 0x48, 0x95, 0x35, 0xd3, 0x4f, 0x9c}};
static const IID IID_FACTORY = {0x7b7166ec, 0x21c7, 0x44ae, {0xb2, 0x1a, 0xc9, 0xae, 0x32, 0x1a, 0xe3, 0x69}};

enum { WIDTH, HEIGHT, NUMERATOR, DENOMINATOR, FORMAT, SCANLINE, SCALING, SAMPLES, QUALITY, USAGE, BUFFERS, WINDOW, WINDOWED, EFFECT, FLAGS, WORDS };

static HWND window;
static void *factory;

static const DWORD GOOD[WORDS] = {64, 32, 60, 1, 0x1C, 0, 0, 1, 0, 0x20, 1, 0, 1, 0, 0};

static void say(const char *name, DWORD answer) {
    DWORD error = GetLastError();
    put(name);
    put_value("hr", answer);
    put_value("error", error);
}

static DWORD refs(void *object) {
    SLOT(COUNT, object, ADD_REF)(object);
    return SLOT(COUNT, object, RELEASE)(object);
}

/* 説明の語の窓の番地は走らせるたびに変わるので、作った窓かどうかにする。 */
static void say_desc(void *chain) {
    static DWORD words[24];
    HWND hwnd = NULL;
    fill(words, sizeof words, 0xCC);
    put_value("desc", SLOT(GET, chain, SWAP_CHAIN3_GET_DESC)(chain, words));
    words[WINDOW] = words[WINDOW] == (DWORD)window;
    put_words(words, WORDS + 1);
    fill(words, sizeof words, 0xCC);
    put_value("desc1", SLOT(GET, chain, SWAP_CHAIN3_GET_DESC1)(chain, words));
    put_words(words, 13);
    fill(words, sizeof words, 0xCC);
    put_value("full", SLOT(GET, chain, SWAP_CHAIN3_GET_FULLSCREEN_DESC)(chain, words));
    put_words(words, 6);
    put_value("hwnd", SLOT(GET, chain, SWAP_CHAIN3_GET_HWND)(chain, &hwnd));
    put_value("same", hwnd == window);
}

static void say_buffer(void *chain) {
    static DWORD desc[12];
    void *texture = (void *)0x11;
    DWORD answer = SLOT(BUFFER_BY, chain, SWAP_CHAIN3_GET_BUFFER)(chain, 0, &IID_TEXTURE2D, &texture);
    put_value("buffer", answer);
    if (answer != 0) {
        put_value("out", (DWORD)texture);
        return;
    }
    fill(desc, sizeof desc, 0xCC);
    SLOT(DESC, texture, RESOURCE_DESC)(texture, desc);
    put_words(desc, 12);
    SLOT(COUNT, texture, RELEASE)(texture);
}

static void describe_words(DWORD *into) {
    DWORD i;
    for (i = 0; i < WORDS; i++) {
        into[i] = GOOD[i];
    }
    into[WINDOW] = (DWORD)window;
}

/* 一つだけ語を変えた説明で作る。 */
static const DWORD LEVELS[] = {0xB000, 0xA000};

typedef DWORD(WINAPI *CREATE_FOR_HWND)(void *factory, void *device, HWND hwnd, const DWORD *desc, const DWORD *full, void *output, void **chain);

static const struct {
    const char *name;
    DWORD at, value, at2, value2;
} CASES[] = {
    {"good", WIDTH, 64, WIDTH, 64},
    {"zerosize", WIDTH, 0, HEIGHT, 0},
    {"zerowidth", WIDTH, 0, WIDTH, 0},
    {"unrated", NUMERATOR, 0, DENOMINATOR, 0},
    {"ntsc", NUMERATOR, 30000, DENOMINATOR, 1001},
    {"scanline", SCANLINE, 3, SCALING, 2},
    {"format0", FORMAT, 0, FORMAT, 0},
    {"format87", FORMAT, 87, FORMAT, 87},
    {"srgb", FORMAT, 29, FORMAT, 29},
    {"samples0", SAMPLES, 0, SAMPLES, 0},
    {"samples4", SAMPLES, 4, SAMPLES, 4},
    {"usage0", USAGE, 0, USAGE, 0},
    {"usage.shader", USAGE, 0x30, USAGE, 0x30},
    {"usage.shader.only", USAGE, 0x10, USAGE, 0x10},
    {"usage.shared", USAGE, 0xA0, USAGE, 0xA0},
    {"usage.unordered", USAGE, 0x420, USAGE, 0x420},
    {"buffers0", BUFFERS, 0, BUFFERS, 0},
    {"buffers3", BUFFERS, 3, BUFFERS, 3},
    {"buffers17", BUFFERS, 17, BUFFERS, 17},
    {"effect1", EFFECT, 1, EFFECT, 1},
    {"effect2", EFFECT, 2, EFFECT, 2},
    {"flip1", EFFECT, 3, BUFFERS, 1},
    {"flip2", EFFECT, 3, BUFFERS, 2},
    {"flipdiscard", EFFECT, 4, BUFFERS, 2},
    {"flags2", FLAGS, 2, FLAGS, 2},
    {"nowindow", WINDOW, 0, WINDOW, 0},
};

static void *make_chain(const char *name, void *for_device, const DWORD *words) {
    void *chain = (void *)0x11;
    DWORD devices = refs(for_device), factories = refs(factory), answer;
    SetLastError(1234u);
    answer = SLOT(CREATE_LEGACY, factory, FACTORY2_CREATE_SWAP_CHAIN)(factory, for_device, words, &chain);
    say(name, answer);
    if (answer != 0) {
        put_value("out", (DWORD)chain);
        done();
        return NULL;
    }
    put_value("count", refs(chain));
    put_value("device", refs(for_device) - devices);
    put_value("factory", refs(factory) - factories);
    return chain;
}

static void cases(void) {
    DWORD i, words[WORDS];
    for (i = 0; i < sizeof CASES / sizeof CASES[0]; i++) {
        void *chain;
        describe_words(words);
        words[CASES[i].at] = CASES[i].value;
        words[CASES[i].at2] = CASES[i].value2;
        chain = make_chain(CASES[i].name, device, words);
        if (chain == NULL) {
            continue;
        }
        say_desc(chain);
        say_buffer(chain);
        put_value("release", SLOT(COUNT, chain, RELEASE)(chain));
        done();
        SLOT(FLUSH_CALL, context, CONTEXT2_FLUSH)(context);
    }
}

/* 装置のアダプタの親の工場 (GetParent) から作る時の参照の数。 */
static void own_factory(void) {
    static const IID IID_DXGI_DEVICE_ = {0x54ec77fa, 0x1377, 0x44e6, {0x8c, 0x32, 0x88, 0xfd, 0x5f, 0x44, 0xc8, 0x4c}};
    static const IID IID_ADAPTER_ = {0x2411e7e1, 0x12ac, 0x4ccf, {0xbd, 0x14, 0x97, 0x98, 0xe8, 0x53, 0x4d, 0xc0}};
    DWORD words[WORDS], before, devices;
    void *dxgi = NULL, *adapter = NULL, *own = NULL, *other = factory, *chain, *parent = NULL;
    SLOT(QUERY, device, QUERY_INTERFACE)(device, &IID_DXGI_DEVICE_, &dxgi);
    SLOT(GET, dxgi, DXGI_DEVICE3_GET_ADAPTER)(dxgi, &adapter);
    SLOT(GET_BY, adapter, FACTORY2_GET_PARENT)(adapter, &IID_FACTORY, &own);
    SLOT(COUNT, adapter, RELEASE)(adapter);
    SLOT(COUNT, dxgi, RELEASE)(dxgi);
    before = refs(own);
    put_value("own.same", own == other);
    put_value("own.before", before);
    done();
    factory = own;
    describe_words(words);
    devices = refs(device);
    chain = make_chain("own", device, words);
    if (chain != NULL) {
        put_value("own.after", refs(own));
        put_value("parent", SLOT(GET_BY, chain, FACTORY2_GET_PARENT)(chain, &IID_FACTORY, &parent));
        put_value("parent.same", parent == own);
        if (parent != NULL) {
            SLOT(COUNT, parent, RELEASE)(parent);
        }
        put_value("release", SLOT(COUNT, chain, RELEASE)(chain));
        put_value("own.released", refs(own));
        put_value("device.left", refs(device) - devices);
        done();
        SLOT(FLUSH_CALL, context, CONTEXT2_FLUSH)(context);
        put_value("own.flushed", refs(own));
        done();
    }
    factory = other;
    chain = make_chain("other", device, words);
    if (chain != NULL) {
        parent = NULL;
        put_value("parent", SLOT(GET_BY, chain, FACTORY2_GET_PARENT)(chain, &IID_FACTORY, &parent));
        put_value("parent.same", parent == other);
        put_value("parent.own", parent == own);
        if (parent != NULL) {
            SLOT(COUNT, parent, RELEASE)(parent);
        }
        SLOT(COUNT, chain, RELEASE)(chain);
        done();
    }
    SLOT(COUNT, own, RELEASE)(own);
}

/* 同じ説明を IDXGIFactory2::CreateSwapChainForHwnd の形にして作る (別の工場から)。 */
static void for_hwnd(void) {
    DWORD i, words[WORDS];
    for (i = 0; i < sizeof CASES / sizeof CASES[0]; i++) {
        DWORD desc[12], full[5], answer, factories, devices = refs(device);
        void *chain = (void *)0x11, *parent = NULL;
        describe_words(words);
        words[CASES[i].at] = CASES[i].value;
        words[CASES[i].at2] = CASES[i].value2;
        desc[0] = words[WIDTH];
        desc[1] = words[HEIGHT];
        desc[2] = words[FORMAT];
        desc[3] = 0;
        desc[4] = words[SAMPLES];
        desc[5] = words[QUALITY];
        desc[6] = words[USAGE];
        desc[7] = words[BUFFERS];
        desc[8] = 0;
        desc[9] = words[EFFECT];
        desc[10] = 0;
        desc[11] = words[FLAGS];
        full[0] = words[NUMERATOR];
        full[1] = words[DENOMINATOR];
        full[2] = words[SCANLINE];
        full[3] = words[SCALING];
        full[4] = words[WINDOWED];
        factories = refs(factory);
        SetLastError(1234u);
        answer = SLOT(CREATE_FOR_HWND, factory, FACTORY2_CREATE_SWAP_CHAIN_FOR_HWND)(factory, device, (HWND)words[WINDOW], desc, full, NULL, &chain);
        put("hwnd.");
        say(CASES[i].name, answer);
        if (answer != 0) {
            put_value("out", (DWORD)chain);
            done();
            continue;
        }
        put_value("device", refs(device) - devices);
        put_value("factory", refs(factory) - factories);
        put_value("parent", SLOT(GET_BY, chain, FACTORY2_GET_PARENT)(chain, &IID_FACTORY, &parent));
        put_value("parent.same", parent == factory);
        if (parent != NULL) {
            SLOT(COUNT, parent, RELEASE)(parent);
        }
        say_desc(chain);
        say_buffer(chain);
        put_value("release", SLOT(COUNT, chain, RELEASE)(chain));
        done();
        SLOT(FLUSH_CALL, context, CONTEXT2_FLUSH)(context);
    }
}

/* D3D11CreateDevice の、省ける出力。 */
static void plain(const char *name, DWORD wants) {
    void *made = (void *)0x11, *immediate = (void *)0x11;
    DWORD level = 0x11, answer;
    SetLastError(1234u);
    answer = D3D11CreateDevice(NULL, 5, NULL, 0, LEVELS, 2, 7, wants & 2 ? &made : NULL, wants & 4 ? &level : NULL, wants & 8 ? &immediate : NULL);
    say(name, answer);
    put_value("level", level);
    put_value("device", made == (void *)0x11 ? 0x11 : made != NULL);
    put_value("context", immediate == (void *)0x11 ? 0x11 : immediate != NULL);
    if (immediate != NULL && immediate != (void *)0x11) {
        put_value("context.release", SLOT(COUNT, immediate, RELEASE)(immediate));
    }
    if (made != NULL && made != (void *)0x11) {
        put_value("device.release", SLOT(COUNT, made, RELEASE)(made));
    }
    done();
}

static void refusals(void) {
    DWORD words[WORDS], answer;
    void *chain = (void *)0x11, *not_device = factory;
    describe_words(words);
    SetLastError(1234u);
    answer = SLOT(CREATE_LEGACY, factory, FACTORY2_CREATE_SWAP_CHAIN)(factory, NULL, words, &chain);
    say("nulldevice", answer);
    put_value("out", (DWORD)chain);
    done();
    SetLastError(1234u);
    answer = SLOT(CREATE_LEGACY, factory, FACTORY2_CREATE_SWAP_CHAIN)(factory, device, NULL, &chain);
    say("nulldesc", answer);
    put_value("out", (DWORD)chain);
    done();
    SetLastError(1234u);
    answer = SLOT(CREATE_LEGACY, factory, FACTORY2_CREATE_SWAP_CHAIN)(factory, device, words, NULL);
    say("nullout", answer);
    done();
    SetLastError(1234u);
    answer = SLOT(CREATE_LEGACY, factory, FACTORY2_CREATE_SWAP_CHAIN)(factory, not_device, words, &chain);
    say("factory.as.device", answer);
    put_value("out", (DWORD)chain);
    done();
}


/* D3D11CreateDeviceAndSwapChain を、渡さない出力を NULL にして呼ぶ。 */
static void together(const char *name, const DWORD *desc, DWORD wants) {
    void *chain = (void *)0x11, *made = (void *)0x11, *immediate = (void *)0x11;
    DWORD level = 0x11, answer;
    SetLastError(1234u);
    answer = D3D11CreateDeviceAndSwapChain(NULL, 5, NULL, 0, LEVELS, 2, 7, desc, wants & 1 ? &chain : NULL, wants & 2 ? &made : NULL, wants & 4 ? &level : NULL, wants & 8 ? &immediate : NULL);
    say(name, answer);
    put_value("level", level);
    if (answer != 0) {
        put_value("chain", (DWORD)chain);
        put_value("device", (DWORD)made);
        put_value("context", (DWORD)immediate);
        done();
        return;
    }
    put_value("chain", chain == (void *)0x11 ? 0x11 : chain != NULL);
    put_value("device", made == (void *)0x11 ? 0x11 : made != NULL);
    put_value("context", immediate == (void *)0x11 ? 0x11 : immediate != NULL);
    if (chain != NULL && chain != (void *)0x11) {
        void *parent = NULL;
        put_value("chain.count", refs(chain));
        say_desc(chain);
        say_buffer(chain);
        put_value("parent", SLOT(GET_BY, chain, FACTORY2_GET_PARENT)(chain, &IID_FACTORY, &parent));
        if (parent != NULL) {
            void *dxgi = NULL, *adapter = NULL, *own = NULL;
            static const IID IID_DXGI_DEVICE_ = {0x54ec77fa, 0x1377, 0x44e6, {0x8c, 0x32, 0x88, 0xfd, 0x5f, 0x44, 0xc8, 0x4c}};
            put_value("parent.count", refs(parent));
            if (made != NULL && made != (void *)0x11) {
                SLOT(QUERY, made, QUERY_INTERFACE)(made, &IID_DXGI_DEVICE_, &dxgi);
                SLOT(GET, dxgi, DXGI_DEVICE3_GET_ADAPTER)(dxgi, &adapter);
                SLOT(GET_BY, adapter, FACTORY2_GET_PARENT)(adapter, &IID_FACTORY, &own);
                put_value("parent.of.adapter", own == parent);
                SLOT(COUNT, own, RELEASE)(own);
                SLOT(COUNT, adapter, RELEASE)(adapter);
                SLOT(COUNT, dxgi, RELEASE)(dxgi);
            }
            SLOT(COUNT, parent, RELEASE)(parent);
        }
        put_value("release", SLOT(COUNT, chain, RELEASE)(chain));
    }
    if (immediate != NULL && immediate != (void *)0x11) {
        put_value("context.release", SLOT(COUNT, immediate, RELEASE)(immediate));
    }
    if (made != NULL && made != (void *)0x11) {
        put_value("device.release", SLOT(COUNT, made, RELEASE)(made));
    }
    done();
}

static void combined(void) {
    DWORD words[WORDS];
    describe_words(words);
    together("all", words, 15);
    together("nodesc.nochain", NULL, 14);
    together("nodesc", NULL, 15);
    together("desc.nochain", words, 14);
    together("chain.only", words, 1);
    together("device.only", words, 2);
    together("nothing", NULL, 0);
    words[FORMAT] = 0;
    together("bad.format", words, 15);
    describe_words(words);
    words[WINDOW] = 0;
    together("bad.window", words, 15);
    describe_words(words);
    words[BUFFERS] = 0;
    together("bad.buffers", words, 15);
    together("bad.nochain", words, 14);
    words[BUFFERS] = 1;
    words[FORMAT] = 0;
    together("badformat.chain.only", words, 1);
    plain("plain.all", 14);
    plain("plain.nothing", 0);
    plain("plain.device", 2);
    plain("plain.level", 4);
    plain("plain.context", 8);
    plain("plain.nolevel", 10);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    WNDCLASSA wc = {0, DefWindowProcA, 0, 0, NULL, NULL, NULL, NULL, NULL, "legacy"};
    wc.instance = GetModuleHandleA(NULL);
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "legacy", "w", 0x00CF0000, 0, 0, 200, 120, NULL, NULL, GetModuleHandleA(NULL), NULL);
    open_device();
    CreateDXGIFactory1(&IID_DXGI_FACTORY1, &factory);
    cases();
    own_factory();
    for_hwnd();
    refusals();
    combined();
    ExitProcess(0);
}
