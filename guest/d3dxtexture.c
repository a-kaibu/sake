/*
 * D3DXCheckTextureRequirements・D3DXCreateTexture (d3dx9_35.dll) が装置に何を聞き、大きさ・段・形式をどう直すか。
 *
 * 能力と対応する形式を好きに答える自作の装置と IDirect3D9 を渡し、呼ばれた方法と引数、直した値を書く。
 */
#include "out.h"
#include "guard.h"

typedef long HRESULT;
typedef unsigned char BYTE;

IMPORT HRESULT WINAPI D3DXCheckTextureRequirements(void *device, DWORD *width, DWORD *height, DWORD *mips, DWORD usage, DWORD *format, DWORD pool);
IMPORT HRESULT WINAPI D3DXCreateTexture(void *device, DWORD width, DWORD height, DWORD mips, DWORD usage, DWORD format, DWORD pool, void **texture);

enum { CAPS_WORDS = 76, TEXTURE_CAPS = 15, MAX_WIDTH = 22, MAX_HEIGHT = 23, MAX_VOLUME = 24, MAX_ASPECT = 26, DEVICE_TYPE = 0, VS_VERSION = 49, PS_VERSION = 51 };

static DWORD caps[CAPS_WORDS];
static DWORD logging = 1;
/* CheckDeviceFormat が受ける形式 (空ならどれも受ける)。 */
static DWORD restricted;
/* 測る形式の並び (D3DX が聞く順)。 */
static const DWORD FORMATS[] = {20, 21, 22, 23, 24, 40, 41, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 50, 51, 52, 81, 60, 61, 62, 63, 64, 67,
    110, 117, 0x59565955u, 0x47424752u, 0x32595559u, 0x42475247u, 0x31545844u, 0x32545844u, 0x33545844u, 0x34545844u, 0x35545844u, 70, 82, 71, 73,
    75, 80, 77, 79, 83, 111, 112, 113, 114, 115, 116, 0x36314c41u, 0x36315220u};
#define FORMAT_COUNT (sizeof FORMATS / sizeof FORMATS[0])
static BYTE refused[FORMAT_COUNT];

static DWORD index_of(DWORD format) {
    DWORD i;
    for (i = 0; i < FORMAT_COUNT; i++) {
        if (FORMATS[i] == format) {
            return i;
        }
    }
    return FORMAT_COUNT;
}

static void values(const char *name, const DWORD *list, DWORD count) {
    DWORD i;
    if (!logging) {
        return;
    }
    put(name);
    for (i = 0; i < count; i++) {
        put(" ");
        put_hex(list[i]);
    }
    put("\r\n");
}

static void *d3d_table[17];
static void **d3d[1] = {d3d_table};
static void *table[119];
static void **device[1] = {table};

static DWORD extended;
static HRESULT refusal, caps_refusal, direct3d_refusal, mode_refusal;

static HRESULT WINAPI query(void *self, const void *iid, void **found) {
    values("query", (const DWORD *)iid, 4);
    *found = extended ? self : NULL;
    return extended ? 0 : (HRESULT)0x80004002;
}

static DWORD WINAPI add_ref(void *self) {
    values(self == (void *)d3d ? "d3d.addref" : "addref", NULL, 0);
    return 2;
}

static DWORD WINAPI release(void *self) {
    values(self == (void *)d3d ? "d3d.release" : "release", NULL, 0);
    return 1;
}

static HRESULT WINAPI get_direct3d(void *self, void **to) {
    (void)self;
    values("GetDirect3D", NULL, 0);
    if (direct3d_refusal) {
        return direct3d_refusal;
    }
    *to = d3d;
    return 0;
}

static HRESULT WINAPI get_caps(void *self, DWORD *to) {
    DWORD i;
    (void)self;
    values("GetDeviceCaps", NULL, 0);
    if (caps_refusal) {
        return caps_refusal;
    }
    for (i = 0; i < CAPS_WORDS; i++) {
        to[i] = caps[i];
    }
    return 0;
}

static HRESULT WINAPI get_display_mode(void *self, DWORD chain, DWORD *mode) {
    (void)self;
    values("GetDisplayMode", &chain, 1);
    if (mode_refusal) {
        return mode_refusal;
    }
    mode[0] = 640;
    mode[1] = 480;
    mode[2] = 60;
    mode[3] = 22;
    return 0;
}

static HRESULT WINAPI get_creation_parameters(void *self, DWORD *to) {
    (void)self;
    values("GetCreationParameters", NULL, 0);
    to[0] = 0;
    to[1] = 1;
    to[2] = 0;
    to[3] = 0x20;
    return 0;
}

