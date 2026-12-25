/*
 * Direct3D 11 の縮小した段の生成 (GenerateMips)。
 *
 * - 一つの画素だけが 1 の面から、寸法ごとの重み。
 * - 選んだ枚・段・形・資源の次元の見え方の、書かれる番。
 * - 整数の形の丸め。
 */
#include "d3d11.h"

typedef void(WINAPI *COPY_ALL)(void *context, void *to, void *from);
typedef DWORD(WINAPI *MAP)(void *context, void *resource, DWORD sub, DWORD kind, DWORD flags, void *out);
typedef void(WINAPI *UNMAP)(void *context, void *resource, DWORD sub);
typedef void(WINAPI *PLAIN)(void *context, void *view);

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


typedef void(WINAPI *UPDATE)(void *context, void *to, DWORD sub, const DWORD *box, const void *data, DWORD row, DWORD slice);

/* 段の寸法 `size` の `level` 段目。 */
static DWORD shrunk(DWORD size, DWORD level) {
    return size >> level == 0 ? 1 : size >> level;
}

static DWORD chain(DWORD width, DWORD height) {
    DWORD levels = 0;
    while (levels < 32 && ((width | height) >> levels) != 0) {
        levels++;
    }
    return levels;
}

/* 枚 `s` の画素 (`s` を幅で割った余り, 商) だけが 1 の R32_FLOAT の面から作る、全ての段。 */
static void weights(DWORD width, DWORD height) {
    static DWORD texels[64];
    PLANE desc = {0, 0, 0, 0, 0x29, 1, 0, 0, BIND_SRV | BIND_RTV, 0, MISC_MIPS};
    DWORD levels = chain(width, height), slice, level;
    void *made, *view = NULL, *staging;
    desc.width = width;
    desc.height = height;
    desc.array = width * height;
    made = plane(&desc, NULL);
    for (slice = 0; slice < width * height; slice++) {
        texels[slice] = 0x3F800000;
        CTX(UPDATE, CONTEXT2_UPDATE_SUBRESOURCE)(context, made, slice * levels, NULL, texels, width * 4, 0);
        texels[slice] = 0;
    }
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, made, NULL, &view);
    CTX(PLAIN, CONTEXT2_GENERATE_MIPS)(context, view);
    staging = back(&desc, made);
    put_value("weights", width);
    put_value("height", height);
    done();
    for (slice = 0; slice < width * height; slice++) {
        for (level = 1; level < levels; level++) {
            show(" level", staging, slice * levels + level, shrunk(height, level), shrunk(width, level));
        }
    }
    drop(staging);
    drop(view);
    drop(made);
}

