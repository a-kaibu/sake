/*
 * Direct3D 11 の塗りつぶしの、画素のバイト。
 *
 * - 描く先になる全ての形の ClearRenderTargetView と、書く側になる全ての形の ClearUnorderedAccessViewUint・Float (初めの中身は 0x5A の並び)。
 * - 型のある・生の・構造の並びのバッファと、枚と段と奥行きを選んだ書く側の見え方。
 */
#include "d3d11.h"

typedef void(WINAPI *CLEAR)(void *context, void *view, const DWORD *value);
typedef void(WINAPI *COPY_ALL)(void *context, void *to, void *from);
typedef DWORD(WINAPI *MAP)(void *context, void *resource, DWORD sub, DWORD kind, DWORD flags, void *out);
typedef void(WINAPI *UNMAP)(void *context, void *resource, DWORD sub);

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


/* バッファの書く側の見え方 `desc` を、整数と小数で塗る。 */
static void buffers(const char *name, DWORD misc, DWORD stride, const DWORD *desc) {
    DWORD make[6] = {64, 0, BIND_UAV, 0, 0, 0}, stage[6] = {64, 3, 0, CPU_READ, 0, 0}, turn;
    make[4] = misc;
    make[5] = stride;
    for (turn = 0; turn < 4; turn++) {
        static DWORD noise[16];
        INITIAL data = {noise, 0, 0};
        void *made = NULL, *view = NULL, *staging = NULL;
        DWORD i;
        for (i = 0; i < 16; i++) {
            noise[i] = 0x5A5A5A5A;
        }
        SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, make, &data, &made);
        SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, stage, NULL, &staging);
        put(name);
        put_value("float", turn & 1);
        put_value("view", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW)(device, made, desc, &view));
        if (view != NULL) {
            CTX(CLEAR, turn & 1 ? CONTEXT2_CLEAR_UNORDERED_ACCESS_VIEW_FLOAT : CONTEXT2_CLEAR_UNORDERED_ACCESS_VIEW_UINT)(context, view, VALUES[turn < 2 ? 0 : 7]);
            CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, staging, made);
            show("", staging, 0, 1, 16);
        } else {
            done();
        }
        drop(view);
        drop(staging);
        drop(made);
    }
}

/* 2 枚 2 段の 2D と 3D の、番を選んだ書く側の見え方。 */
static void parts(void) {
    static const DWORD FLAT[11] = {4, 2, 2, 2, 0x1C, 1, 0, 0, BIND_UAV, 0, 0}, DEEP[9] = {4, 2, 4, 2, 0x1C, 0, BIND_UAV, 0, 0};
    static const DWORD FLATS[5] = {0x1C, 5, 1, 1, 1}, DEEPS[5] = {0x1C, 8, 0, 1, 2};
    DWORD turn, sub;
    for (turn = 0; turn < 2; turn++) {
        DWORD stage[11];
        void *made = NULL, *view = NULL, *staging = NULL;
        DWORD i;
        for (i = 0; i < 11; i++) {
            stage[i] = turn == 0 ? FLAT[i] : i < 8 ? DEEP[i] : 0;
        }
        stage[turn == 0 ? 7 : 5] = 3;
        stage[turn == 0 ? 8 : 6] = 0;
        stage[turn == 0 ? 9 : 7] = CPU_READ;
        SLOT(MAKE_DATA, device, turn == 0 ? DEVICE3_CREATE_TEXTURE_2D : DEVICE3_CREATE_TEXTURE_3D)(device, turn == 0 ? FLAT : DEEP, NULL, &made);
        SLOT(MAKE_DATA, device, turn == 0 ? DEVICE3_CREATE_TEXTURE_2D : DEVICE3_CREATE_TEXTURE_3D)(device, stage, NULL, &staging);
        put_value("parts", turn);
        put_value("view", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW)(device, made, turn == 0 ? FLATS : DEEPS, &view));
        done();
        CTX(CLEAR, CONTEXT2_CLEAR_UNORDERED_ACCESS_VIEW_UINT)(context, view, VALUES[7]);
        CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, staging, made);
        for (sub = 0; sub < (turn == 0 ? 4U : 2U); sub++) {
            DWORD got[3] = {0, 0, 0}, z;
            put_value(" sub", sub);
            CTX(MAP, CONTEXT2_MAP)(context, staging, sub, 1, 0, got);
            for (z = 0; z < (turn == 0 ? 1U : 4U >> sub); z++) {
                put_words((const DWORD *)(got[0] + z * got[2]), 4 >> (turn == 0 ? sub & 1 : sub));
            }
            done();
            CTX(UNMAP, CONTEXT2_UNMAP)(context, staging, sub);
        }
        drop(view);
        drop(staging);
        drop(made);
    }
}