static HRESULT WINAPI check_format(void *self, DWORD adapter, DWORD type, DWORD display, DWORD usage, DWORD resource, DWORD format) {
    DWORD i, list[6];
    (void)self;
    list[0] = adapter;
    list[1] = type;
    list[2] = display;
    list[3] = usage;
    list[4] = resource;
    list[5] = format;
    values("CheckDeviceFormat", list, 6);
    if (!restricted) {
        return 0;
    }
    i = index_of(format);
    return i < FORMAT_COUNT && !refused[i] ? 0 : (HRESULT)0x8876086A;
}

static HRESULT WINAPI get_adapter_mode(void *self, DWORD adapter, DWORD *mode) {
    (void)self;
    values("GetAdapterDisplayMode", &adapter, 1);
    mode[0] = 640;
    mode[1] = 480;
    mode[2] = 60;
    mode[3] = 22;
    return 0;
}

static HRESULT WINAPI create_texture(void *self, DWORD width, DWORD height, DWORD mips, DWORD usage, DWORD format, DWORD pool, void **texture, void *shared) {
    DWORD list[7];
    (void)self;
    list[0] = width;
    list[1] = height;
    list[2] = mips;
    list[3] = usage;
    list[4] = format;
    list[5] = pool;
    list[6] = shared != NULL;
    values("CreateTexture", list, 7);
    if (refusal) {
        return refusal;
    }
    *texture = (void *)0x1234;
    return 0;
}

static void check(DWORD width, DWORD height, DWORD mips, DWORD usage, DWORD format, DWORD pool) {
    DWORD list[6], w = width, h = height, m = mips, f = format;
    HRESULT hr;
    list[0] = width;
    list[1] = height;
    list[2] = mips;
    list[3] = usage;
    list[4] = format;
    list[5] = pool;
    put("check");
    logging = 1;
    values("", list, 6);
    hr = D3DXCheckTextureRequirements(device, &w, &h, &m, usage, &f, pool);
    list[0] = (DWORD)hr;
    list[1] = w;
    list[2] = h;
    list[3] = m;
    list[4] = f;
    values("=", list, 5);
}

static void make(DWORD width, DWORD height, DWORD mips, DWORD usage, DWORD format, DWORD pool) {
    DWORD list[6];
    void *texture = (void *)0xAAAAAAAAu;
    HRESULT hr;
    list[0] = width;
    list[1] = height;
    list[2] = mips;
    list[3] = usage;
    list[4] = format;
    list[5] = pool;
    put("create");
    values("", list, 6);
    hr = D3DXCreateTexture(device, width, height, mips, usage, format, pool, &texture);
    list[0] = (DWORD)hr;
    list[1] = (DWORD)texture;
    values("=", list, 2);
}

static void small(DWORD value) {
    char text[3];
    const char *digits = "0123456789";
    text[0] = digits[value / 10 % 10];
    text[1] = digits[value % 10];
    text[2] = 0;
    put(text);
}

/* 頼んだ形式を装置が受けないときに、何を順に選ぶか (選んだものも受けないことにして繰り返す)。番号は FORMATS の位置。 */
static void ranking(DWORD usage) {
    DWORD f, i;
    restricted = 1;
    for (f = 0; f < FORMAT_COUNT; f++) {
        put("rank ");
        small(f);
        put(":");
        for (i = 0; i < FORMAT_COUNT; i++) {
            refused[i] = 0;
        }
        refused[f] = 1;
        for (;;) {
            DWORD w = 16, h = 16, m = 1, format = FORMATS[f], chosen;
            HRESULT hr = D3DXCheckTextureRequirements(device, &w, &h, &m, usage, &format, 0);
            if (hr != 0) {
                put(" !");
                put_hex((DWORD)hr);
                break;
            }
            chosen = index_of(format);
            put(" ");
            small(chosen);
            if (chosen >= FORMAT_COUNT || refused[chosen]) {
                break;
            }
            refused[chosen] = 1;
        }
        put("\r\n");
    }
    restricted = 0;
}

static const DWORD SIZES[][2] = {{0, 0}, {1, 1}, {3, 5}, {5, 3}, {33, 17}, {100, 100}, {1000, 3}, {3, 1000}, {5000, 100}, {0xFFFFFFFFu, 100},
    {100, 0xFFFFFFFFu}, {0, 100}, {100, 0}, {0xFFFFFFFEu, 100}, {0xFFFFFFFDu, 100}, {4096, 4096}};
