/*
 * Direct3D 11 の描く先が、テクスチャの枚の並び・立方体の面・立体の奥行き・縮小した段のときの書き込みの答え。
 * 一つの描画は見え方の最初の枚 (立体は最初の奥行き) だけに書くかを、全ての番を読んで確かめる。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

enum { RGBA8 = 28, DEEP_REAL = 40, DEEP_TYPELESS = 39 };
enum { RTV_ARRAY = 5, RTV_VOLUME = 8, DSV_ARRAY = 4 };

typedef struct {
    DWORD width, height, depth, mips, format, usage, bind, cpu, misc;
} TEXTURE3;

static void *paint_white;

/* 番ごとに違う値で始まる `width`×`height` の語を `memory` に置く。 */
static void seeded(DWORD *memory, DWORD width, DWORD height, DWORD sub) {
    DWORD x, y;
    for (y = 0; y < height; y++) {
        for (x = 0; x < width; x++) {
            memory[y * width + x] = 0x01000000u * (sub + 1) + y * 16 + x;
        }
    }
}

static DWORD hash_of(const unsigned char *data, DWORD row, DWORD width, DWORD height) {
    DWORD hash = 2166136261u, x, y;
    for (y = 0; y < height; y++) {
        const DWORD *line_ = (const DWORD *)(data + y * row);
        for (x = 0; x < width; x++) {
            hash = (hash ^ line_[x]) * 16777619u;
        }
    }
    return hash;
}

/* 枚の並び (`layers` 枚、`mips` 段) の全ての番の中身の畳んだ値を書く。 */
static void layers_of(const char *name, void *memory, const TEXTURE2 *desc) {
    TEXTURE2 copy = *desc;
    void *read;
    DWORD sub;
    copy.usage = USAGE_STAGING;
    copy.bind = 0;
    copy.cpu = CPU_READ;
    copy.misc = 0;
    read = texture(&copy, NULL);
    CTX(PAIR_CALL, CONTEXT2_COPY_RESOURCE)(context, read, memory);
    put(name);
    for (sub = 0; sub < desc->array * desc->mips; sub++) {
        DWORD level = sub % desc->mips, width = desc->width >> level, height = desc->height >> level;
        MAPPED mapped;
        must("map", CTX(MAP_CALL, CONTEXT2_MAP)(context, read, sub, 1, 0, &mapped));
        put(" ");
        put_hex(hash_of(mapped.data, mapped.row, width, height));
        CTX(UNMAP_CALL, CONTEXT2_UNMAP)(context, read, sub);
    }
    done();
    release(read);
}

static void viewport_of(DWORD width, DWORD height) {
    float view[6] = {0, 0, (float)width, (float)height, 0, 1};
    CTX(RECTS_CALL, CONTEXT2_RS_SET_VIEWPORTS)(context, 1, view);
}

/* 左上の半分を覆う三角形を、奥行き `z` で描く。 */
static void half(float z) {
    corner(0, -1, 1, z, 1, 0, 0, 0, 0);
    corner(1, 1, 1, z, 1, 1, 0, 0, 0);
    corner(2, -1, -1, z, 1, 0, 1, 0, 0);
    draw(3);
}

static void color_array(const char *name, DWORD mips, DWORD misc, DWORD layers, DWORD mip, DWORD first, DWORD count) {
    static DWORD memory[16][64];
    TEXTURE2 desc = {8, 8, 0, 0, RGBA8, 1, 0, USAGE_DEFAULT, BIND_RTV, 0, 0};
    INITIAL data[16];
    DWORD view_desc[5] = {RGBA8, RTV_ARRAY, 0, 0, 0};
    void *made, *view = NULL;
    DWORD sub;
    desc.mips = mips;
    desc.array = layers;
    desc.misc = misc;
    view_desc[2] = mip;
    view_desc[3] = first;
    view_desc[4] = count;
    for (sub = 0; sub < layers * mips; sub++) {
        DWORD level = sub % mips, width = 8 >> level, height = 8 >> level;
        seeded(memory[sub], width, height, sub);
        data[sub].memory = memory[sub];
        data[sub].pitch = width * 4;
        data[sub].slice = 0;
    }
    made = texture(&desc, data);
    must(name, DEV(MAKE_VIEW, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, made, view_desc, &view));
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &view, NULL);
    viewport_of(8 >> mip, 8 >> mip);
    half(0.5f);
    layers_of(name, made, &desc);
    release(view);
    release(made);
}

