/*
 * 標本の多い面を一つの標本へまとめる方法 (ResolveSubresource)。
 *
 * 塗りつぶした面を、まとめられる全ての形で 4 標本からまとめる。形の組・番・寸法の合わない呼び出しが何をするかも測る。
 */
#include "d3d11.h"

typedef void(WINAPI *RESOLVE)(void *context, void *to, DWORD to_sub, void *from, DWORD from_sub, DWORD format);
typedef void(WINAPI *COPY_ALL)(void *context, void *to, void *from);
typedef void(WINAPI *CLEAR_RECTS)(void *context, void *view, const DWORD *color, const LONG *rects, DWORD count);
typedef DWORD(WINAPI *MAP)(void *context, void *resource, DWORD sub, DWORD kind, DWORD flags, MAPPED *out);
typedef void(WINAPI *UNMAP)(void *context, void *resource, DWORD sub);
typedef void(WINAPI *CLEAR)(void *context, void *view, const DWORD *color);
typedef DWORD(WINAPI *SUPPORT)(void *device, DWORD format, DWORD *support);
typedef DWORD(WINAPI *QUALITY)(void *device, DWORD format, DWORD samples, DWORD *levels);

#define CTX(type, slot) SLOT(type, context, slot)

static const DWORD COLORS[][4] = {
    {0x3F000000, 0x3E99999A, 0, 0x3E800000}, {0xBF800000, 0x40200000, 0xBF000000, 0x40000000}, {0x7FC00000, 0x7F800000, 0xFF800000, 0x80000000}, {0x3B008081, 0x477FF000, 0x3F7F7FFF, 0x3F800000},
};

static void *plane(DWORD width, DWORD height, DWORD slices, DWORD format, DWORD samples, DWORD usage, DWORD bind, DWORD cpu, BOOL noisy) {
    static DWORD noise[256];
    const DWORD desc[] = {width, height, 1, slices, format, samples, 0, usage, bind, cpu, 0};
    INITIAL data[4];
    void *made = NULL;
    DWORD i;
    for (i = 0; i < 256; i++) {
        noise[i] = 0x5A5A5A5A;
    }
    for (i = 0; i < 4; i++) {
        data[i].memory = noise;
        data[i].pitch = 64;
        data[i].slice = 256;
    }
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, desc, noisy ? data : NULL, &made);
    return made;
}

static void drop(void *object) {
    if (object != NULL) {
        SLOT(COUNT, object, RELEASE)(object);
    }
}

/* 4 標本の面を `color` で塗る。 */
static void *painted(DWORD width, DWORD height, DWORD slices, DWORD format, DWORD seen, const DWORD *color) {
    const DWORD desc[4] = {seen, slices > 1 ? 7 : 6, 0, slices};
    void *made = plane(width, height, slices, format, 4, USAGE_DEFAULT, BIND_RTV | BIND_SRV, 0, FALSE), *view = NULL;
    if (made == NULL) {
        return NULL;
    }
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, made, desc, &view);
    if (view != NULL) {
        CTX(CLEAR, CONTEXT2_CLEAR_RENDER_TARGET_VIEW)(context, view, color);
        drop(view);
    }
    return made;
}

/* 番ごとに、最初の二行の先頭の語を書く。 */
static void show(void *resource, DWORD width, DWORD height, DWORD slices, DWORD format, DWORD words) {
    void *staging = plane(width, height, slices, format, 1, USAGE_STAGING, 0, CPU_READ, FALSE);
    DWORD sub;
    CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, staging, resource);
    for (sub = 0; sub < slices; sub++) {
        MAPPED got = {0};
        if (CTX(MAP, CONTEXT2_MAP)(context, staging, sub, 1, 0, &got) == 0) {
            put_words(got.data, words);
            CTX(UNMAP, CONTEXT2_UNMAP)(context, staging, sub);
        }
    }
    drop(staging);
}

static void formats(void) {
    DWORD format, i;
    for (format = 1; format < 100; format++) {
        DWORD support = 0, levels = 0;
        SLOT(SUPPORT, device, DEVICE3_CHECK_FORMAT_SUPPORT)(device, format, &support);
        SLOT(QUALITY, device, DEVICE3_CHECK_MULTISAMPLE_QUALITY_LEVELS)(device, format, 4, &levels);
        if (levels == 0 || (support & 0x4000) == 0) {
            continue;
        }
        put_value("format", format);
        put_value("resolve", support >> 18 & 1);
        done();
        if ((support >> 18 & 1) == 0) {
            continue;
        }
        for (i = 0; i < sizeof COLORS / sizeof COLORS[0]; i++) {
            void *many = painted(4, 2, 1, format, format, COLORS[i]), *one = plane(4, 2, 1, format, 1, USAGE_DEFAULT, BIND_SRV, 0, TRUE);
            CTX(RESOLVE, CONTEXT2_RESOLVE_SUBRESOURCE)(context, one, 0, many, 0, format);
            show(one, 4, 2, 1, format, 4);
            done();
            drop(one);
            drop(many);
        }
    }
}