static const DWORD CAPS[] = {0x4000, 0x4002, 0x4102, 0x4020, 0x4022, 0, 0x0002, 0x14000, 0x14002};
static const DWORD KINDS[] = {21, 0x31545844u, 0x35545844u, 28, 0x32595559u};
static const DWORD LEVELS[] = {0, 1, 3, 20};

static void sizes(void) {
    DWORD c, k, s, m;
    for (c = 0; c < sizeof CAPS / sizeof CAPS[0]; c++) {
        for (k = 0; k < sizeof KINDS / sizeof KINDS[0]; k++) {
            put("sizes ");
            put_hex(CAPS[c]);
            put(" ");
            put_hex(KINDS[k]);
            put("\r\n");
            caps[TEXTURE_CAPS] = CAPS[c];
            for (s = 0; s < sizeof SIZES / sizeof SIZES[0]; s++) {
                for (m = 0; m < sizeof LEVELS / sizeof LEVELS[0]; m++) {
                    DWORD w = SIZES[s][0], h = SIZES[s][1], levels = LEVELS[m], format = KINDS[k];
                    HRESULT hr = D3DXCheckTextureRequirements(device, &w, &h, &levels, 0, &format, 0);
                    if (hr != 0) {
                        put("!");
                        put_hex((DWORD)hr);
                    }
                    put_hex(w);
                    put(" ");
                    put_hex(h);
                    put(" ");
                    put_hex(levels);
                    if (format != KINDS[k]) {
                        put(" f ");
                        put_hex(format);
                    }
                    put(m == 3 ? "\r\n" : ",");
                }
            }
        }
    }
    caps[TEXTURE_CAPS] = 0x4000;
}

static void limits(void) {
    DWORD aspect, w, h, m;
    caps[MAX_WIDTH] = 4096;
    caps[MAX_HEIGHT] = 1024;
    for (aspect = 0; aspect < 3; aspect++) {
        caps[MAX_ASPECT] = aspect == 0 ? 0 : aspect == 1 ? 4 : 3;
        caps[TEXTURE_CAPS] = aspect == 2 ? 0x4002 : 0x4000;
        for (w = 1; w <= 8192; w *= 8) {
            for (h = 1; h <= 8192; h *= 8) {
                DWORD x = w, y = h, format = 21;
                m = 0;
                D3DXCheckTextureRequirements(device, &x, &y, &m, 0, &format, 0);
                put("limit ");
                put_hex(w);
                put(" ");
                put_hex(h);
                put(" ");
                put_hex(x);
                put(" ");
                put_hex(y);
                put(" ");
                put_hex(m);
                put("\r\n");
            }
        }
    }
    caps[MAX_HEIGHT] = 4096;
    caps[MAX_ASPECT] = 8192;
    caps[TEXTURE_CAPS] = 0x4000;
}

/* 使い方と置き場の組が通るかと、装置に聞いた使い方。 */
static void pools(void) {
    static const DWORD USAGES[] = {0, 1, 2, 8, 0x200, 0x400, 0x401, 0x201, 0x10000};
    DWORD u, pool;
    for (u = 0; u < sizeof USAGES / sizeof USAGES[0]; u++) {
        for (pool = 0; pool < 5; pool++) {
            DWORD w = 33, h = 17, m = 0, format = 21;
            HRESULT hr;
            logging = 1;
            caps[TEXTURE_CAPS] = 0x4002;
            put("pool ");
            put_hex(USAGES[u]);
            put(" ");
            put_hex(pool);
            put("\r\n");
            logging = pool == 0;
            hr = D3DXCheckTextureRequirements(device, &w, &h, &m, USAGES[u], &format, pool);
            logging = 1;
            {
                DWORD list[5];
                list[0] = (DWORD)hr;
                list[1] = w;
                list[2] = h;
                list[3] = m;
                list[4] = format;
                values("=", list, 5);
            }
        }
    }
    caps[TEXTURE_CAPS] = 0x4000;
}

static void tried(const char *name, void (*body)(void)) {
    if (escapes(body)) {
        put(name);
        line(".raised", raised);
    }
}

static void null_out(void) {
    line("null.out", (DWORD)D3DXCreateTexture(device, 4, 4, 1, 0, 21, 0, NULL));
}

