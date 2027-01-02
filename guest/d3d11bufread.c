/*
 * 画素の段で読むバッファ (型のある・構造の・生の) と、その大きさの問い (bufinfo)。装置は「Microsoft Basic Render Driver」。
*/
#include "d3d11paint.h"
#include "d3d11bufread_shaders.h"

typedef struct {
    const char *name;
    const DWORD *code;
    DWORD size;
} PIXEL;

static const PIXEL PIXELS[] = {
    {"typed_", TYPED_CODE, sizeof TYPED_CODE},
    {"swizzled_", SWIZZLED_CODE, sizeof SWIZZLED_CODE},
    {"whole_", WHOLE_CODE, sizeof WHOLE_CODE},
    {"signed_", SIGNED_CODE, sizeof SIGNED_CODE},
    {"pair_", PAIR_CODE, sizeof PAIR_CODE},
    {"raw_", RAW_CODE, sizeof RAW_CODE},
    {"byte_", BYTE_CODE, sizeof BYTE_CODE},
    {"count_", COUNT_CODE, sizeof COUNT_CODE},
    {"signedcount_", SIGNEDCOUNT_CODE, sizeof SIGNEDCOUNT_CODE},
};

static void *filled(DWORD size, DWORD misc, DWORD stride, const void *words) {
    DWORD desc[6] = {size, USAGE_DEFAULT, BIND_SRV, 0, misc, stride};
    INITIAL data = {words, 0, 0};
    void *made = NULL;
    must("buffer", DEV(MAKE_DATA, DEVICE3_CREATE_BUFFER)(device, desc, &data, &made));
    return made;
}

/* 形、次元 (1 はバッファ、11 は旗のあるバッファ)、最初、数、旗。 */
static void *seen(void *resource, DWORD format, DWORD dimension, DWORD first, DWORD many, DWORD flags) {
    DWORD desc[6] = {format, dimension, first, many, flags, 0};
    void *view = NULL;
    must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, resource, desc, &view));
    return view;
}

void entry(void) {
    /* 型のある読みの形 (小数・符号の無い整数・符号のある整数) と、見せる最初と数。 */
    static const DWORD FORMATS[][3] = {{2, 3, 4}, {28, 42, 59}, {10, 30, 14}, {41, 62, 43}, {24, 57, 38}, {26, 7, 64}, {87, 36, 32}, {34, 12, 18}, {61, 25, 52}, {6, 17, 8}, {11, 50, 43}, {13, 42, 43}, {16, 42, 43}, {31, 42, 43}, {35, 42, 43}, {37, 42, 43}, {49, 42, 43}, {51, 42, 43}, {54, 42, 43}, {56, 42, 43}, {58, 42, 43}, {63, 42, 43}};
    static const DWORD SHOWN[][2] = {{0, 64}, {5, 20}};
    static DWORD words[1024];
    TARGET into;
    void *data, *pairs, *bytes, *views[5], *none[5] = {NULL, NULL, NULL, NULL, NULL};
    DWORD at, format, shown;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    for (at = 0; at < MANY(words); at++) {
        words[at] = next() ^ (next() << 16);
    }
    data = filled(sizeof words, 0, 0, words);
    pairs = filled(40 * 12, 0x40, 12, words);
    bytes = filled(256, 0x20, 0, words);
    into = target(8, 8, FLOATS);
    for (shown = 0; shown < 3; shown++) {
        put_value("shown", shown);
        done();
        for (format = 0; format < MANY(FORMATS); format++) {
            if (shown < 2) {
                DWORD first = SHOWN[shown][0], many = SHOWN[shown][1];
                views[0] = seen(data, FORMATS[format][0], 1, first, many, 0);
                views[1] = seen(data, FORMATS[format][1], 1, first, many, 0);
                views[2] = seen(pairs, 0, 1, first / 2, many / 2, 0);
                views[3] = seen(bytes, 39, 11, first ? 8 : 0, many - 4, 1);
                views[4] = seen(data, FORMATS[format][2], 1, first, many, 0);
                CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 5, views);
            } else {
                CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 5, none);
            }
            put_value("format", format);
            done();
            for (at = 0; at < MANY(PIXELS); at++) {
                use(shader(PIXELS[at].code, PIXELS[at].size));
                clear(&into, 9, 9, 9, 9);
                whole(0.5f, -0.31f, -0.17f, 1.29f, 1.43f, 0, 0);
                show(PIXELS[at].name, &into, 0);
            }
        }
    }
    ExitProcess(42);
}
