/*
 * DXGI の差し替えの鎖の縦断シナリオ (体験版 35b2 の Unity が画面へ出す順)。
 *
 * - CreateSwapChainForHwnd の答えと拒み方、鎖の説明、裏の面の説明と参照の数。
 * - 作る・出す・大きさを変える間にウィンドウへ届くメッセージと最後のエラー。
 * - ResizeBuffers・ResizeTarget・SetFullscreenState・GetContainingOutput・MakeWindowAssociation の答え。
 * - 装置の DXGI の顔 (GetAdapter・GetParent) と、顔をまたいで付けたデータ。
 * - 段か枚の多い staging の歩幅。
 */
#include "user.h"
#include "d3d11.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);

typedef struct {
    DWORD width, height, mips, array, format, samples, quality, usage, bind, cpu, misc;
} TEXTURE2;

/* DXGI_SWAP_CHAIN_DESC1。 */
typedef struct {
    DWORD width, height, format, stereo, samples, quality, usage, buffers, scaling, effect, alpha, flags;
} CHAIN;

/* DXGI_SWAP_CHAIN_FULLSCREEN_DESC。 */
typedef struct {
    DWORD numerator, denominator, order, scaling, windowed;
} FULLSCREEN;

typedef DWORD(WINAPI *CREATE_CHAIN)(void *factory, void *device, HWND hwnd, const CHAIN *desc, const FULLSCREEN *full, void *output, void **chain);
typedef DWORD(WINAPI *ASSOCIATE)(void *factory, HWND hwnd, DWORD flags);
typedef DWORD(WINAPI *ASSOCIATED)(void *factory, HWND *hwnd);
typedef DWORD(WINAPI *GET_BY)(void *object, const IID *iid, void **out);
typedef DWORD(WINAPI *BUFFER_BY)(void *chain, DWORD index, const IID *iid, void **out);
typedef DWORD(WINAPI *TWO_WORDS)(void *object, DWORD first, DWORD second);
typedef DWORD(WINAPI *SET_FULL)(void *chain, DWORD full, void *output);
typedef DWORD(WINAPI *GET_FULL)(void *chain, DWORD *full, void **output);
typedef DWORD(WINAPI *RESIZE)(void *chain, DWORD buffers, DWORD width, DWORD height, DWORD format, DWORD flags);
typedef DWORD(WINAPI *RETARGET)(void *chain, const DWORD *mode);
typedef DWORD(WINAPI *PRIVATE_SET)(void *object, const IID *name, DWORD size, const void *data);
typedef DWORD(WINAPI *PRIVATE_GET)(void *object, const IID *name, DWORD *size, void *data);
typedef DWORD(WINAPI *MAP_CALL)(void *context, void *resource, DWORD sub, DWORD type, DWORD flags, MAPPED *mapped);
typedef void(WINAPI *UNMAP_CALL)(void *context, void *resource, DWORD sub);
typedef void(WINAPI *PAIR_CALL)(void *context, void *first, void *second);
typedef void(WINAPI *PLAIN_CALL)(void *context);
typedef void(WINAPI *CLEAR_COLOR)(void *context, void *view, const DWORD *color);
typedef void(WINAPI *CLEAR_DEPTH)(void *context, void *view, DWORD flags, DWORD depth, DWORD stencil);
typedef void(WINAPI *TARGETS_CALL)(void *context, DWORD many, void **targets, void *depth);
typedef void(WINAPI *TARGETS_TAKE)(void *context, DWORD many, void **targets, void **depth);
typedef void(WINAPI *RECTS_CALL)(void *context, DWORD many, const void *rects);
typedef void(WINAPI *RECTS_TAKE)(void *context, DWORD *many, void *rects);