/* 特別な形式の値、段を自動で作る使い方、Ex の装置、装置が作るのに失敗したときと、NULL の引数。 */
static void extras(void) {
    static const DWORD SPECIALS[] = {0, 0xFFFFFFFFu, 0xFFFFFFFEu, 0xFFFFFFFDu, 999, 0x10000};
    static const DWORD COUNTS[] = {0, 1, 3, 20, 0xFFFFFFFFu, 0xFFFFFFFDu};
    DWORD i, w, m;
    logging = 0;
    put("specials:\r\n");
    for (i = 0; i < sizeof SPECIALS / sizeof SPECIALS[0]; i++) {
        DWORD format = SPECIALS[i], h = 16, list[3];
        HRESULT hr;
        w = 16;
        m = 1;
        hr = D3DXCheckTextureRequirements(device, &w, &h, &m, 0, &format, 0);
        list[0] = SPECIALS[i];
        list[1] = (DWORD)hr;
        list[2] = format;
        logging = 1;
        values("special", list, 3);
        logging = 0;
    }
    for (i = 0; i < sizeof COUNTS / sizeof COUNTS[0]; i++) {
        DWORD format = 21, h = 17, list[2];
        w = 33;
        m = COUNTS[i];
        D3DXCheckTextureRequirements(device, &w, &h, &m, 0x400, &format, 0);
        list[0] = COUNTS[i];
        list[1] = m;
        logging = 1;
        values("autogen", list, 2);
        logging = 0;
    }
    w = 33;
    m = 0;
    line("no.height", (DWORD)D3DXCheckTextureRequirements(device, &w, NULL, &m, 0, NULL, 0));
    line("no.height.width", w);
    line("no.height.mips", m);
    w = 33;
    line("no.width", (DWORD)D3DXCheckTextureRequirements(device, NULL, &w, NULL, 0, NULL, 0));
    line("no.width.height", w);
    logging = 1;
    extended = 1;
    check(33, 17, 1, 0, 21, 1);
    make(33, 17, 1, 0, 21, 1);
    make(33, 17, 1, 0, 21, 0);
    extended = 0;
    refusal = (HRESULT)0x8007000E;
    make(33, 17, 1, 0, 21, 0);
    refusal = 0;
    make(33, 17, 1, 8, 21, 0);
    make(33, 17, 1, 0x400, 21, 0);
    make(33, 17, 3, 0, 21, 3);
    tried("null.out", null_out);
}

/* 表に無い形式を頼み、装置が限られた形式だけを受けるときの選び方。 */
static void unknown_ranking(DWORD requested) {
    DWORD i;
    restricted = 1;
    logging = 0;
    for (i = 0; i < FORMAT_COUNT; i++) {
        refused[i] = 0;
    }
    put("unknown ");
    put_hex(requested);
    put(":");
    for (;;) {
        DWORD w = 16, h = 16, m = 1, format = requested, chosen;
        HRESULT hr = D3DXCheckTextureRequirements(device, &w, &h, &m, 0, &format, 0);
        if (hr != 0) {
            put(" !");
            put_hex((DWORD)hr);
            break;
        }
        chosen = index_of(format);
        put(" ");
        small(chosen);
        if (chosen >= FORMAT_COUNT || refused[chosen]) {
            break;
        }
        refused[chosen] = 1;
    }
    put("\r\n");
    restricted = 0;
}

/* 置き場が scratch のとき、装置に何を聞き何を直すか。 */
static void scratch(void) {
    static const DWORD GIVEN[][5] = {{5000, 3, 0, 0, 21}, {33, 17, 0, 0, 0x31545844u}, {33, 17, 0, 0, 0}, {33, 17, 0, 0, 999}, {0, 0, 0, 0, 21},
        {0xFFFFFFFFu, 100, 3, 0, 21}, {0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu, 0, 0xFFFFFFFFu}, {0xFFFFFFFEu, 100, 1, 0, 21}, {33, 17, 0, 0x400, 21},
        {33, 17, 20, 1, 20}};
    DWORD i;
    logging = 1;
    for (i = 0; i < sizeof GIVEN / sizeof GIVEN[0]; i++) {
        check(GIVEN[i][0], GIVEN[i][1], GIVEN[i][2], GIVEN[i][3], GIVEN[i][4], 3);
    }
    make(33, 17, 0, 0, 0, 3);
}

static void failures(void) {
    logging = 1;
    check(33, 17, 0, 0, 21, 4);
    check(33, 17, 0, 8, 21, 1);
    caps_refusal = (HRESULT)0x80004005;
    check(33, 17, 0, 0, 21, 0);
    make(33, 17, 1, 0, 21, 0);
    caps_refusal = 0;
    direct3d_refusal = (HRESULT)0x80004005;
    check(33, 17, 0, 0, 21, 0);
    direct3d_refusal = 0;
    mode_refusal = (HRESULT)0x80004005;
    check(33, 17, 0, 0, 21, 0);
    mode_refusal = 0;
}

