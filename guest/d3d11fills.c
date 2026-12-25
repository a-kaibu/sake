/*
 * Direct3D 11 の塗りつぶし・縮小した段の生成・標本のまとめ。
 *
 * - 描く先になる全ての形の ClearRenderTargetView と、書く側になる全ての形の ClearUnorderedAccessViewUint・Float の、画素のバイト (初めの中身は 0x5A の並び)。
 * - GenerateMips の、偶数と奇数の寸法、枚と段を選んだ見え方。
 * - 塗った標本 4 つの面の ResolveSubresource。
 */
#include "d3d11.h"

typedef void(WINAPI *CLEAR)(void *context, void *view, const DWORD *value);
typedef void(WINAPI *COPY_ALL)(void *context, void *to, void *from);
typedef DWORD(WINAPI *MAP)(void *context, void *resource, DWORD sub, DWORD kind, DWORD flags, void *out);
typedef void(WINAPI *UNMAP)(void *context, void *resource, DWORD sub);
typedef void(WINAPI *PLAIN)(void *context, void *view);
typedef void(WINAPI *RESOLVE)(void *context, void *to, DWORD to_sub, void *from, DWORD from_sub, DWORD format);

#define CTX(type, slot) SLOT(type, context, slot)

typedef struct {
    DWORD width, height, mips, array, format, samples, quality, usage, bind, cpu, misc;
} PLANE;

static void drop(void *made) {
    if (made != NULL) {
        SLOT(COUNT, made, RELEASE)(made);
    }
}

static void *plane(const PLANE *desc, const INITIAL *data) {
    void *made = NULL;
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, desc, data, &made);
    return made;
}

/* 同じ形の読み出しの面へ写す。 */
static void *back(const PLANE *desc, void *from) {
    PLANE staging = *desc;
    void *made;
    staging.usage = 3;
    staging.bind = 0;
    staging.cpu = CPU_READ;
    staging.misc = 0;
    made = plane(&staging, NULL);
    if (made != NULL) {
        CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, made, from);
    }
    return made;
}

/* 番 `sub` の先頭の `rows` 行を、`words` 語ずつ書く。 */
static void show(const char *name, void *staging, DWORD sub, DWORD rows, DWORD words) {
    DWORD got[3] = {0, 0, 0}, row;
    DWORD answer = CTX(MAP, CONTEXT2_MAP)(context, staging, sub, 1, 0, got);
    put(name);
    if (answer != 0) {
        put_value("map", answer);
        done();
        return;
    }
    for (row = 0; row < rows; row++) {
        put_words((const DWORD *)(got[0] + row * got[1]), words);
    }
    done();
    CTX(UNMAP, CONTEXT2_UNMAP)(context, staging, sub);
}

/* 0.5 と 1 と 0 と 0.25、負と 1 を越える値、整数、NaN と無限、細かい端。 */
static const DWORD VALUES[][4] = {
    {0x3F000000, 0x3F800000, 0, 0x3E800000}, {0xBF000000, 0x40200000, 0xC0000000, 0x40000000}, {1, 0xFFFFFFFF, 0x12345678, 0x80000000},
    {0x7FC00000, 0x7F800000, 0xFF800000, 0x80000000}, {0x3B008081, 0x3E99999A, 0x3F7F7FFF, 0x477FF000}, {0x43800000, 0xC3010000, 0x47800000, 0x4F000000},
    {0x3F800000, 0x3B000000, 0x3BA00000, 0x3F7FFFFF}, {0x3F7FFFFF, 0x3A000000, 0x3E99999A, 0x123456A5},
};

/* 形 `format` の 4x1 の面を、手続き `slot` で全ての値に塗る。 */
static void clears(const char *name, DWORD bind, DWORD make, DWORD slot, DWORD format) {
    PLANE desc = {4, 1, 1, 1, 0, 1, 0, 0, 0, 0, 0};
    void *made, *view = NULL, *staging;
    static DWORD noise[16];
    INITIAL data = {noise, 64, 0};
    DWORD i;
    for (i = 0; i < 16; i++) {
        noise[i] = 0x5A5A5A5A;
    }
    desc.format = format;
    desc.bind = bind;
    made = plane(&desc, &data);
    if (made == NULL) {
        return;
    }
    if (SLOT(MAKE_VIEW, device, make)(device, made, NULL, &view) == 0) {
        for (i = 0; i < sizeof VALUES / sizeof VALUES[0]; i++) {
            CTX(CLEAR, slot)(context, view, VALUES[i]);
            staging = back(&desc, made);
            put(name);
            put_value("format", format);
            show("", staging, 0, 1, 4);
            drop(staging);
        }
    }
    drop(view);
    drop(made);
}

/* 段の寸法 `size` の `level` 段目。 */
static DWORD shrunk(DWORD size, DWORD level) {
    return size >> level == 0 ? 1 : size >> level;
}