/* 画素ごとに違う色で塗った、4 標本の面の全ての段と枚。 */
static void *graded(DWORD format, DWORD seen) {
    void *made = plane(4, 2, 2, format, 4, USAGE_DEFAULT, BIND_RTV | BIND_SRV, 0, FALSE);
    DWORD at;
    for (at = 0; at < 16; at++) {
        const DWORD desc[4] = {seen, 7, at >> 3, 1}, value = 0x3E000000 + at * 0x80000, color[4] = {value, value + 0x20000, value + 0x40000, 0x3F800000};
        const LONG rect[4] = {(LONG)(at & 3), (LONG)(at >> 2 & 1), (LONG)(at & 3) + 1, (LONG)(at >> 2 & 1) + 1};
        void *view = NULL;
        SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, made, desc, &view);
        CTX(CLEAR_RECTS, CONTEXT2_CLEAR_VIEW)(context, view, color, rect, 1);
        drop(view);
    }
    return made;
}

/* 全ての番の全ての行を書く。 */
static void show_all(void *resource, DWORD width, DWORD height, DWORD slices, DWORD format) {
    void *staging = plane(width, height, slices, format, 1, USAGE_STAGING, 0, CPU_READ, FALSE);
    DWORD at;
    CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, staging, resource);
    for (at = 0; at < slices * height; at++) {
        MAPPED got = {0};
        if (CTX(MAP, CONTEXT2_MAP)(context, staging, at / height, 1, 0, &got) == 0) {
            put_words((const DWORD *)got.data + at % height * (got.row / 4), width);
            CTX(UNMAP, CONTEXT2_UNMAP)(context, staging, at / height);
        }
    }
    drop(staging);
}

/* 型の無い形・番・寸法の合わない組。 */
static void pairs(void) {
    static const struct {
        const char *name;
        DWORD from, seen, to, format, width, height, to_sub, from_sub;
    } CASES[] = {
        {"typeless", 27, 28, 27, 28, 4, 2, 0, 0},      {"typeless.srgb", 27, 28, 27, 29, 4, 2, 0, 0},   {"typeless.to", 28, 28, 27, 28, 4, 2, 0, 0},   {"typeless.from", 27, 28, 28, 28, 4, 2, 0, 0},
        {"slices", 28, 28, 28, 28, 4, 2, 1, 0},        {"slices.from", 28, 28, 28, 28, 4, 2, 0, 1},     {"sub.to", 28, 28, 28, 28, 4, 2, 2, 0},        {"sub.from", 28, 28, 28, 28, 4, 2, 0, 2},
        {"other", 28, 28, 87, 28, 4, 2, 0, 0},         {"wrong", 28, 28, 28, 87, 4, 2, 0, 0},           {"typeless.format", 27, 28, 27, 27, 4, 2, 0, 0}, {"larger", 28, 28, 28, 28, 8, 4, 0, 0},
        {"smaller", 28, 28, 28, 28, 2, 2, 0, 0},       {"flat", 28, 28, 28, 28, 4, 1, 1, 1},            {"crossed", 28, 28, 28, 28, 2, 4, 0, 0},       {"srgb", 29, 29, 29, 29, 4, 2, 0, 0},
        {"srgb.unorm", 29, 29, 29, 28, 4, 2, 0, 0},    {"unorm.srgb", 28, 28, 29, 28, 4, 2, 0, 0},      {"unorm.as.srgb", 28, 28, 28, 29, 4, 2, 0, 0}, {"nothing", 28, 28, 28, 0, 4, 2, 0, 0},
        {"unorm.uint", 28, 28, 28, 30, 4, 2, 0, 0},    {"unorm.snorm", 28, 28, 28, 31, 4, 2, 0, 0},     {"typeless.uint", 27, 28, 27, 30, 4, 2, 0, 0}, {"typeless.snorm", 27, 28, 27, 31, 4, 2, 0, 0},
        {"to.snorm", 28, 28, 31, 28, 4, 2, 0, 0},      {"to.uint", 28, 28, 30, 28, 4, 2, 0, 0},         {"snorm.unorm", 31, 31, 31, 28, 4, 2, 0, 0},   {"uint", 30, 30, 30, 30, 4, 2, 0, 0},
        {"uint.unorm", 30, 30, 30, 28, 4, 2, 0, 0},    {"float.uint", 41, 41, 41, 42, 4, 2, 0, 0},      {"typeless.float", 39, 41, 39, 41, 4, 2, 0, 0}, {"typeless.sint", 39, 41, 39, 43, 4, 2, 0, 0},
        {"bgra", 87, 87, 87, 87, 4, 2, 0, 0},          {"bgra.typeless", 90, 87, 90, 91, 4, 2, 0, 0},   {"bgra.bgrx", 87, 87, 88, 87, 4, 2, 0, 0},     {"unknown", 28, 28, 28, 200, 4, 2, 0, 0},
    };
    DWORD i;
    for (i = 0; i < sizeof CASES / sizeof CASES[0]; i++) {
        void *many = graded(CASES[i].from, CASES[i].seen), *one = plane(CASES[i].width, CASES[i].height, 2, CASES[i].to, 1, USAGE_DEFAULT, BIND_SRV, 0, TRUE);
        CTX(RESOLVE, CONTEXT2_RESOLVE_SUBRESOURCE)(context, one, CASES[i].to_sub, many, CASES[i].from_sub, CASES[i].format);
        put(CASES[i].name);
        show_all(one, CASES[i].width, CASES[i].height, 2, CASES[i].to);
        put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
        done();
        drop(one);
        drop(many);
    }
}