static const IID IID_CHAIN = {0x310d36a0, 0xd2e7, 0x4c0a, {0xaa, 0x04, 0x6a, 0x9d, 0x23, 0xb8, 0x88, 0x6a}};
static const IID IID_CHAIN1 = {0x790a45f7, 0x0d42, 0x4876, {0x98, 0x3a, 0x0a, 0x55, 0xcf, 0xe6, 0xf4, 0xaa}};
static const IID IID_CHAIN2 = {0xa8be2ac4, 0x199f, 0x4946, {0xb3, 0x31, 0x79, 0x59, 0x9f, 0xb9, 0x8d, 0xe7}};
static const IID IID_CHAIN3 = {0x94d99bdb, 0xf1f8, 0x4ab0, {0xb2, 0x36, 0x7d, 0xa0, 0x17, 0x0e, 0xda, 0xb1}};
static const IID IID_OBJECT = {0xaec22fb8, 0x76f3, 0x4639, {0x9b, 0xe0, 0x28, 0xeb, 0x43, 0xa6, 0x7a, 0x2e}};
static const IID IID_DEVICE_CHILD = {0x3d3e0379, 0xf9de, 0x4d58, {0xbb, 0x6c, 0x18, 0xd6, 0x29, 0x92, 0xf1, 0xa6}};
static const IID IID_DXGI_RESOURCE = {0x035f3ab4, 0x482e, 0x4e50, {0xb4, 0x1f, 0x8a, 0x7f, 0x8b, 0xd8, 0x96, 0x0b}};
static const IID IID_DEVICE = {0xdb6f6ddb, 0xac77, 0x4e88, {0x82, 0x53, 0x81, 0x9d, 0xf9, 0xbb, 0xf1, 0x40}};
static const IID IID_RESOURCE = {0xdc8e63f3, 0xd12b, 0x4952, {0xb4, 0x7b, 0x5e, 0x45, 0x02, 0x6a, 0x86, 0x2d}};
static const IID IID_TEXTURE2D = {0x6f15aaf2, 0xd208, 0x4e89, {0x9a, 0xb4, 0x48, 0x95, 0x35, 0xd3, 0x4f, 0x9c}};
static const IID IID_SURFACE = {0xcafcb56c, 0x6ac3, 0x4889, {0xbf, 0x47, 0x9e, 0x23, 0xbb, 0xd2, 0x60, 0xec}};

static void *factory, *dxgi, *adapter;
static HWND window;
static DWORD listening;

/* カーソルがたまたまウィンドウの上にあると届くメッセージ (WM_SETCURSOR・WM_NCHITTEST・ウィンドウの中と外のマウス)。 */
static BOOL of_mouse(UINT msg) {
    return msg == 0x0020u || msg == 0x0084u || (msg >= 0x00A0u && msg <= 0x00A9u) || (msg >= 0x0200u && msg <= 0x020Eu) || (msg >= 0x02A0u && msg <= 0x02A3u);
}

/* 走らせるたびに変わるか、よそから届くメッセージは書かない。途中の最後のエラーも、まれに 0 になるので書かない。 */
static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (listening && msg < 0xC000u && msg != 0x003Du && msg != 0x007Fu && msg != 0x0088u && msg != 0x0282u && msg != 0x000Du && msg != 0x000Eu && msg != 0x0164u && !of_mouse(msg)) {
        put("  message");
        put_value("msg", msg);
        if (msg == WM_SIZE) {
            put_value("wparam", wparam);
            put_value("lparam", (DWORD)lparam);
        }
        if (msg == 0x46 || msg == 0x47) {
            /* WINDOWPOS の後ろの窓は NULL かどうかだけ、位置・大きさ・旗はそのまま。 */
            const DWORD *place = (const DWORD *)lparam;
            put_value("top", place[1] == 0);
            put_words(place + 2, 5);
        }
        if (msg == 0x83 && wparam != 0) {
            /* NCCALCSIZE_PARAMS の三つの長方形の後ろの WINDOWPOS の旗。 */
            put_value("flags", (*(const DWORD *const *)(lparam + 48))[6]);
        }
        done();
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void pump(const char *name) {
    MSG msg;
    put(name);
    put(" posted");
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        if (msg.message < 0xC000u && msg.hwnd == window && !of_mouse(msg.message)) {
            put_value("msg", msg.message);
        }
        DispatchMessageA(&msg);
    }
    done();
}

static void before(void) { SetLastError(1234u); }

static void after(const char *name, DWORD answer) {
    DWORD error = GetLastError();
    put(name);
    put_value("hr", answer);
    put_value("error", error);
}

static HWND make_window(const char *title, DWORD style, int width, int height) {
    return CreateWindowExA(0, "swap", title, style, 0, 0, width, height, NULL, NULL, GetModuleHandleA(NULL), NULL);
}

static void *chain(const char *name, void *for_device, HWND hwnd, const CHAIN *desc, const FULLSCREEN *full) {
    void *made = (void *)0x11;
    DWORD answer, devices = count(device), factories = count(factory);
    before();
    answer = SLOT(CREATE_CHAIN, factory, FACTORY2_CREATE_SWAP_CHAIN_FOR_HWND)(factory, for_device, hwnd, desc, full, NULL, &made);
    after(name, answer);
    if (answer != 0) {
        put_value("out", (DWORD)made);
        done();
        return NULL;
    }
    put_value("count", count(made));
    put_value("device", count(device) - devices);
    put_value("factory", count(factory) - factories);
    done();
    return made;
}