/* 種類 `kind` (0 は 1D、1 は 2D、2 は 3D、3 は立方体) の資源の、番ごとに違う一色の画素を、見え方 `srv` で縮める。どの番が変わったかを書く。 */
static void reach(const char *name, DWORD kind, DWORD size, DWORD array, DWORD format, DWORD view_format, const DWORD *srv, DWORD bind) {
    static DWORD texels[4096];
    DWORD line[8] = {0, 0, 0, 0, 0, 0, 0, MISC_MIPS}, flat[11] = {0, 0, 0, 0, 0, 1, 0, 0, 0, 0, MISC_MIPS}, deep[9] = {0, 0, 0, 0, 0, 0, 0, 0, MISC_MIPS};
    DWORD *desc = kind == 0 ? line : kind == 2 ? deep : flat, levels = chain(size, size), sub, i, words[6];
    DWORD make = kind == 0 ? DEVICE3_CREATE_TEXTURE_1D : kind == 2 ? DEVICE3_CREATE_TEXTURE_3D : DEVICE3_CREATE_TEXTURE_2D;
    DWORD usage = kind == 0 ? 4 : kind == 2 ? 5 : 7;
    void *made = NULL, *view = NULL, *staging = NULL;
    DWORD hr;
    desc[0] = size;
    if (kind == 0) {
        line[2] = array;
        line[3] = format;
    } else {
        desc[1] = size;
        if (kind == 2) {
            deep[2] = size;
            deep[4] = format;
        } else {
            flat[3] = array;
            flat[4] = format;
        }
    }
    desc[usage + 1] = bind;
    desc[usage + 3] = MISC_MIPS | (kind == 3 ? MISC_CUBE : 0);
    put(name);
    put_value("made", SLOT(MAKE_DATA, device, make)(device, desc, NULL, &made));
    if (made == NULL) {
        done();
        return;
    }
    desc[usage] = 3;
    desc[usage + 1] = 0;
    desc[usage + 2] = CPU_READ;
    desc[usage + 3] = 0;
    SLOT(MAKE_DATA, device, make)(device, desc, NULL, &staging);
    for (sub = 0; sub < array * levels; sub++) {
        for (i = 0; i < 4096; i++) {
            texels[i] = 0x01010101 * (sub * 3 + 1);
        }
        CTX(UPDATE, CONTEXT2_UPDATE_SUBRESOURCE)(context, made, sub, NULL, texels, 256, 1024);
    }
    if (srv != NULL) {
        for (i = 0; i < 6; i++) {
            words[i] = srv[i];
        }
        words[0] = view_format;
    }
    hr = SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, made, srv == NULL ? NULL : words, &view);
    put_value("view", hr);
    if (view != NULL) {
        CTX(PLAIN, CONTEXT2_GENERATE_MIPS)(context, view);
        CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, staging, made);
        for (sub = 0; sub < array * levels; sub++) {
            DWORD got[3] = {0, 0, 0};
            if (sub % levels == 0) {
                put(" |");
            }
            CTX(MAP, CONTEXT2_MAP)(context, staging, sub, 1, 0, got);
            put_words((const DWORD *)got[0], 1);
            CTX(UNMAP, CONTEXT2_UNMAP)(context, staging, sub);
        }
    }
    put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
    done();
    drop(view);
    drop(staging);
    drop(made);
}

/* 形 `format` の、散らばった画素の面から作る段。 */
static void rounded(DWORD width, DWORD height, DWORD format, DWORD plain) {
    static DWORD texels[4096];
    PLANE desc = {0, 0, 0, 1, 0, 1, 0, 0, BIND_SRV | BIND_RTV, 0, MISC_MIPS};
    DWORD levels = chain(width, height), level, i, seed = 0x1234567;
    DWORD size = format <= 0x04 ? 16 : format <= 0x08 ? 12 : format <= 0x16 ? 8 : format <= 0x2F ? 4 : format <= 0x3B ? 2 : format <= 0x41 ? 1 : format == 0x55 || format == 0x56 || format == 0x73 ? 2 : 4;
    void *made, *view = NULL, *staging;
    desc.width = width;
    desc.height = height;
    desc.format = format;
    for (i = 0; i < 4096; i++) {
        seed = seed * 1664525 + 1013904223;
        texels[i] = plain ? 0x3F000000 | seed >> 9 : seed ^ seed >> 15;
    }
    /* 正規でない数・無限大・数でない値を、初めの 2 行に混ぜる。 */
    for (i = 0; !plain && i < 32; i++) {
        static const DWORD ODD[] = {0x00000001, 0x807FFFFF, 0x7F800000, 0xFF800000, 0x7FC01234, 0xFFC04321, 0x7F7FFFFF, 0x80008000};
        texels[i * 3] = ODD[i & 7];
    }
    made = plane(&desc, NULL);
    put_value("rounded", format);
    put_value("width", width);
    put_value("height", height);
    put_value("plain", plain);
    put_value("made", made != NULL);
    done();
    if (made == NULL) {
        return;
    }
    CTX(UPDATE, CONTEXT2_UPDATE_SUBRESOURCE)(context, made, 0, NULL, texels, width * 16, 0);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, made, NULL, &view);
    CTX(PLAIN, CONTEXT2_GENERATE_MIPS)(context, view);
    staging = back(&desc, made);
    for (level = 0; level < levels; level++) {
        show(" level", staging, level, shrunk(height, level), (shrunk(width, level) * size + 3) / 4);
    }
    drop(staging);
    drop(view);
    drop(made);
}