/* 数でない値の、形の引数と両側の形の違う組。 */
static void readings(void) {
    static const DWORD CASES[][4] = {{10, 10, 10, 11}, {10, 10, 10, 13}, {11, 11, 11, 10}, {11, 11, 10, 11}, {10, 10, 11, 10}, {11, 11, 10, 10}, {10, 10, 11, 11}, {9, 10, 9, 10}, {9, 10, 9, 11}, {9, 11, 9, 10}, {9, 10, 11, 10}, {10, 10, 9, 11}, {54, 54, 54, 56}, {56, 56, 56, 54}, {53, 54, 53, 56}, {53, 54, 53, 54}};
    static const DWORD FLOATS[4] = {0x7FC02000, 0xFFC04000, 0x7F800000, 0x3F800000}, SHARES[4] = {0x3F7E8000, 0x3F7F8000, 0x3EFA0000, 0x3EFC0000};
    DWORD i;
    for (i = 0; i < sizeof CASES / sizeof CASES[0]; i++) {
        const DWORD *of = CASES[i];
        void *many = painted(4, 2, 1, of[0], of[1], of[1] == 10 || of[1] == 54 ? FLOATS : SHARES), *one = plane(4, 2, 1, of[2], 1, USAGE_DEFAULT, BIND_SRV, 0, TRUE);
        put_value("from", of[0]);
        put_value("seen", of[1]);
        put_value("to", of[2]);
        put_value("as", of[3]);
        CTX(RESOLVE, CONTEXT2_RESOLVE_SUBRESOURCE)(context, one, 0, many, 0, of[3]);
        show(one, 4, 2, 1, of[2], 2);
        done();
        drop(one);
        drop(many);
    }
}

/* 標本の多い写し先と、同じ資源どうし。 */
static void loops(void) {
    void *many = graded(28, 28), *other = painted(4, 2, 2, 28, 28, COLORS[1]), *one = plane(4, 2, 2, 28, 1, USAGE_DEFAULT, BIND_SRV, 0, TRUE);
    CTX(RESOLVE, CONTEXT2_RESOLVE_SUBRESOURCE)(context, other, 0, many, 0, 28);
    CTX(RESOLVE, CONTEXT2_RESOLVE_SUBRESOURCE)(context, one, 0, other, 0, 28);
    put("many.to");
    show_all(one, 4, 2, 2, 28);
    done();
    CTX(RESOLVE, CONTEXT2_RESOLVE_SUBRESOURCE)(context, one, 0, many, 0, 28);
    CTX(RESOLVE, CONTEXT2_RESOLVE_SUBRESOURCE)(context, one, 1, one, 0, 28);
    put("self");
    show_all(one, 4, 2, 2, 28);
    CTX(RESOLVE, CONTEXT2_RESOLVE_SUBRESOURCE)(context, one, 1, one, 1, 28);
    show_all(one, 4, 2, 2, 28);
    put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
    done();
}