static void describe(const char *name, void *made) {
    static DWORD desc[20];
    HWND hwnd = NULL;
    DWORD answer;
    put(name);
    fill(desc, sizeof desc, 0xCC);
    answer = SLOT(GET, made, SWAP_CHAIN3_GET_DESC)(made, desc);
    put_value("desc", answer);
    desc[11] = desc[11] == (DWORD)window;
    put_words(desc, 16);
    fill(desc, sizeof desc, 0xCC);
    put_value("desc1", SLOT(GET, made, SWAP_CHAIN3_GET_DESC1)(made, desc));
    put_words(desc, 13);
    fill(desc, sizeof desc, 0xCC);
    put_value("full", SLOT(GET, made, SWAP_CHAIN3_GET_FULLSCREEN_DESC)(made, desc));
    put_words(desc, 6);
    put_value("hwnd", SLOT(GET, made, SWAP_CHAIN3_GET_HWND)(made, &hwnd));
    put_value("same", hwnd == window);
    done();
}

static void *back(const char *name, void *made, DWORD index, const IID *iid) {
    static DWORD desc[12];
    void *got = (void *)0x11;
    DWORD answer, chains = count(made), devices = count(device);
    before();
    answer = SLOT(BUFFER_BY, made, SWAP_CHAIN3_GET_BUFFER)(made, index, iid, &got);
    after(name, answer);
    if (answer != 0) {
        put_value("out", (DWORD)got);
        done();
        return NULL;
    }
    put_value("count", count(got));
    put_value("chain", count(made) - chains);
    put_value("device", count(device) - devices);
    if (iid != &IID_SURFACE) {
        fill(desc, sizeof desc, 0xCC);
        SLOT(DESC, got, RESOURCE_DESC)(got, desc);
        put_words(desc, 12);
    }
    done();
    return got;
}

/* 裏の面の (0, 0) と右下の画素。 */
static void peek(const char *name, void *texture) {
    TEXTURE2 desc;
    MAPPED mapped = {NULL, 0, 0};
    void *read = NULL;
    SLOT(DESC, texture, RESOURCE_DESC)(texture, &desc);
    desc.usage = USAGE_STAGING;
    desc.bind = desc.misc = 0;
    desc.cpu = CPU_READ;
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, &desc, NULL, &read);
    SLOT(PAIR_CALL, context, CONTEXT2_COPY_RESOURCE)(context, read, texture);
    put(name);
    put_value("hr", SLOT(MAP_CALL, context, CONTEXT2_MAP)(context, read, 0, 1, 0, &mapped));
    put_value("first", ((DWORD *)mapped.data)[0]);
    put_value("last", *(DWORD *)((char *)mapped.data + (desc.height - 1) * mapped.row + (desc.width - 1) * 4));
    done();
    SLOT(UNMAP_CALL, context, CONTEXT2_UNMAP)(context, read, 0);
    SLOT(COUNT, read, RELEASE)(read);
}

static void rects(const char *name) {
    RECT rect;
    put(name);
    GetClientRect(window, &rect);
    put_value("client", (DWORD)rect.right);
    put_value("by", (DWORD)rect.bottom);
    GetWindowRect(window, &rect);
    put_value("window", (DWORD)(rect.right - rect.left));
    put_value("by", (DWORD)(rect.bottom - rect.top));
    put_value("left", (DWORD)rect.left);
    put_value("top", (DWORD)rect.top);
    done();
}

static void present(const char *name, void *made, DWORD interval, DWORD flags) {
    DWORD answer, presents = 0;
    before();
    answer = SLOT(TWO_WORDS, made, SWAP_CHAIN3_PRESENT)(made, interval, flags);
    after(name, answer);
    put_value("asked", SLOT(GET, made, SWAP_CHAIN3_GET_LAST_PRESENT_COUNT)(made, &presents));
    put_value("presents", presents);
    done();
}

static void *view_of(void *texture) {
    void *view = NULL;
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, texture, NULL, &view);
    return view;
}