static void mips(DWORD width, DWORD height, DWORD format, DWORD first, DWORD many, DWORD array, DWORD slices) {
    static DWORD texels[4096];
    PLANE desc = {0, 0, 0, 0, 0, 1, 0, 0, BIND_SRV | BIND_RTV, 0, MISC_MIPS};
    DWORD srv[6] = {0, 5, 0, 0, 0, 1};
    void *made, *view = NULL, *staging;
    DWORD i, seed = 0x1234567, levels = 0, slice;
    desc.width = width;
    desc.height = height;
    desc.format = format;
    desc.array = array;
    for (i = 0; i < 4096; i++) {
        seed = seed * 1664525 + 1013904223;
        texels[i] = format == 0x29 ? 0x3F000000 | seed >> 9 : seed ^ seed >> 15;
    }
    while (levels < 32 && ((width | height) >> levels) != 0) {
        levels++;
    }
    made = plane(&desc, NULL);
    put_value("mips", width);
    put_value("height", height);
    put_value("format", format);
    put_value("first", first);
    put_value("many", many);
    put_value("array", array);
    put_value("slices", slices);
    put_value("made", made != NULL);
    done();
    if (made == NULL) {
        return;
    }
    for (slice = 0; slice < array; slice++) {
        for (i = 0; i < levels; i++) {
            SLOT(void(WINAPI *)(void *, void *, DWORD, const DWORD *, const void *, DWORD, DWORD), context, CONTEXT2_UPDATE_SUBRESOURCE)(context, made, slice * levels + i, NULL, texels + slice * 7 + i * 3, width * 4, 0);
        }
    }
    srv[0] = format;
    srv[2] = first;
    srv[3] = many;
    srv[4] = array - slices;
    srv[5] = slices;
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, made, array == 1 ? NULL : srv, &view);
    if (view != NULL) {
        CTX(PLAIN, CONTEXT2_GENERATE_MIPS)(context, view);
        staging = back(&desc, made);
        for (slice = 0; slice < array; slice++) {
            for (i = 0; i < levels; i++) {
                show("level", staging, slice * levels + i, shrunk(height, i), shrunk(width, i));
            }
        }
        drop(staging);
    }
    drop(view);
    drop(made);
}

/* 標本 4 つの面を塗ってまとめる。 */
static void resolve(DWORD format, const DWORD *value) {
    PLANE many = {4, 2, 1, 1, 0, 4, 0, 0, BIND_RTV, 0, 0}, one = {4, 2, 1, 1, 0, 1, 0, 0, BIND_RTV, 0, 0};
    void *from, *to, *view = NULL, *staging;
    many.format = format;
    one.format = format;
    from = plane(&many, NULL);
    to = plane(&one, NULL);
    put_value("resolve", format);
    put_value("made", from != NULL && to != NULL);
    if (from != NULL && to != NULL && SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, from, NULL, &view) == 0) {
        CTX(CLEAR, CONTEXT2_CLEAR_RENDER_TARGET_VIEW)(context, view, value);
        CTX(RESOLVE, CONTEXT2_RESOLVE_SUBRESOURCE)(context, to, 0, from, 0, format);
        staging = back(&one, to);
        show("", staging, 0, 2, 4);
        drop(staging);
    }
    done();
    drop(view);
    drop(from);
    drop(to);
}

void entry(void) {
    DWORD format;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11fills: start\r\n");
    open_device();
    for (format = 1; format <= 115; format++) {
        clears("rtv", BIND_RTV, DEVICE3_CREATE_RENDER_TARGET_VIEW, CONTEXT2_CLEAR_RENDER_TARGET_VIEW, format);
        clears("uint", BIND_UAV, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW, CONTEXT2_CLEAR_UNORDERED_ACCESS_VIEW_UINT, format);
        clears("float", BIND_UAV, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW, CONTEXT2_CLEAR_UNORDERED_ACCESS_VIEW_FLOAT, format);
    }
    mips(8, 8, 0x1C, 0, 0xFFFFFFFF, 1, 1);
    mips(8, 8, 0x1D, 0, 0xFFFFFFFF, 1, 1);
    mips(8, 4, 0x57, 0, 0xFFFFFFFF, 1, 1);
    mips(5, 3, 0x1C, 0, 0xFFFFFFFF, 1, 1);
    mips(7, 1, 0x1C, 0, 0xFFFFFFFF, 1, 1);
    mips(1, 6, 0x1C, 0, 0xFFFFFFFF, 1, 1);
    mips(16, 16, 0x1C, 1, 2, 3, 2);
    mips(8, 8, 0x1C, 0, 0xFFFFFFFF, 2, 2);
    mips(8, 8, 0x1C, 0, 0xFFFFFFFF, 2, 1);
    mips(16, 16, 0x1C, 0, 0xFFFFFFFF, 1, 1);
    mips(16, 16, 0x1D, 0, 0xFFFFFFFF, 1, 1);
    mips(8, 8, 0x1C, 2, 1, 2, 1);
    mips(8, 8, 0x29, 0, 0xFFFFFFFF, 1, 1);
    mips(6, 5, 0x29, 0, 0xFFFFFFFF, 1, 1);
    resolve(0x1C, VALUES[0]);
    resolve(0x1D, VALUES[4]);
    resolve(0x0A, VALUES[1]);
    resolve(0x29, VALUES[4]);
    put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
    put("\r\nd3d11fills: end\r\n");
    ExitProcess(42);
}