/* 使い方の違う写し先。 */
static void targets(void) {
    static const DWORD USAGES[][3] = {{USAGE_IMMUTABLE, BIND_SRV, 0}, {USAGE_STAGING, 0, CPU_READ}, {USAGE_DYNAMIC, BIND_SRV, 0x10000}, {USAGE_DEFAULT, BIND_RTV, 0}};
    DWORD i;
    for (i = 0; i < 4; i++) {
        void *many = graded(28, 28), *one = plane(4, 2, i == 2 ? 1 : 2, 28, 1, USAGES[i][0], USAGES[i][1], USAGES[i][2], TRUE);
        put_value("usage", USAGES[i][0]);
        CTX(RESOLVE, CONTEXT2_RESOLVE_SUBRESOURCE)(context, one, 0, many, 0, 28);
        show_all(one, 4, 2, i == 2 ? 1 : 2, 28);
        put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
        done();
        drop(one);
        drop(many);
    }
}

/* 一つの標本からと、多い標本へと、多い標本どうしの写し。 */
static void copies(void) {
    void *many = painted(4, 2, 1, 28, 28, COLORS[0]), *other = painted(4, 2, 1, 28, 28, COLORS[1]), *one = plane(4, 2, 1, 28, 1, USAGE_DEFAULT, BIND_SRV, 0, TRUE), *next = plane(4, 2, 1, 28, 1, USAGE_DEFAULT, BIND_SRV, 0, FALSE);
    CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, other, many);
    CTX(RESOLVE, CONTEXT2_RESOLVE_SUBRESOURCE)(context, one, 0, other, 0, 28);
    put("copied");
    show(one, 4, 2, 1, 28, 4);
    done();
    CTX(RESOLVE, CONTEXT2_RESOLVE_SUBRESOURCE)(context, next, 0, one, 0, 28);
    put("single");
    show(next, 4, 2, 1, 28, 4);
    put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
    done();
}

/* 横に並べた 1024 色を、一画素ずつ塗る。 */
static void *swept(DWORD format, DWORD samples, DWORD (*code)(DWORD at, DWORD channel)) {
    const DWORD desc[4] = {format, samples > 1 ? 6 : 4, 0, 0};
    void *made = plane(1024, 1, 1, format, samples, USAGE_DEFAULT, BIND_RTV | BIND_SRV, 0, FALSE), *view = NULL;
    DWORD x;
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, made, desc, &view);
    for (x = 0; x < 1024; x++) {
        const DWORD color[4] = {code(x, 0), code(x, 1), code(x, 2), code(x, 3)};
        const LONG rect[4] = {(LONG)x, 0, (LONG)x + 1, 1};
        CTX(CLEAR_RECTS, CONTEXT2_CLEAR_VIEW)(context, view, color, rect, 1);
    }
    drop(view);
    return made;
}

/* 0 から 1 を細かく。2^-10 刻みの値の語。 */
static DWORD even(DWORD at, DWORD channel) {
    DWORD power = 126, bits = at;
    (void)channel;
    if (at == 0) {
        return 0;
    }
    while ((bits & 0x200) == 0) {
        bits <<= 1;
        power--;
    }
    return (power << 23) | ((bits & 0x1FF) << 14);
}

/* 全ての指数の、散らばった語。 */
static DWORD odd(DWORD at, DWORD channel) {
    return (at << 22) ^ (at * 0x9E3779B1 >> 10) ^ (channel * 0x2AAAAA);
}

/* 半精度の指数の範囲の、散らばった語。 */
static DWORD narrow(DWORD at, DWORD channel) {
    return 0x32000000 + at * 0x5A827 + channel * 0x1235;
}