static void faces(void) {
    static const IID NAME = {0x429b8c22, 0x9188, 0x4b0c, {0x87, 0x42, 0xac, 0xb0, 0xbf, 0x85, 0xc2, 0x00}};
    static const TEXTURE2 SMALL = {4, 4, 1, 1, 0x1C, 1, 0, 0, BIND_SRV, 0, 0};
    void *got = NULL, *texture = NULL, *resource = NULL;
    DWORD size = 16, base = count(adapter);
    char data[16];
    before();
    after("dxgi.adapter", SLOT(GET, dxgi, DXGI_DEVICE3_GET_ADAPTER)(dxgi, &got));
    put_value("same", got == adapter);
    put_value("held", count(adapter) - base);
    put_value("release", SLOT(COUNT, got, RELEASE)(got) - base);
    done();
    got = (void *)0x11;
    after("dxgi.parent", SLOT(GET_BY, dxgi, FACTORY2_GET_PARENT)(dxgi, &IID_DXGI_ADAPTER, &got));
    put_value("same", got == adapter);
    SLOT(COUNT, got, RELEASE)(got);
    done();
    got = (void *)0x11;
    after("dxgi.parent.device", SLOT(GET_BY, dxgi, FACTORY2_GET_PARENT)(dxgi, &IID_DEVICE, &got));
    put_value("out", (DWORD)got);
    done();
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, &SMALL, NULL, &texture);
    after("resource", SLOT(QUERY, texture, QUERY_INTERFACE)(texture, &IID_DXGI_RESOURCE, &resource));
    done();
    put("private");
    put_value("set", SLOT(PRIVATE_SET, resource, FACTORY2_SET_PRIVATE_DATA)(resource, &NAME, 5, "abcde"));
    put_value("other", SLOT(PRIVATE_GET, texture, CHILD_GET_PRIVATE)(texture, &NAME, &size, data));
    size = 16;
    put_value("own", SLOT(PRIVATE_GET, resource, FACTORY2_GET_PRIVATE_DATA)(resource, &NAME, &size, data));
    put_value("size", size);
    put_value("remove", SLOT(PRIVATE_SET, resource, FACTORY2_SET_PRIVATE_DATA)(resource, &NAME, 0, NULL));
    put_value("again", SLOT(PRIVATE_SET, resource, FACTORY2_SET_PRIVATE_DATA)(resource, &NAME, 0, NULL));
    done();
    got = (void *)0x11;
    after("resource.parent", SLOT(GET_BY, resource, FACTORY2_GET_PARENT)(resource, &IID_DXGI_DEVICE, &got));
    put_value("same", got == dxgi);
    if (got != NULL && got != (void *)0x11) {
        SLOT(COUNT, got, RELEASE)(got);
    }
    done();
    got = (void *)0x11;
    after("resource.device", SLOT(GET_BY, resource, 7)(resource, &IID_DXGI_DEVICE, &got));
    put_value("same", got == dxgi);
    if (got != NULL && got != (void *)0x11) {
        SLOT(COUNT, got, RELEASE)(got);
    }
    done();
    size = 16;
    put("device.private");
    put_value("set", SLOT(PRIVATE_SET, device, 35)(device, &NAME, 5, "abcde"));
    put_value("get", SLOT(PRIVATE_GET, device, 34)(device, &NAME, &size, data));
    put_value("size", size);
    size = 16;
    put_value("dxgi", SLOT(PRIVATE_GET, dxgi, FACTORY2_GET_PRIVATE_DATA)(dxgi, &NAME, &size, data));
    size = 16;
    put_value("adapter.missing", SLOT(PRIVATE_GET, adapter, FACTORY2_GET_PRIVATE_DATA)(adapter, &NAME, &size, data));
    put_value("adapter.set", SLOT(PRIVATE_SET, adapter, FACTORY2_SET_PRIVATE_DATA)(adapter, &NAME, 5, "abcde"));
    size = 16;
    put_value("adapter.get", SLOT(PRIVATE_GET, adapter, FACTORY2_GET_PRIVATE_DATA)(adapter, &NAME, &size, data));
    done();
    SLOT(COUNT, resource, RELEASE)(resource);
    SLOT(COUNT, texture, RELEASE)(texture);
}