static void volume(const char *name, DWORD mips, DWORD mip, DWORD first, DWORD count) {
    static DWORD memory[4][256];
    TEXTURE3 desc = {8, 8, 4, 0, RGBA8, USAGE_DEFAULT, BIND_RTV, 0, 0};
    INITIAL data[4];
    DWORD view_desc[5] = {RGBA8, RTV_VOLUME, 0, 0, 0};
    void *made = NULL, *view = NULL, *read = NULL;
    DWORD level, z, sub;
    desc.mips = mips;
    view_desc[2] = mip;
    view_desc[3] = first;
    view_desc[4] = count;
    for (sub = 0; sub < mips; sub++) {
        DWORD width = 8 >> sub, height = 8 >> sub, deep = 4 >> sub ? 4 >> sub : 1;
        for (z = 0; z < deep; z++) {
            seeded(memory[sub] + z * width * height, width, height, sub * 4 + z);
        }
        data[sub].memory = memory[sub];
        data[sub].pitch = width * 4;
        data[sub].slice = width * height * 4;
    }
    must("texture3d", DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_3D)(device, &desc, data, &made));
    must(name, DEV(MAKE_VIEW, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, made, view_desc, &view));
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &view, NULL);
    viewport_of(8 >> mip, 8 >> mip);
    half(0.5f);
    desc.usage = USAGE_STAGING;
    desc.bind = 0;
    desc.cpu = CPU_READ;
    must("staging", DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_3D)(device, &desc, NULL, &read));
    CTX(PAIR_CALL, CONTEXT2_COPY_RESOURCE)(context, read, made);
    put(name);
    for (level = 0; level < mips; level++) {
        MAPPED mapped;
        DWORD width = 8 >> level, height = 8 >> level, deep = 4 >> level ? 4 >> level : 1;
        must("map", CTX(MAP_CALL, CONTEXT2_MAP)(context, read, level, 1, 0, &mapped));
        for (z = 0; z < deep; z++) {
            put(" ");
            put_hex(hash_of((const unsigned char *)mapped.data + z * mapped.depth, mapped.row, width, height));
        }
        CTX(UNMAP_CALL, CONTEXT2_UNMAP)(context, read, level);
    }
    done();
    release(view);
    release(read);
    release(made);
}

/* 色の面は枚の並びの `color` 枚目、深さの面は枚の並びの `deep` 枚目。深さと色を二度の描画で確かめる。 */
static void depth_array(const char *name, DWORD color, DWORD deep) {
    static DWORD memory[4][64];
    TEXTURE2 desc = {8, 8, 1, 3, RGBA8, 1, 0, USAGE_DEFAULT, BIND_RTV, 0, 0};
    TEXTURE2 back = {8, 8, 1, 3, DEEP_TYPELESS, 1, 0, USAGE_DEFAULT, BIND_DSV, 0, 0};
    INITIAL data[3];
    DWORD rtv_desc[5] = {RGBA8, RTV_ARRAY, 0, 0, 2};
    DWORD dsv_desc[6] = {DEEP_REAL, DSV_ARRAY, 0, 0, 0, 2};
    void *made, *behind, *rtv = NULL, *dsv = NULL;
    DWORD sub;
    rtv_desc[3] = color;
    dsv_desc[4] = deep;
    for (sub = 0; sub < 3; sub++) {
        seeded(memory[sub], 8, 8, sub);
        data[sub].memory = memory[sub];
        data[sub].pitch = 32;
        data[sub].slice = 0;
    }
    made = texture(&desc, data);
    behind = texture(&back, NULL);
    must("rtv", DEV(MAKE_VIEW, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, made, rtv_desc, &rtv));
    must("dsv", DEV(MAKE_VIEW, DEVICE3_CREATE_DEPTH_STENCIL_VIEW)(device, behind, dsv_desc, &dsv));
    CTX(CLEAR_DEPTH, CONTEXT2_CLEAR_DEPTH_STENCIL_VIEW)(context, dsv, 1, 1.0f, 0);
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &rtv, dsv);
    viewport_of(8, 8);
    half(0.25f);
    /* 奥の面は、書いた深さの後ろなので隠れる。 */
    whole(0.75f, 0, 0, 1, 1, 0, 0);
    layers_of(name, made, &desc);
    layers_of(name, behind, &back);
    release(rtv);
    release(dsv);
    release(made);
    release(behind);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11layers: start\r\n");
    open_paint();
    paint_white = shader(PS_PLACE, sizeof PS_PLACE);
    use(paint_white);
    color_array("second", 1, 0, 3, 0, 1, 1);
    color_array("from_one", 1, 0, 3, 0, 1, 2);
    color_array("all", 1, 0, 3, 0, 0, 3);
    color_array("mip_of_third", 3, 0, 3, 1, 2, 1);
    color_array("face_four", 1, 4, 6, 0, 4, 1);
    color_array("faces_from_two", 1, 4, 6, 0, 2, 4);
    volume("slice_two", 1, 0, 2, 1);
    volume("slices_from_one", 1, 0, 1, 3);
    volume("mip_slice", 3, 1, 1, 1);
    depth_array("depth", 0, 1);
    depth_array("swapped", 1, 0);
    put("d3d11layers: end\r\n");
    ExitProcess(42);
}