/* 形 `format` の、散らばった画素の 3D の面から作る段。 */
static void solid(DWORD width, DWORD height, DWORD depth, DWORD format) {
    static DWORD texels[4096];
    DWORD desc[9] = {0, 0, 0, 0, 0, 0, BIND_SRV | BIND_RTV, 0, MISC_MIPS}, levels = chain(width | depth, height), level, i, seed = 0x1234567, z;
    void *made = NULL, *view = NULL, *staging = NULL;
    desc[0] = width;
    desc[1] = height;
    desc[2] = depth;
    desc[4] = format;
    for (i = 0; i < 4096; i++) {
        seed = seed * 1664525 + 1013904223;
        texels[i] = format == 0x29 ? 0x3F000000 | seed >> 9 : seed ^ seed >> 15;
    }
    put_value("solid", format);
    put_value("made", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_3D)(device, desc, NULL, &made));
    put_value("width", width);
    put_value("height", height);
    put_value("depth", depth);
    done();
    CTX(UPDATE, CONTEXT2_UPDATE_SUBRESOURCE)(context, made, 0, NULL, texels, width * 4, width * height * 4);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, made, NULL, &view);
    CTX(PLAIN, CONTEXT2_GENERATE_MIPS)(context, view);
    desc[5] = 3;
    desc[6] = 0;
    desc[7] = CPU_READ;
    desc[8] = 0;
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_3D)(device, desc, NULL, &staging);
    CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, staging, made);
    for (level = 0; level < levels; level++) {
        DWORD got[3] = {0, 0, 0}, y;
        CTX(MAP, CONTEXT2_MAP)(context, staging, level, 1, 0, got);
        for (z = 0; z < shrunk(depth, level); z++) {
            put(" slab");
            for (y = 0; y < shrunk(height, level); y++) {
                put_words((const DWORD *)(got[0] + z * got[2] + y * got[1]), shrunk(width, level));
            }
            done();
        }
        CTX(UNMAP, CONTEXT2_UNMAP)(context, staging, level);
    }
    drop(staging);
    drop(view);
    drop(made);
}

/* 形 `format` の、散らばった画素の 1D の面から作る段。 */
static void ribbon(DWORD width, DWORD format) {
    static DWORD texels[64];
    DWORD desc[8] = {0, 0, 1, 0, 0, BIND_SRV | BIND_RTV, 0, MISC_MIPS}, levels = chain(width, 1), level, i, seed = 0x1234567;
    void *made = NULL, *view = NULL, *staging = NULL;
    desc[0] = width;
    desc[3] = format;
    for (i = 0; i < 64; i++) {
        seed = seed * 1664525 + 1013904223;
        texels[i] = format == 0x29 ? 0x3F000000 | seed >> 9 : seed ^ seed >> 15;
    }
    put_value("ribbon", format);
    put_value("made", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_1D)(device, desc, NULL, &made));
    put_value("width", width);
    done();
    CTX(UPDATE, CONTEXT2_UPDATE_SUBRESOURCE)(context, made, 0, NULL, texels, width * 4, 0);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, made, NULL, &view);
    CTX(PLAIN, CONTEXT2_GENERATE_MIPS)(context, view);
    desc[4] = 3;
    desc[5] = 0;
    desc[6] = CPU_READ;
    desc[7] = 0;
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_1D)(device, desc, NULL, &staging);
    CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, staging, made);
    for (level = 0; level < levels; level++) {
        show(" level", staging, level, 1, shrunk(width, level));
    }
    drop(staging);
    drop(view);
    drop(made);
}