static void pitches(void) {
    /* 段だけ・枚だけ・両方と、幅の半端な形。 */
    static const TEXTURE2 STAGING[] = {
        {7, 6, 3, 1, 0x1C, 1, 0, 3, 0, CPU_READ, 0}, {7, 6, 1, 2, 0x1C, 1, 0, 3, 0, CPU_READ, 0}, {7, 6, 2, 2, 0x41, 1, 0, 3, 0, CPU_READ, 0},
        {7, 6, 3, 1, 0x3D, 1, 0, 3, 0, CPU_READ, 0}, {7, 6, 3, 1, 0x38, 1, 0, 3, 0, CPU_READ, 0}, {7, 6, 3, 1, 0x02, 1, 0, 3, 0, CPU_READ, 0},
        {12, 20, 3, 1, 0x4D, 1, 0, 3, 0, CPU_READ, 0}, {5, 9, 1, 3, 0x0A, 1, 0, 3, 0, CPU_READ, 0}, {6, 5, 1, 1, 0x44, 1, 0, 3, 0, CPU_READ, 0},
    };
    static const DWORD VOLUMES[][9] = {
        {4, 4, 16, 1, 0x41, 3, 0, CPU_READ, 0}, {5, 6, 7, 1, 0x1C, 3, 0, CPU_READ, 0}, {5, 6, 7, 3, 0x1C, 3, 0, CPU_READ, 0}, {5, 6, 7, 3, 0x41, 3, 0, CPU_READ, 0},
    };
    DWORD i, sub;
    for (i = 0; i < sizeof STAGING / sizeof STAGING[0] + sizeof VOLUMES / sizeof VOLUMES[0]; i++) {
        DWORD volume = i >= sizeof STAGING / sizeof STAGING[0], subs, answer;
        void *made = NULL;
        if (volume) {
            const DWORD *desc = VOLUMES[i - sizeof STAGING / sizeof STAGING[0]];
            subs = desc[3];
            answer = SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_3D)(device, desc, NULL, &made);
        } else {
            subs = STAGING[i].mips * STAGING[i].array;
            answer = SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, &STAGING[i], NULL, &made);
        }
        put("pitches");
        put_value("index", i);
        put_value("hr", answer);
        for (sub = 0; answer == 0 && sub < subs; sub++) {
            MAPPED mapped = {NULL, 0, 0};
            static char *first;
            put_value("map", SLOT(MAP_CALL, context, CONTEXT2_MAP)(context, made, sub, 1, 0, &mapped));
            put_value("row", mapped.row);
            put_value("depth", mapped.depth);
            if (sub == 0) {
                first = mapped.data;
            }
            put_value("at", (DWORD)((char *)mapped.data - first));
            SLOT(UNMAP_CALL, context, CONTEXT2_UNMAP)(context, made, sub);
        }
        done();
        if (made != NULL) {
            SLOT(COUNT, made, RELEASE)(made);
        }
    }
}

/* 範囲の外の深度と一緒に消す stencil、範囲の外の旗。 */
static void depths(void) {
    static const TEXTURE2 DEPTH = {1, 1, 1, 1, 0x2D, 1, 0, 0, BIND_DSV, 0, 0};
    static const DWORD CASES[][3] = {{3, 0x3F000000, 0x11}, {3, 0xBF800000, 0x22}, {2, 0x40000000, 0x33}, {1, 0x40000000, 0x44}, {7, 0x3E800000, 0x55}, {3, 0x3F800001, 0x66}, {3, 0x80000000, 0x77}, {3, 0x00000001, 0x188}};
    void *texture = NULL, *view = NULL;
    DWORD i;
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, &DEPTH, NULL, &texture);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_DEPTH_STENCIL_VIEW)(device, texture, NULL, &view);
    for (i = 0; i < sizeof CASES / sizeof CASES[0]; i++) {
        SLOT(CLEAR_DEPTH, context, CONTEXT2_CLEAR_DEPTH_STENCIL_VIEW)(context, view, CASES[i][0], CASES[i][1], CASES[i][2]);
        put_value("case", i);
        peek(" depth", texture);
    }
    SLOT(COUNT, view, RELEASE)(view);
    SLOT(COUNT, texture, RELEASE)(texture);
}

/* 誤った矩形の組。 */
static void scissors(void) {
    static const LONG RECTS[][8] = {{0, 0, 4, 4, 1, 1, 2, 2}, {0, 0, 4, 4, 5, 1, 2, 2}, {0, 0, 0, 0, 1, 1, 2, 2}, {-5, -6, 4, 4, 1, 1, 2, 2}, {0, 9, 4, 4, 1, 1, 2, 2}};
    static const DWORD PORTS[][6] = {{0, 0, 0x3F800000, 0x3F800000, 0, 0x3F800000}, {0, 0, 0xBF800000, 0x3F800000, 0, 0x3F800000}, {0, 0, 0x3F800000, 0x3F800000, 0x3F800000, 0}, {0, 0, 0, 0, 0, 0x40000000}, {0xC7000100, 0, 0x3F800000, 0x3F800000, 0, 0x3F800000}, {0x7FC00000, 0, 0x3F800000, 0x3F800000, 0, 0x3F800000}};
    DWORD i, many;
    static DWORD got[12];
    for (i = 0; i < sizeof RECTS / sizeof RECTS[0]; i++) {
        SLOT(RECTS_CALL, context, CONTEXT2_RS_SET_SCISSOR_RECTS)(context, 2, RECTS[i]);
        many = 2;
        fill(got, sizeof got, 0xCC);
        SLOT(RECTS_TAKE, context, CONTEXT2_RS_GET_SCISSOR_RECTS)(context, &many, got);
        put_value("scissors", i);
        put_value("many", many);
        put_words(got, 8);
        done();
    }
    for (i = 0; i < sizeof PORTS / sizeof PORTS[0]; i++) {
        SLOT(RECTS_CALL, context, CONTEXT2_RS_SET_VIEWPORTS)(context, 1, PORTS[i]);
        many = 1;
        fill(got, sizeof got, 0xCC);
        SLOT(RECTS_TAKE, context, CONTEXT2_RS_GET_VIEWPORTS)(context, &many, got);
        put_value("viewport", i);
        put_value("many", many);
        put_words(got, 6);
        done();
    }
    SLOT(PLAIN_CALL, context, CONTEXT2_CLEAR_STATE)(context);
}

