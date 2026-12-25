/*
 * 標本の多い面を一つの標本へまとめる方法 (ResolveSubresource)。
 *
 * 塗りつぶした面を、まとめられる全ての形で 4 標本からまとめる。形の組・番・寸法の合わない呼び出しが何をするかも測る。
 */
#include "d3d11.h"

typedef void(WINAPI *RESOLVE)(void *context, void *to, DWORD to_sub, void *from, DWORD from_sub, DWORD format);
typedef void(WINAPI *COPY_ALL)(void *context, void *to, void *from);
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

/* 型の無い形・番・寸法の合わない組。 */
static void pairs(void) {
    static const struct {
        const char *name;
        DWORD from, seen, to, format, width, height, to_sub, from_sub, usage;
    } CASES[] = {
        {"typeless", 27, 28, 27, 28, 4, 2, 0, 0, 0},     {"typeless.srgb", 27, 28, 27, 29, 4, 2, 0, 0, 0}, {"typeless.to", 28, 28, 27, 28, 4, 2, 0, 0, 0},
        {"typeless.from", 27, 28, 28, 28, 4, 2, 0, 0, 0}, {"slices", 28, 28, 28, 28, 4, 2, 1, 0, 0},        {"slices.from", 28, 28, 28, 28, 4, 2, 0, 1, 0},
        {"sub.to", 28, 28, 28, 28, 4, 2, 2, 0, 0},        {"sub.from", 28, 28, 28, 28, 4, 2, 0, 2, 0},      {"other", 28, 28, 87, 28, 4, 2, 0, 0, 0},
        {"wrong", 28, 28, 28, 87, 4, 2, 0, 0, 0},         {"typeless.format", 27, 28, 27, 27, 4, 2, 0, 0, 0}, {"larger", 28, 28, 28, 28, 8, 4, 0, 0, 0},
        {"smaller", 28, 28, 28, 28, 2, 2, 0, 0, 0},       {"srgb", 29, 29, 29, 29, 4, 2, 0, 0, 0},          {"srgb.unorm", 29, 29, 29, 28, 4, 2, 0, 0, 0},
        {"unorm.srgb", 28, 28, 29, 28, 4, 2, 0, 0, 0},    {"nothing", 28, 28, 28, 0, 4, 2, 0, 0, 0},
    };
    DWORD i;
    for (i = 0; i < sizeof CASES / sizeof CASES[0]; i++) {
        void *many = painted(4, 2, 2, CASES[i].from, CASES[i].seen, COLORS[0]), *one = plane(CASES[i].width, CASES[i].height, 2, CASES[i].to, 1, USAGE_DEFAULT, BIND_SRV, 0, TRUE);
        CTX(RESOLVE, CONTEXT2_RESOLVE_SUBRESOURCE)(context, one, CASES[i].to_sub, many, CASES[i].from_sub, CASES[i].format);
        put(CASES[i].name);
        show(one, CASES[i].width, CASES[i].height, 2, CASES[i].to, 2);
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

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_device();
    formats();
    pairs();
    copies();
    ExitProcess(42);
}