/* R8G8B8A8_UNORM_SRGB の、値 1 から 255 になる最小の語。赤・緑・青を同時に、塗りつぶして二つに分けながら探す。 */
static void curve(void) {
    static const PLANE FULL = {1, 1, 1, 1, 0x1D, 1, 0, 0, BIND_RTV, 0, 0}, BACK = {1, 1, 1, 1, 0x1D, 1, 0, 3, 0, CPU_READ, 0};
    void *full = plane(&FULL, NULL), *staging = plane(&BACK, NULL), *view = NULL;
    DWORD first, turn, k;
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, full, NULL, &view);
    put("curve");
    for (first = 1; first < 256; first += 3) {
        DWORD low[3] = {0x38000000, 0x38000000, 0x38000000}, high[3] = {0x3F800000, 0x3F800000, 0x3F800000}, mid[4] = {0, 0, 0, 0};
        for (turn = 0; turn < 27; turn++) {
            DWORD got[3] = {0, 0, 0}, seen;
            for (k = 0; k < 3; k++) {
                mid[k] = low[k] + (high[k] - low[k]) / 2;
            }
            CTX(CLEAR, CONTEXT2_CLEAR_RENDER_TARGET_VIEW)(context, view, mid);
            CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, staging, full);
            CTX(MAP, CONTEXT2_MAP)(context, staging, 0, 1, 0, got);
            seen = *(const DWORD *)got[0];
            CTX(UNMAP, CONTEXT2_UNMAP)(context, staging, 0);
            for (k = 0; k < 3; k++) {
                if ((seen >> (8 * k) & 255) >= first + k) {
                    high[k] = mid[k];
                } else {
                    low[k] = mid[k];
                }
            }
        }
        put_words(high, 3);
    }
    done();
    drop(view);
    drop(staging);
    drop(full);
}

void entry(void) {
    static const DWORD TYPED[5] = {0x1C, 1, 2, 5, 0}, RAW[5] = {0x27, 1, 4, 8, 1}, THIN[5] = {0x3D, 1, 3, 7, 0}, WHOLE[5] = {0, 1, 1, 2, 0}, WIDE[5] = {2, 1, 1, 2, 0};
    DWORD format;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11clears: start\r\n");
    open_device();
    /* 動画の形 (AYUV から V408 まで) は、画素の単位が無く、塗る見え方も作れない。 */
    for (format = 1; format <= 115; format = format == 99 ? 115 : format + 1) {
        clears("rtv", BIND_RTV, DEVICE3_CREATE_RENDER_TARGET_VIEW, CONTEXT2_CLEAR_RENDER_TARGET_VIEW, format);
        clears("uint", BIND_UAV, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW, CONTEXT2_CLEAR_UNORDERED_ACCESS_VIEW_UINT, format);
        clears("float", BIND_UAV, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW, CONTEXT2_CLEAR_UNORDERED_ACCESS_VIEW_FLOAT, format);
    }
    buffers("typed", 0, 0, TYPED);
    buffers("thin", 0, 0, THIN);
    buffers("wide", 0, 0, WIDE);
    buffers("raw", 0x20, 0, RAW);
    buffers("structured", 0x40, 16, WHOLE);
    buffers("structured.short", 0x40, 8, WHOLE);
    buffers("structured.long", 0x40, 20, WHOLE);
    parts();
    curve();
    put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
    put("\r\nd3d11clears: end\r\n");
    ExitProcess(42);
}