/* 2x2 の R32_FLOAT の面から作る 1 つの画素: 正規でない答え、無限大の引き算、数でない値だけ。 */
static void odd(void) {
    static const DWORD FOURS[][4] = {
        {0x00000004, 0x00000008, 0, 0}, {0x00800000, 0, 0, 0}, {0x80800000, 0x80000001, 0, 0}, {0x7F800000, 0xFF800000, 0, 0}, {0x7FC00000, 0xFFC00000, 0x7F800001, 0xFFFFFFFF},
        {0x80000000, 0x80000000, 0x80000000, 0x80000000}, {0x7FC00000, 0x80000000, 0x80000000, 0x80000000}, {0x7F7FFFFF, 0x7F7FFFFF, 0, 0}, {0x3F800000, 0xBF800000, 0, 0},
        {0x7F7FFFFF, 0x7F7FFFFF, 0xFF7FFFFF, 0xFF7FFFFF},
    };
    static const PLANE FULL = {2, 2, 2, 1, 0x29, 1, 0, 0, BIND_SRV | BIND_RTV, 0, MISC_MIPS};
    DWORD i;
    for (i = 0; i < sizeof FOURS / sizeof FOURS[0]; i++) {
        void *made = plane(&FULL, NULL), *view = NULL, *staging;
        CTX(UPDATE, CONTEXT2_UPDATE_SUBRESOURCE)(context, made, 0, NULL, FOURS[i], 8, 0);
        SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, made, NULL, &view);
        CTX(PLAIN, CONTEXT2_GENERATE_MIPS)(context, view);
        staging = back(&FULL, made);
        show("odd", staging, 0, 2, 2);
        show("odd.small", staging, 1, 1, 1);
        drop(staging);
        drop(view);
        drop(made);
    }
}

/* 段の数 `levels` だけを見る 3 枚の見え方で縮めた、辺 `size` の全ての番の全ての画素。 */
static void strides(DWORD size, DWORD first, DWORD levels) {
    static DWORD texels[256];
    PLANE desc = {0, 0, 0, 3, 0x29, 1, 0, 0, BIND_SRV | BIND_RTV, 0, MISC_MIPS};
    DWORD words[6] = {0, 5, 0, 0, 0, 3}, all = chain(size, size), sub, i;
    void *made, *view = NULL, *staging;
    words[2] = first;
    words[3] = levels;
    desc.width = desc.height = size;
    made = plane(&desc, NULL);
    for (sub = 0; sub < 3 * all; sub++) {
        for (i = 0; i < 256; i++) {
            texels[i] = 0x3F800000 | (sub << 16) | (i << 8);
        }
        CTX(UPDATE, CONTEXT2_UPDATE_SUBRESOURCE)(context, made, sub, NULL, texels, size * 4, 0);
    }
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, made, words, &view);
    CTX(PLAIN, CONTEXT2_GENERATE_MIPS)(context, view);
    staging = back(&desc, made);
    put_value("strides", size);
    put_value("first", first);
    put_value("levels", levels);
    done();
    for (sub = 0; sub < 3 * all; sub++) {
        show("stride", staging, sub, shrunk(size, sub % all), shrunk(size, sub % all));
    }
    drop(staging);
    drop(view);
    drop(made);
}

/* 縮小した段の旗を受ける形。映像の 101 から 114 は、面の単位が無いので除く。 */
static void mipmade(void) {
    DWORD format;
    for (format = 1; format < 116; format += format == 100 ? 15 : 1) {
        const DWORD desc[11] = {8, 8, 0, 1, format, 1, 0, USAGE_DEFAULT, BIND_SRV | BIND_RTV, 0, MISC_MIPS};
        void *made = NULL;
        DWORD result = SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, desc, NULL, &made);
        put_value("mipmade", format);
        put_value("result", result);
        done();
        drop(made);
    }
}

