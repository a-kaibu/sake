/*
 * D3D10CreateDeviceAndSwapChain・D3D10CreateDeviceAndSwapChain1 で装置と鎖をまとめて作る答え。
 *
 * - 省ける出力・鎖の説明・ドライバの種類・版・旗・能力の段の組の、答え・最後のエラー・出力先・参照の数。
 * - 作った鎖の説明と裏の面、鎖の GetDevice と GetParent。
 */
#include "user.h"
#include "d3d11.h"

IMPORT DWORD WINAPI D3D10CreateDeviceAndSwapChain(void *adapter, DWORD type, HANDLE software, DWORD flags, DWORD sdk, const DWORD *desc, void **chain, void **device);
IMPORT DWORD WINAPI D3D10CreateDeviceAndSwapChain1(void *adapter, DWORD type, HANDLE software, DWORD flags, DWORD level, DWORD sdk, const DWORD *desc, void **chain, void **device);

typedef DWORD(WINAPI *GET_BY)(void *object, const IID *iid, void **out);
typedef DWORD(WINAPI *BUFFER_BY)(void *chain, DWORD index, const IID *iid, void **out);
typedef DWORD(WINAPI *LEVEL_OF)(void *object);

static const IID IID_TEXTURE2D = {0x6f15aaf2, 0xd208, 0x4e89, {0x9a, 0xb4, 0x48, 0x95, 0x35, 0xd3, 0x4f, 0x9c}};
static const IID IID_FACTORY = {0x7b7166ec, 0x21c7, 0x44ae, {0xb2, 0x1a, 0xc9, 0xae, 0x32, 0x1a, 0xe3, 0x69}};
static const IID TEXTURE10 = {0x9b7e4c04, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}};
static const IID DEVICE10 = {0x9b7e4c0f, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}};
static const IID DEVICE10_1 = {0x9b7e4c8f, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}};
static const IID DEVICE11 = {0xdb6f6ddb, 0xac77, 0x4e88, {0x82, 0x53, 0x81, 0x9d, 0xf9, 0xbb, 0xf1, 0x40}};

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


static void say_chain(void *chain, void *made) {
    static const IID *const IIDS[] = {&DEVICE10, &DEVICE10_1, &DEVICE11};
    DWORD i;
    void *parent = NULL, *texture = NULL;
    put_value("chain.count", refs(chain));
    say_desc(chain);
    say_buffer(chain);
    put_value("buffer10", SLOT(BUFFER_BY, chain, SWAP_CHAIN3_GET_BUFFER)(chain, 0, &TEXTURE10, &texture));
    if (texture != NULL) {
        SLOT(COUNT, texture, RELEASE)(texture);
    }
    for (i = 0; i < 3; i++) {
        void *got = NULL;
        put_value("getdevice", SLOT(GET_BY, chain, 7)(chain, IIDS[i], &got));
        put_value("same", got == made);
        if (got != NULL) {
            SLOT(COUNT, got, RELEASE)(got);
        }
    }
    put_value("parent", SLOT(GET_BY, chain, FACTORY2_GET_PARENT)(chain, &IID_FACTORY, &parent));
    if (parent != NULL) {
        put_value("parent.count", refs(parent));
        SLOT(COUNT, parent, RELEASE)(parent);
    }
}

/* wants: 1 は鎖の出力先、2 は装置の出力先。level が 0 なら 10.0 の関数を呼ぶ。 */
static void together(const char *name, DWORD type, DWORD flags, DWORD level, DWORD sdk, const DWORD *desc, DWORD wants) {
    void *chain = (void *)0x11, *made = (void *)0x11;
    void **at_chain = wants & 1 ? &chain : NULL, **at_made = wants & 2 ? &made : NULL;
    DWORD answer;
    SetLastError(1234u);
    answer = level == 0 ? D3D10CreateDeviceAndSwapChain(NULL, type, NULL, flags, sdk, desc, at_chain, at_made) : D3D10CreateDeviceAndSwapChain1(NULL, type, NULL, flags, level, sdk, desc, at_chain, at_made);
    say(name, answer);
    put_value("level", level);
    put_value("chain", chain == (void *)0x11 ? 0x11 : chain != NULL);
    put_value("device", made == (void *)0x11 ? 0x11 : made != NULL);
    if (answer == 0) {
        if (chain != NULL && chain != (void *)0x11) {
            say_chain(chain, made);
        }
        if (made != NULL && made != (void *)0x11) {
            put_value("featurelevel", SLOT(LEVEL_OF, made, 100)(made));
            put_value("device.count", refs(made));
        }
        if (chain != NULL && chain != (void *)0x11) {
            put_value("release", SLOT(COUNT, chain, RELEASE)(chain));
        }
        if (made != NULL && made != (void *)0x11) {
            put_value("device.release", SLOT(COUNT, made, RELEASE)(made));
        }
    }
    done();
}

static void all(DWORD level, DWORD sdk) {
    DWORD words[WORDS];
    describe_words(words);
    together("all", 5, 0, level, sdk, words, 3);
    together("nodesc.nochain", 5, 0, level, sdk, NULL, 2);
    together("nodesc", 5, 0, level, sdk, NULL, 3);
    together("desc.nochain", 5, 0, level, sdk, words, 2);
    together("chain.only", 5, 0, level, sdk, words, 1);
    together("nothing", 5, 0, level, sdk, NULL, 0);
    together("desc.nothing", 5, 0, level, sdk, words, 0);
    together("badsdk", 5, 0, level, sdk + 1, words, 3);
    together("software", 3, 0, level, sdk, words, 3);
    together("type4", 4, 0, level, sdk, words, 3);
    together("flags1", 5, 1, level, sdk, words, 3);
    words[FORMAT] = 0;
    together("bad.format", 5, 0, level, sdk, words, 3);
    together("badformat.chain.only", 5, 0, level, sdk, words, 1);
    together("badformat.nochain", 5, 0, level, sdk, words, 2);
    describe_words(words);
    words[WINDOW] = 0;
    together("bad.window", 5, 0, level, sdk, words, 3);
    describe_words(words);
    words[BUFFERS] = 0;
    together("bad.buffers", 5, 0, level, sdk, words, 3);
    describe_words(words);
    words[USAGE] = 0;
    together("usage0", 5, 0, level, sdk, words, 3);
    describe_words(words);
    words[SAMPLES] = 4;
    together("samples4", 5, 0, level, sdk, words, 3);
    describe_words(words);
    words[WIDTH] = 0;
    words[HEIGHT] = 0;
    together("zerosize", 5, 0, level, sdk, words, 3);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    WNDCLASSA wc = {0, DefWindowProcA, 0, 0, NULL, NULL, NULL, NULL, NULL, "chain10"};
    wc.instance = GetModuleHandleA(NULL);
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "chain10", "w", 0x00CF0000, 0, 0, 200, 120, NULL, NULL, GetModuleHandleA(NULL), NULL);
    all(0, 29);
    all(0xa000, 32);
    all(0xa100, 32);
    together("level.odd", 5, 0, 0xb000, 32, NULL, 3);
    ExitProcess(42);
}