/* 形式ごとの大きさの直し方、段の無い装置の条件つきの 2 の冪、CheckDeviceFormat に渡すアダプターと種類。 */
static void last(void) {
    DWORD i, w, h, m, format;
    logging = 0;
    for (i = 0; i < FORMAT_COUNT; i++) {
        DWORD list[7];
        w = 33;
        h = 17;
        m = 0;
        format = FORMATS[i];
        D3DXCheckTextureRequirements(device, &w, &h, &m, 0, &format, 3);
        list[0] = FORMATS[i];
        list[1] = w;
        list[2] = h;
        list[3] = m;
        w = 1;
        h = 1;
        m = 1;
        D3DXCheckTextureRequirements(device, &w, &h, &m, 0, &format, 0);
        list[4] = w;
        list[5] = h;
        list[6] = format;
        logging = 1;
        values("block", list, 7);
        logging = 0;
    }
    logging = 1;
    caps[TEXTURE_CAPS] = 0x102;
    check(33, 17, 0, 0, 21, 0);
    check(33, 17, 1, 0, 21, 0);
    check(33, 17, 3, 0, 21, 0);
    caps[TEXTURE_CAPS] = 0x4000;
    caps[DEVICE_TYPE] = 2;
    caps[1] = 3;
    check(33, 17, 1, 0, 21, 0);
    caps[DEVICE_TYPE] = 1;
    caps[1] = 0;
}

/* 頼んだ形式を装置が受けないときに聞く順と、選んだ形式での大きさの直し方。 */
static void refusals(void) {
    DWORD i;
    for (i = 0; i < FORMAT_COUNT; i++) {
        refused[i] = 0;
    }
    restricted = 1;
    logging = 1;
    refused[index_of(21)] = 1;
    check(33, 17, 1, 0, 21, 0);
    refused[index_of(21)] = 0;
    refused[index_of(0x31545844u)] = 1;
    check(33, 17, 0, 0, 0x31545844u, 0);
    refused[index_of(0x31545844u)] = 0;
    for (i = 0; i < FORMAT_COUNT; i++) {
        refused[i] = FORMATS[i] != 0x31545844u;
    }
    check(33, 17, 0, 0, 21, 0);
    check(33, 17, 1, 0, 999, 0);
    restricted = 0;
}

static void null_device(void) {
    DWORD w = 1, h = 1, m = 1, f = 21;
    line("null.check", (DWORD)D3DXCheckTextureRequirements(NULL, &w, &h, &m, 0, &f, 0));
}

void entry(void) {
    DWORD w = 33, h = 17;
    table[0] = (void *)query;
    table[1] = (void *)add_ref;
    table[2] = (void *)release;
    table[6] = (void *)get_direct3d;
    table[7] = (void *)get_caps;
    table[8] = (void *)get_display_mode;
    table[9] = (void *)get_creation_parameters;
    table[23] = (void *)create_texture;
    d3d_table[0] = (void *)query;
    d3d_table[1] = (void *)add_ref;
    d3d_table[2] = (void *)release;
    d3d_table[8] = (void *)get_adapter_mode;
    d3d_table[10] = (void *)check_format;
    caps[DEVICE_TYPE] = 1;
    caps[TEXTURE_CAPS] = 0x4000;
    caps[MAX_WIDTH] = 4096;
    caps[MAX_HEIGHT] = 4096;
    caps[MAX_VOLUME] = 512;
    caps[MAX_ASPECT] = 8192;
    caps[VS_VERSION] = 0xFFFE0300u;
    caps[PS_VERSION] = 0xFFFF0300u;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3dxtexture: start\r\n");
    check(33, 17, 1, 0, 21, 0);
    check(0, 0, 0, 0, 0, 0);
    check(0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu, 0, 0xFFFFFFFFu, 1);
    check(8192, 1, 0, 0, 20, 2);
    make(33, 17, 0, 0, 0, 1);
    make(0xFFFFFFFEu, 100, 3, 0x200, 22, 0);
    logging = 0;
    put("sizes.only:\r\n");
    line("sizes", (DWORD)D3DXCheckTextureRequirements(device, &w, &h, NULL, 0, NULL, 0));
    logging = 1;
    values("", &w, 1);
    values("", &h, 1);
    tried("null", null_device);
    logging = 0;
    ranking(0);
    sizes();
    limits();
    pools();
    extras();
    unknown_ranking(0);
    unknown_ranking(999);
    unknown_ranking(0xFFFFFFFDu);
    scratch();
    failures();
    last();
    refusals();
    put("d3dxtexture: end\r\n");
    ExitProcess(42);
}