void entry(void) {
    static const DWORD SIZES[][2] = {{2, 1}, {3, 1}, {4, 1}, {5, 1}, {6, 1}, {7, 1}, {9, 1}, {11, 1}, {1, 3}, {1, 5}, {2, 3}, {3, 3}, {5, 3}, {4, 3}};
    static const DWORD VIEWS[][6] = {
        {0, 5, 0, 0xFFFFFFFF, 0, 3}, {0, 5, 0, 2, 0, 3}, {0, 5, 0, 1, 0, 3}, {0, 5, 1, 2, 0, 3}, {0, 5, 0, 0xFFFFFFFF, 0, 1},
        {0, 5, 0, 0xFFFFFFFF, 0, 2}, {0, 5, 0, 0xFFFFFFFF, 1, 1}, {0, 5, 0, 0xFFFFFFFF, 1, 2}, {0, 5, 0, 0xFFFFFFFF, 2, 1}, {0, 5, 1, 2, 1, 1}, {0, 4, 0, 0xFFFFFFFF, 0, 0},
        {0, 4, 1, 2, 0, 0}, {0, 4, 0, 3, 0, 0},
    };
    static const DWORD LINES[][6] = {{0, 3, 0, 0xFFFFFFFF, 0, 2}, {0, 3, 0, 0xFFFFFFFF, 1, 1}, {0, 2, 0, 0xFFFFFFFF, 0, 0}, {0, 3, 1, 2, 0, 2}};
    static const DWORD DEEPS[][6] = {{0, 8, 0, 0xFFFFFFFF, 0, 0}, {0, 8, 1, 2, 0, 0}};
    static const DWORD CUBES[][6] = {{0, 9, 0, 0xFFFFFFFF, 0, 0}, {0, 5, 0, 0xFFFFFFFF, 0, 6}, {0, 5, 0, 0xFFFFFFFF, 2, 2}};
    static const DWORD ROUNDS[] = {0x02, 0x06, 0x0A, 0x0B, 0x0D, 0x10, 0x18, 0x1A, 0x1C, 0x1D, 0x1F, 0x22, 0x23, 0x25, 0x29, 0x31, 0x33, 0x36, 0x38, 0x3A, 0x3D, 0x3F, 0x41, 0x55, 0x56, 0x57, 0x58, 0x5B, 0x5D, 0x64, 0x73};
    const DWORD both = BIND_SRV | BIND_RTV;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11mips: start\r\n");
    open_device();
    for (i = 0; i < sizeof SIZES / sizeof SIZES[0]; i++) {
        weights(SIZES[i][0], SIZES[i][1]);
    }
    for (i = 0; i < sizeof VIEWS / sizeof VIEWS[0]; i++) {
        reach("flat", 1, 8, 3, 0x1C, 0x1C, VIEWS[i], both);
    }
    for (i = 0; i < sizeof LINES / sizeof LINES[0]; i++) {
        reach("line", 0, 8, 2, 0x1C, 0x1C, LINES[i], both);
    }
    for (i = 0; i < sizeof DEEPS / sizeof DEEPS[0]; i++) {
        reach("deep", 2, 8, 1, 0x1C, 0x1C, DEEPS[i], both);
    }
    for (i = 0; i < sizeof CUBES / sizeof CUBES[0]; i++) {
        reach("cube", 3, 4, 6, 0x1C, 0x1C, CUBES[i], both);
    }
    strides(8, 0, 2);
    strides(8, 0, 1);
    strides(8, 1, 2);
    reach("typeless", 1, 4, 1, 0x1B, 0x1C, VIEWS[10], both);
    reach("typeless.srgb", 1, 4, 1, 0x1B, 0x1D, VIEWS[10], both);
    reach("single.level", 1, 1, 1, 0x1C, 0x1C, VIEWS[10], both);
    for (i = 0; i < sizeof ROUNDS / sizeof ROUNDS[0]; i++) {
        rounded(16, 8, ROUNDS[i], 0);
    }
    rounded(16, 16, 0x29, 1);
    rounded(5, 3, 0x1C, 0);
    rounded(8, 8, 0x02, 1);
    rounded(7, 5, 0x29, 1);
    rounded(7, 1, 0x1D, 0);
    solid(8, 4, 8, 0x29);
    solid(5, 6, 3, 0x29);
    solid(4, 4, 1, 0x29);
    solid(1, 1, 7, 0x29);
    solid(8, 4, 8, 0x1C);
    solid(8, 4, 4, 0x1D);
    solid(8, 4, 4, 0x23);
    solid(8, 4, 4, 0x1F);
    ribbon(64, 0x29);
    ribbon(7, 0x29);
    ribbon(32, 0x1C);
    ribbon(32, 0x1D);
    odd();
    mipmade();
    put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
    put("\r\nd3d11mips: end\r\n");
    ExitProcess(42);
}