/* 一つの標本に同じ色を塗った面と違う語だけを、列と両方の語で書く。 */
static void sweep(const char *name, DWORD format, DWORD (*code)(DWORD at, DWORD channel)) {
    void *many = swept(format, 4, code), *plain = swept(format, 1, code), *one = plane(1024, 1, 1, format, 1, USAGE_DEFAULT, BIND_SRV, 0, FALSE);
    void *left = plane(1024, 1, 1, format, 1, USAGE_STAGING, 0, CPU_READ, FALSE), *right = plane(1024, 1, 1, format, 1, USAGE_STAGING, 0, CPU_READ, FALSE);
    MAPPED a = {0}, b = {0};
    DWORD i, found = 0, sum = 0, words = format == 2 ? 4096 : format == 10 || format == 11 ? 2048 : format == 85 || format == 86 ? 512 : 1024;
    CTX(RESOLVE, CONTEXT2_RESOLVE_SUBRESOURCE)(context, one, 0, many, 0, format);
    CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, left, plain);
    CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, right, one);
    CTX(MAP, CONTEXT2_MAP)(context, left, 0, 1, 0, &a);
    CTX(MAP, CONTEXT2_MAP)(context, right, 0, 1, 0, &b);
    put(name);
    put_value("format", format);
    done();
    for (i = 0; i < words; i++) {
        const DWORD plainly = ((const DWORD *)a.data)[i], resolved = ((const DWORD *)b.data)[i];
        sum = (sum ^ resolved) * 0x01000193;
        if (plainly != resolved && found++ < 40) {
            put_value("at", i);
            put_value("plain", plainly);
            put_value("resolved", resolved);
            done();
        }
    }
    put_value("differ", found);
    put_value("sum", sum);
    done();
    CTX(UNMAP, CONTEXT2_UNMAP)(context, left, 0);
    CTX(UNMAP, CONTEXT2_UNMAP)(context, right, 0);
    drop(left);
    drop(right);
    drop(one);
    drop(plain);
    drop(many);
}

static void sweeps(void) {
    static const DWORD FLAT[] = {11, 24, 28, 29, 35, 49, 61, 85, 86, 87, 91, 93, 13, 31}, WIDE[] = {2, 41, 10, 26, 13, 31};
    DWORD i;
    for (i = 0; i < sizeof FLAT / sizeof FLAT[0]; i++) {
        if (FLAT[i] != 49 && FLAT[i] != 61) {
            sweep("even", FLAT[i], even);
        }
    }
    for (i = 0; i < sizeof WIDE / sizeof WIDE[0]; i++) {
        sweep("odd", WIDE[i], odd);
        sweep("narrow", WIDE[i], narrow);
    }
}

/* 仮数の上の桁が空いた 9e5 の、標本が一つの面どうし。 */
static void shares(void) {
    static DWORD words[8] = {0x80000001, 0xF8000000, 0x08040201, 0x0801C0E0, 0x40000100, 0xF80001FF, 0x00000000, 0x78020100};
    static const DWORD desc[] = {4, 2, 1, 1, 67, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    const INITIAL data = {words, 16, 32};
    void *from = NULL, *one = plane(4, 2, 1, 67, 1, USAGE_DEFAULT, BIND_SRV, 0, TRUE);
    DWORD support = 0;
    SLOT(SUPPORT, device, DEVICE3_CHECK_FORMAT_SUPPORT)(device, 67, &support);
    put_value("shared.resolve", support >> 18 & 1);
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, desc, &data, &from);
    CTX(RESOLVE, CONTEXT2_RESOLVE_SUBRESOURCE)(context, one, 0, from, 0, 67);
    show(one, 4, 2, 1, 67, 4);
    done();
    drop(one);
    drop(from);
}

/* 数でない値と大きい値の、標本が一つの面どうし。 */
static void singles(void) {
    static DWORD words[16] = {0x7C017BFF, 0x8000FE01, 0x7BFF7BFF, 0x7C007C01, 0x00017D00, 0xFC000001, 0x7BFFFBFF, 0x80018000, 0x7FC02000, 0xFFC04000, 0x7F800001, 0x7F7FFFFF, 0x80000000, 0x00000001, 0xFF7FFFFF, 0x7F7FFFFF};
    static const DWORD FORMATS[] = {10, 2};
    DWORD i;
    for (i = 0; i < 2; i++) {
        const DWORD desc[] = {2, 1, 1, 1, FORMATS[i], 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
        const INITIAL data = {words, 32, 32};
        void *from = NULL, *one = plane(2, 1, 1, FORMATS[i], 1, USAGE_DEFAULT, BIND_SRV, 0, TRUE);
        SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, desc, &data, &from);
        CTX(RESOLVE, CONTEXT2_RESOLVE_SUBRESOURCE)(context, one, 0, from, 0, FORMATS[i]);
        put_value("single", FORMATS[i]);
        show(one, 2, 1, 1, FORMATS[i], FORMATS[i] == 2 ? 8 : 4);
        done();
        drop(one);
        drop(from);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_device();
    formats();
    pairs();
    copies();
    targets();
    readings();
    loops();
    sweeps();
    shares();
    singles();
    ExitProcess(42);
}