static void swap(void) {
    static const FULLSCREEN WINDOWED = {0, 0, 0, 0, 1}, RATED = {60, 1, 0, 0, 1};
    static const CHAIN GOOD = {190, 70, 0x1C, 0, 1, 0, 0x30, 1, 0, 0, 0, 0};
    /* Unity の鎖 (画面の設定を切り替えてよい旗 DXGI_SWAP_CHAIN_FLAG_ALLOW_MODE_SWITCH)。 */
    static const FULLSCREEN UNRATED = {0, 1, 0, 0, 1};
    static const CHAIN SWITCHING = {190, 70, 0x1C, 0, 1, 0, 0x30, 1, 0, 0, 0, 2};
    static const struct {
        const char *name;
        CHAIN desc;
    } BAD[] = {
        {"bad.format", {64, 48, 0, 0, 1, 0, 0x30, 1, 0, 0, 0, 0}},       {"bad.depth", {64, 48, 0x14, 0, 1, 0, 0x30, 1, 0, 0, 0, 0}},
        {"bad.srgb", {64, 48, 0x1D, 0, 1, 0, 0x30, 1, 0, 0, 0, 0}},      {"bad.samples0", {64, 48, 0x1C, 0, 0, 0, 0x30, 1, 0, 0, 0, 0}},
        {"bad.buffers0", {64, 48, 0x1C, 0, 1, 0, 0x30, 0, 0, 0, 0, 0}},  {"bad.buffers17", {64, 48, 0x1C, 0, 1, 0, 0x30, 17, 0, 0, 0, 0}},
        {"bad.effect2", {64, 48, 0x1C, 0, 1, 0, 0x30, 1, 0, 2, 0, 0}},   {"bad.flip1", {64, 48, 0x1C, 0, 1, 0, 0x30, 1, 0, 3, 0, 0}},
        {"bad.flip.stretch", {64, 48, 0x1C, 0, 1, 0, 0x30, 2, 1, 0, 0, 0}},
    };
    static const DWORD COLOR[4] = {0x3F800000, 0x3F000000, 0, 0x3F800000};
    static const DWORD MODE[7] = {80, 60, 0, 0, 0x1C, 0, 0};
    static DWORD stats[8];
    void *made, *texture, *view, *output = (void *)0x11, *again, *owner = NULL, *got = NULL;
    HWND associated = (HWND)0xFFF1u;
    DWORD i, full = 0xCC, answer;
    listening = 1;
    line("stereo", SLOT(COUNT, factory, FACTORY2_IS_WINDOWED_STEREO_ENABLED)(factory));
    for (i = 0; i < sizeof BAD / sizeof BAD[0]; i++) {
        made = chain(BAD[i].name, device, window, &BAD[i].desc, &WINDOWED);
        if (made != NULL) {
            SLOT(COUNT, made, RELEASE)(made);
            SLOT(PLAIN_CALL, context, CONTEXT2_FLUSH)(context);
        }
    }
    chain("bad.device", factory, window, &GOOD, &WINDOWED);
    chain("bad.hwnd", device, NULL, &GOOD, &WINDOWED);
    chain("bad.desc", device, window, NULL, &WINDOWED);
    made = chain("chain", device, window, &GOOD, &RATED);
    pump("chain");
    describe("chain", made);
    put("chain queries");
    {
        static const struct {
            const char *name;
            const IID *iid;
        } ASKED[] = {{"unknown", &IID_UNKNOWN}, {"object", &IID_OBJECT}, {"child", &IID_DEVICE_CHILD}, {"chain", &IID_CHAIN}, {"chain1", &IID_CHAIN1}, {"chain2", &IID_CHAIN2}, {"chain3", &IID_CHAIN3}, {"nothing", &IID_NOTHING}};
        for (i = 0; i < sizeof ASKED / sizeof ASKED[0]; i++) {
            got = (void *)0x11;
            put_value(ASKED[i].name, SLOT(QUERY, made, QUERY_INTERFACE)(made, ASKED[i].iid, &got));
            put_value("same", got == made);
            if (got != NULL) {
                SLOT(COUNT, got, RELEASE)(got);
            }
        }
    }
    done();
    again = chain("second", device, window, &GOOD, &WINDOWED);
    if (again != NULL) {
        describe("second", again);
        SetLastError(1234u);
        SLOT(COUNT, again, RELEASE)(again);
        line("second.released", GetLastError());
        before();
        SLOT(PLAIN_CALL, context, CONTEXT2_FLUSH)(context);
        line("second.flushed", GetLastError());
    }
    before();
    after("chain.device", SLOT(GET_BY, made, SWAP_CHAIN3_GET_DEVICE)(made, &IID_DEVICE, &owner));
    put_value("same", owner == device);
    SLOT(COUNT, owner, RELEASE)(owner);
    done();
    after("chain.parent", SLOT(GET_BY, made, FACTORY2_GET_PARENT)(made, &IID_DXGI_FACTORY1, &owner));
    put_value("same", owner == factory);
    SLOT(COUNT, owner, RELEASE)(owner);
    done();
    before();
    after("association", SLOT(ASSOCIATE, factory, FACTORY2_MAKE_WINDOW_ASSOCIATION)(factory, window, 3));
    put_value("asked", SLOT(ASSOCIATED, factory, FACTORY2_GET_WINDOW_ASSOCIATION)(factory, &associated));
    put_value("same", associated == window);
    put_value("null", associated == NULL);
    put_value("flags8", SLOT(ASSOCIATE, factory, FACTORY2_MAKE_WINDOW_ASSOCIATION)(factory, window, 8));
    done();
    pump("association");
    texture = back("buffer", made, 0, &IID_TEXTURE2D);
    again = back("buffer.again", made, 0, &IID_RESOURCE);
    line("buffer.same", again == texture);
    SLOT(COUNT, again, RELEASE)(again);
    again = back("buffer.surface", made, 0, &IID_SURFACE);
    SLOT(COUNT, again, RELEASE)(again);
    back("buffer.1", made, 1, &IID_TEXTURE2D);
    back("buffer.device", made, 0, &IID_DEVICE);
    view = view_of(texture);
    /* 新しい面の画素は、前に使ったメモリの値が残ることがあるので、塗る前には読まない。 */
    SLOT(CLEAR_COLOR, context, CONTEXT2_CLEAR_RENDER_TARGET_VIEW)(context, view, COLOR);
    SLOT(TARGETS_CALL, context, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &view, NULL);
    present("present.hidden", made, 0, 0);
    pump("present.hidden");
    got = NULL;
    SLOT(TARGETS_TAKE, context, CONTEXT2_OM_GET_RENDER_TARGETS)(context, 1, &got, NULL);
    line("present.bound", got == view);
    if (got != NULL) {
        SLOT(COUNT, got, RELEASE)(got);
    }
    listening = 0;
    ShowWindow(window, 5);
    pump("shown");
    listening = 1;
    present("present.test", made, 0, 1);
    present("present.interval5", made, 5, 0);
    present("present.shown", made, 0, 0);
    peek("presented", texture);
    pump("present.shown");
    before();
    fill(stats, sizeof stats, 0);
    after("statistics", SLOT(GET, made, SWAP_CHAIN3_GET_FRAME_STATISTICS)(made, stats));
    put_value("presents", stats[0]);
    done();
    before();
    answer = SLOT(GET, made, SWAP_CHAIN3_GET_CONTAINING_OUTPUT)(made, &output);
    after("output", answer);
    put_value("null", output == NULL);
    done();
    if (answer == 0) {
        SLOT(COUNT, output, RELEASE)(output);
    }
    before();
    after("fullscreen.off", SLOT(SET_FULL, made, SWAP_CHAIN3_SET_FULLSCREEN_STATE)(made, 0, NULL));
    done();
    output = (void *)0x11;
    after("fullscreen", SLOT(GET_FULL, made, SWAP_CHAIN3_GET_FULLSCREEN_STATE)(made, &full, &output));
    put_value("full", full);
    put_value("output", (DWORD)output);
    done();
    pump("fullscreen.off");
    rects("target.before");
    before();
    after("target", SLOT(RETARGET, made, SWAP_CHAIN3_RESIZE_TARGET)(made, MODE));
    done();
    pump("target");
    rects("target.after");
    before();
    after("target.same", SLOT(RETARGET, made, SWAP_CHAIN3_RESIZE_TARGET)(made, MODE));
    put_value("null", SLOT(RETARGET, made, SWAP_CHAIN3_RESIZE_TARGET)(made, NULL));
    done();
    pump("target.same");
    rects("target.same");
    before();
    after("resize.held", SLOT(RESIZE, made, SWAP_CHAIN3_RESIZE_BUFFERS)(made, 1, 96, 32, 0x1C, 0));
    done();
    describe("resize.held", made);
    put_value("texture", SLOT(COUNT, texture, RELEASE)(texture));
    done();
    after("resize.view", SLOT(RESIZE, made, SWAP_CHAIN3_RESIZE_BUFFERS)(made, 1, 96, 32, 0x1C, 0));
    put_value("view", SLOT(COUNT, view, RELEASE)(view));
    done();
    after("resize.bound", SLOT(RESIZE, made, SWAP_CHAIN3_RESIZE_BUFFERS)(made, 1, 96, 32, 0x1C, 0));
    got = (void *)0x11;
    SLOT(TARGETS_TAKE, context, CONTEXT2_OM_GET_RENDER_TARGETS)(context, 1, &got, NULL);
    put_value("bound", got != NULL);
    if (got != NULL) {
        SLOT(COUNT, got, RELEASE)(got);
    }
    SLOT(TARGETS_CALL, context, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 0, NULL, NULL);
    done();
    before();
    after("resize", SLOT(RESIZE, made, SWAP_CHAIN3_RESIZE_BUFFERS)(made, 1, 96, 32, 0x1C, 0));
    done();
    describe("resize", made);
    pump("resize");
    before();
    after("resize.keep", SLOT(RESIZE, made, SWAP_CHAIN3_RESIZE_BUFFERS)(made, 0, 0, 0, 0, 0));
    done();
    describe("resize.keep", made);
    before();
    after("resize.format", SLOT(RESIZE, made, SWAP_CHAIN3_RESIZE_BUFFERS)(made, 1, 16, 16, 0x14, 0));
    done();
    before();
    after("resize.flags", SLOT(RESIZE, made, SWAP_CHAIN3_RESIZE_BUFFERS)(made, 1, 16, 16, 0x1C, 2));
    done();
    describe("resize.flags", made);
    before();
    after("resize.bgra", SLOT(RESIZE, made, SWAP_CHAIN3_RESIZE_BUFFERS)(made, 1, 16, 16, 0x57, 0));
    done();
    texture = back("resized", made, 0, &IID_RESOURCE);
    SLOT(COUNT, texture, RELEASE)(texture);
    SLOT(PLAIN_CALL, context, CONTEXT2_CLEAR_STATE)(context);
    SLOT(PLAIN_CALL, context, CONTEXT2_FLUSH)(context);
    put_value("chain.release", SLOT(COUNT, made, RELEASE)(made));
    put_value("factory", count(factory));
    done();
    SLOT(PLAIN_CALL, context, CONTEXT2_FLUSH)(context);
    pump("released");
    made = chain("after", device, window, &GOOD, NULL);
    describe("after", made);
    put_value("chain.release", SLOT(COUNT, made, RELEASE)(made));
    done();
    SLOT(PLAIN_CALL, context, CONTEXT2_FLUSH)(context);
    made = chain("switching", device, window, &SWITCHING, &UNRATED);
    describe("switching", made);
    pump("switching");
    before();
    after("switching.resize", SLOT(RESIZE, made, SWAP_CHAIN3_RESIZE_BUFFERS)(made, 1, 96, 32, 0x1C, 2));
    done();
    describe("switching.resize", made);
    put_value("chain.release", SLOT(COUNT, made, RELEASE)(made));
    done();
    listening = 0;
}

void entry(void) {
    static WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11swap: start\r\n");
    open_device();
    SLOT(QUERY, device, QUERY_INTERFACE)(device, &IID_DXGI_DEVICE, &dxgi);
    SLOT(GET, dxgi, DXGI_DEVICE3_GET_ADAPTER)(dxgi, &adapter);
    SLOT(GET_BY, adapter, FACTORY2_GET_PARENT)(adapter, &IID_DXGI_FACTORY2, &factory);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "swap";
    RegisterClassA(&wc);
    window = make_window("swap", 0x00CA0000u, 206, 109);
    line("window", window != NULL);
    pump("window");
    faces();
    pitches();
    depths();
    scissors();
    swap();
    put("d3d11swap: end\r\n");
    ExitProcess(42);
}
