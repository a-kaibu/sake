/*
 * Direct3D 11 の描画の答え (体験版 35b2 の Unity が使う Draw・DrawIndexed と版 4.0 のシェーダー)。
 *
 * - 画素シェーダーの命令の答えの語。
 * - 三角形の覆う画素、値の補間、範囲の端での切り方、向き。
 * - テクスチャの標本 (拡大・縮小・段・座標の折り返し)。
 * - 混ぜ方、書く要素、深さとステンシル、切り抜きの矩形。
 *
 * シェーダーは guest/d3d11draw_shaders.h。描いた先を staging へ写し、語かその畳んだ値 (FNV-1a) を書く。
 */
#include "d3d11paint.h"
#include "d3d11pick.h"

static void *numbers, *table;
static void *ps_pass, *ps_place, *ps_sample, *ps_level, *ps_ops;

/* 2 の `value` 乗と、2 を底とする対数。x87 の 64 ビットの仮数で求め、単精度に丸める。 */
static float power(float value) {
    float made;
    __asm__("flds %1; frndint; flds %1; fsub %%st(1), %%st; f2xm1; fld1; faddp; fscale; fstps %0; fstp %%st(0)" : "=m"(made) : "m"(value) : "st", "st(1)", "st(2)");
    return made;
}

static float logarithm(float value) {
    float made;
    __asm__("fld1; flds %1; fyl2x; fstps %0" : "=m"(made) : "m"(value) : "st", "st(1)");
    return made;
}

/* 描いた答えが、x87 の答えと 2 単位の中にあるか。正規の有限の値と答えだけを比べる。 */
static void near(TARGET *from, const DWORD *values, float (*exact)(float)) {
    TEXTURE2 copy = from->desc;
    MAPPED mapped;
    DWORD i, compared = 0, most = 0;
    void *read;
    copy.usage = USAGE_STAGING;
    copy.bind = 0;
    copy.cpu = CPU_READ;
    read = texture(&copy, NULL);
    CTX(PAIR_CALL, CONTEXT2_COPY_RESOURCE)(context, read, from->memory);
    must("map", CTX(MAP_CALL, CONTEXT2_MAP)(context, read, 0, 1, 0, &mapped));
    for (i = 0; i < 64 * 4; i++) {
        DWORD value = values[i], made = ((const DWORD *)mapped.data)[i], power_of_value = value >> 23 & 0xFF;
        union {
            DWORD word;
            float real;
        } in, exactly;
        in.word = value;
        /* 1 に近い値の対数は小さくなるほど粗いので、1 から離れた正の値だけを比べる。冪は -126 から 127 まで。 */
        if (exact == logarithm ? (value >> 31) != 0 || power_of_value == 0 || power_of_value == 0xFF || (value > 0x3F600000 && value < 0x3F900000) : power_of_value < 103 || (value & 0x7FFFFFFF) >= 0x42FC0000) {
            continue;
        }
        exactly.real = exact(in.real);
        compared++;
        value = exactly.word > made ? exactly.word - made : made - exactly.word;
        most = value > most ? value : most;
    }
    put_value("compared", compared);
    put_value("near", most <= 2);
    done();
    CTX(UNMAP_CALL, CONTEXT2_UNMAP)(context, read, 0);
    release(read);
}

static void operations(void) {
    static const DWORD SPECIAL[] = {
        0x00000000, 0x80000000, 0x3F800000, 0xBF800000, 0x3F000000, 0x3FC00000, 0x40200000, 0xBF000000, 0xC0200000, 0x00000001, 0x007FFFFF, 0x80400000,
        0x00800000, 0x7F7FFFFF, 0xFF7FFFFF, 0x7F800000, 0xFF800000, 0x7FC00000, 0x4F000000, 0xCF000000, 0x4F800000, 0x3F7FFFFF, 0x3F800001, 0x4B000001,
        0x42FE0000, 0x43000000, 0xC2FC0000, 0xC3160000, 0x40000000, 0x40800000, 0x3EAAAAAB, 0x40490FDB,
    };
    static DWORD values[64 * 4];
    DWORD i, number[4] = {0, 0, 0, 0};
    TARGET into = target(64, 1, FLOATS);
    for (i = 0; i < 64 * 4; i++) {
        /* 初めは決めた値、次は -8 から 8 の値、最後は 2 の -40 乗から 40 乗までの正の値。 */
        values[i] = i < 64 ? SPECIAL[(i + (i / 32) * (i % 4) * 5) % 32] : i < 160 ? ((next() & 1) << 31 | (0x3D000000 + next() % 0x04000000)) : 0x2B800000 + (next() << 5) % 0x28000000 + next() % 32;
    }
    update(table, values);
    use(ps_ops);
    for (i = 0; i <= 17; i++) {
        number[0] = i;
        update(numbers, number);
        clear(&into, 9, 9, 9, 9);
        whole(0.5f, 0, 0, 1, 1, 0, 0);
        put_value("op", i);
        if (i == 1 || i == 2) {
            near(&into, values, i == 1 ? power : logarithm);
        } else {
            show(" values", &into, 1);
        }
    }
    drop(&into);
}

static float place(DWORD range) { return ((float)(LONG)(next() % range) - (float)(range / 2)) / 256.0f; }

/* 表も裏も塗る状態を結び付ける。 */
static void *both_faces(void) {
    static const DWORD RASTER[10] = {3, 1, 0, 0, 0, 0, 1, 0, 0, 0};
    void *made = state(DEVICE3_CREATE_RASTERIZER_STATE, RASTER);
    CTX(ONE_CALL, CONTEXT2_RS_SET_STATE)(context, made);
    return made;
}

static void triangles(void) {
    DWORD i, k;
    void *both;
    TARGET into = target(16, 16, FLOATS);
    /* 大きな三角形の値と、その平面。 */
    use(ps_place);
    clear(&into, 0, 0, 0, 0);
    corner(0, -0.9f, 0.8f, 0.1f, 1, 0.25f, 0.5f, 3, 7);
    corner(1, 0.7f, 0.95f, 0.6f, 1, 0.75f, 0.125f, 5, 1);
    corner(2, 0.1f, -0.85f, 0.9f, 1, 0.1f, 0.9f, 2, 4);
    draw(3);
    show("place", &into, 1);
    use(ps_pass);
    clear(&into, 0, 0, 0, 0);
    draw(3);
    show("values", &into, 1);
    clear(&into, 0, 0, 0, 0);
    corner(1, 1.4f, 1.9f, 1.2f, 2, 0.75f, 0.125f, 5, 1);
    corner(2, 0.3f, -2.55f, 2.7f, 3, 0.1f, 0.9f, 2, 4);
    draw(3);
    show("perspective", &into, 1);
    use(ps_place);
    clear(&into, 0, 0, 0, 0);
    draw(3);
    show("perspective.place", &into, 1);
    drop(&into);
    into = target(12, 12, FLOATS);
    both = both_faces();
    for (i = 0; i < 12; i++) {
        /* 0 から 3 は範囲の中、4 から 7 は端を越え、8 から 11 は奥行きも変わる。 */
        for (k = 0; k < 3; k++) {
            float w = i < 8 ? 1.0f : (float)(1 + next() % 5) / 2;
            DWORD range = i < 4 ? 512 : 1536;
            float x = place(range), y = place(range), z = i < 8 ? 0.5f : place(512) + 0.5f;
            corner(k, x * w, y * w, z * w, w, place(1024), place(1024), place(1024), place(1024));
        }
        put_value("triangle", i);
        use(ps_pass);
        clear(&into, 0, 0, 0, 0);
        draw(3);
        show(" values", &into, 1);
        use(ps_place);
        clear(&into, 0, 0, 0, 0);
        draw(3);
        show(" place", &into, 0);
    }
    CTX(ONE_CALL, CONTEXT2_RS_SET_STATE)(context, NULL);
    release(both);
    drop(&into);
    into = target(8, 8, FLOATS);
    /* 端を越える三角形。左・上・手前。 */
    for (i = 0; i < 3; i++) {
        corner(0, -0.5f, 0.6f, 0.5f, 1, 0, 0, 1, 2);
        corner(1, 0.8f, 0.3f, 0.25f, 1, 1, 0, 3, 5);
        corner(2, 0.2f, -0.7f, 0.75f, 1, 0, 1, 7, 4);
        corners[i == 2 ? 1 : 0].place[i] = i == 0 ? -2.0f : i == 1 ? 1.75f : -0.5f;
        put_value("cut", i);
        use(ps_pass);
        clear(&into, 0, 0, 0, 0);
        draw(3);
        show(" values", &into, 1);
        use(ps_place);
        clear(&into, 0, 0, 0, 0);
        draw(3);
        show(" place", &into, 1);
    }
    /* 時計回り・反時計回りの三角形を、塗らない向きごとに描く。 */
    for (i = 0; i < 6; i++) {
        DWORD raster[10] = {3, 1 + i % 3, i / 3, 0, 0, 0, 1, 0, 0, 0};
        void *made = state(DEVICE3_CREATE_RASTERIZER_STATE, raster);
        CTX(ONE_CALL, CONTEXT2_RS_SET_STATE)(context, made);
        clear(&into, 0, 0, 0, 0);
        corner(0, -1, 1, 0.5f, 1, 1, 1, 1, 1);
        corner(1, 0, 1, 0.5f, 1, 1, 1, 1, 1);
        corner(2, -1, -1, 0.5f, 1, 1, 1, 1, 1);
        corner(3, 0, 1, 0.5f, 1, 2, 2, 2, 2);
        corner(4, 0, -1, 0.5f, 1, 2, 2, 2, 2);
        corner(5, 1, 1, 0.5f, 1, 2, 2, 2, 2);
        use(ps_pass);
        draw(6);
        put_value("cull", i);
        show(" values", &into, 0);
        CTX(ONE_CALL, CONTEXT2_RS_SET_STATE)(context, NULL);
        release(made);
    }
    {
        /* 切り抜きの矩形と、手前と奥で切らない描き方。 */
        static const LONG RECT4[4] = {2, 3, 7, 5};
        DWORD raster[10] = {3, 1, 0, 0, 0, 0, 1, 1, 0, 0};
        void *made = state(DEVICE3_CREATE_RASTERIZER_STATE, raster);
        CTX(ONE_CALL, CONTEXT2_RS_SET_STATE)(context, made);
        CTX(RECTS_CALL, CONTEXT2_RS_SET_SCISSOR_RECTS)(context, 1, RECT4);
        clear(&into, 0, 0, 0, 0);
        whole(0.5f, 0, 0, 1, 1, 0, 0);
        show("scissor", &into, 0);
        release(made);
        raster[6] = 0;
        raster[7] = 0;
        made = state(DEVICE3_CREATE_RASTERIZER_STATE, raster);
        CTX(ONE_CALL, CONTEXT2_RS_SET_STATE)(context, made);
        use(ps_place);
        clear(&into, 0, 0, 0, 0);
        whole(1.5f, 0, 0, 1, 1, 0, 0);
        show("unclipped", &into, 0);
        CTX(ONE_CALL, CONTEXT2_RS_SET_STATE)(context, NULL);
        release(made);
    }
    drop(&into);
}

static void samples(void) {
    static const DWORD FORMATS[] = {BYTES, HALVES, ALPHA, SMALL_REAL};
    static unsigned char texels[16 * 16 * 4 * 2];
    static const DWORD MODES[][3] = {{0x15, 3, 3}, {0x15, 1, 2}, {0x15, 4, 3}, {0x15, 5, 3}, {0x14, 3, 1}, {0, 1, 1}, {0, 3, 2}, {0x10, 1, 1}, {0x01, 1, 1}, {0x15, 1, 1}};
    DWORD i, k;
    TARGET into = target(16, 16, FLOATS);
    for (i = 0; i < sizeof texels; i++) {
        texels[i] = (unsigned char)next();
    }
    for (k = 0; k < 4 * 16 * 16 * 4 / 4; k += 4) {
        /* SMALL_REAL の読む初めの 256 語は、0 から 2 の値にする。 */
        *(DWORD *)(texels + 1024 + k) = 0x3E000000 + next() % 0x02000000;
    }
    for (i = 0; i < MANY(FORMATS); i++) {
        TEXTURE2 desc = {16, 8, 5, 1, FORMATS[i], 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
        DWORD size = FORMATS[i] == HALVES ? 2 : FORMATS[i] == ALPHA ? 1 : 4;
        INITIAL data[5];
        void *made, *view = NULL, *used;
        for (k = 0; k < 5; k++) {
            data[k].memory = texels + (FORMATS[i] == SMALL_REAL ? 1024 : 0) + k * 64;
            data[k].pitch = (16 >> k) * size;
            data[k].slice = 0;
        }
        made = texture(&desc, data);
        must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, made, NULL, &view));
        CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &view);
        for (k = 0; k < MANY(MODES); k++) {
            used = sampler(MODES[k][0], MODES[k][1], MODES[k][2], 0, 1, 0, 1000);
            put_value("format", FORMATS[i]);
            put_value("filter", MODES[k][0]);
            put_value("u", MODES[k][1]);
            put_value("v", MODES[k][2]);
            done();
            use(ps_sample);
            clear(&into, 9, 9, 9, 9);
            whole(0.5f, -0.3f, -0.2f, 0.6f, 1.3f, 0, 0);
            show(" near", &into, i == 0 && k < 2);
            clear(&into, 9, 9, 9, 9);
            whole(0.5f, 0.1f, 0.2f, 1.7f, 5.3f, 0, 0);
            show(" far", &into, i == 0 && k == 9);
            clear(&into, 9, 9, 9, 9);
            corner(0, -1, 1, 0.5f, 1, 0, 0, 0, 0);
            corner(1, 3, 3, 0.5f, 3, 4, 0.3f, 0, 0);
            corner(2, -1, -1, 0.5f, 1, 0.2f, 3, 0, 0);
            draw(3);
            show(" slanted", &into, i == 0 && k == 9);
            use(ps_level);
            clear(&into, 9, 9, 9, 9);
            corner(0, -1, 1, 0.5f, 1, 0, 0, -1, 0);
            corner(1, 3, 1, 0.5f, 1, 2, 0, 11, 0);
            corner(2, -1, -3, 0.5f, 1, 0, 2, -1, 0);
            draw(3);
            show(" level", &into, i == 0 && k == 9);
            release(used);
        }
        used = sampler(0x15, 1, 1, 0.6f, 1, 1, 3);
        use(ps_sample);
        clear(&into, 9, 9, 9, 9);
        whole(0.5f, 0.1f, 0.2f, 1.7f, 5.3f, 0, 0);
        show("bias", &into, 0);
        release(used);
        release(view);
        release(made);
    }
    drop(&into);
}

/* 段の番号を値に持つテクスチャを、画素の組ごとに違う傾きで標本し、選んだ段を読む。 */
static void levels(void) {
    static float texels[256 * 256];
    TEXTURE2 desc = {256, 256, 9, 1, SMALL_REAL, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    TARGET into = target(128, 8, SMALL_REAL);
    void *made = texture(&desc, NULL), *view = NULL, *used = sampler(0x15, 1, 1, 0, 1, 0, 1000);
    DWORD i, k, level;
    for (level = 0; level < 9; level++) {
        for (i = 0; i < (256u >> level) * (256u >> level); i++) {
            texels[i] = (float)level;
        }
        CTX(UPDATE_CALL, CONTEXT2_UPDATE_SUBRESOURCE)(context, made, level, NULL, texels, (256 >> level) * 4, 0);
    }
    must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, made, NULL, &view));
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &view);
    use(ps_sample);
    clear(&into, 9, 9, 9, 9);
    for (i = 0; i < 64 * 4; i += 8) {
        for (k = 0; k < 8; k++) {
            /* 初めの半分は横だけ、残りは四つの傾き。 */
            float left = (float)((i + k) % 64) / 32 - 1, top = 1 - (float)((i + k) / 64) / 2, scale = (float)(1 << next() % 8) / 256 / 65536;
            float ux = (float)(65536 + next() % 65536) * scale, vx = i < 128 ? 0 : (float)(next() % 131072) * scale;
            float uy = i < 128 ? 0 : (float)(next() % 131072) * scale, vy = i < 128 ? 0 : (float)(next() % 131072) * scale;
            DWORD at = k * 6;
            corner(at, left, top, 0.5f, 1, 0, 0, 0, 0);
            corner(at + 1, left + 1.0f / 32, top, 0.5f, 1, ux * 2, vx * 2, 0, 0);
            corner(at + 2, left, top - 0.5f, 0.5f, 1, uy * 2, vy * 2, 0, 0);
            corners[at + 3] = corners[at + 2];
            corners[at + 4] = corners[at + 1];
            corner(at + 5, left + 1.0f / 32, top - 0.5f, 0.5f, 1, (ux + uy) * 2, (vx + vy) * 2, 0, 0);
        }
        draw(48);
    }
    show("levels", &into, 1);
    release(used);
    release(view);
    release(made);
    drop(&into);
}

static void blends(void) {
    static const DWORD MIXES[][7] = {
        /* 混ぜるか・色の元・先・演算・アルファの元・先・演算 */
        {0, 2, 1, 1, 2, 1, 1}, {1, 5, 6, 1, 5, 6, 1}, {1, 2, 6, 1, 2, 6, 1}, {1, 2, 2, 1, 2, 2, 1}, {1, 9, 1, 1, 7, 1, 1}, {1, 1, 3, 1, 1, 5, 1}, {1, 10, 2, 1, 8, 2, 1},
        {1, 7, 8, 1, 2, 1, 1}, {1, 4, 10, 1, 6, 8, 1}, {1, 11, 2, 1, 11, 2, 1}, {1, 14, 15, 1, 14, 15, 1}, {1, 2, 2, 2, 2, 2, 2}, {1, 2, 2, 3, 2, 2, 3}, {1, 2, 2, 4, 2, 2, 4},
        {1, 2, 2, 5, 2, 2, 5}, {1, 5, 2, 2, 5, 1, 3}, {1, 5, 1, 1, 1, 2, 1},
    };
    static const DWORD FORMATS[] = {BYTES, 0x57, FLOATS};
    static const float FACTOR[4] = {0.3f, 0.6f, 0.9f, 0.45f};
    DWORD i, k, f;
    for (f = 0; f < MANY(FORMATS); f++) {
        TARGET into = target(16, 16, FORMATS[f]);
        use(ps_pass);
        put_value("format", FORMATS[f]);
        done();
        /* 単精度の面は混ぜない。 */
        for (i = 0; i < (f == 2 ? 1 : MANY(MIXES)); i++) {
            DWORD desc[66];
            void *made;
            fill(desc, sizeof desc, 0);
            for (k = 0; k < 7; k++) {
                desc[2 + k] = MIXES[i][k];
            }
            desc[9] = 15;
            /* 先の色は横に、元の色は縦と横に変える。 */
            CTX(BLEND_CALL, CONTEXT2_OM_SET_BLEND_STATE)(context, NULL, NULL, 0xFFFFFFFF);
            clear(&into, 0, 0, 0, 0);
            corner(0, -1, 1, 0.5f, 1, 0, 1, 0.2f, 0);
            corner(1, 3, 1, 0.5f, 1, 2, 0.2f, 0.7f, 1.6f);
            corner(2, -1, -3, 0.5f, 1, 0.1f, 0.3f, 1.4f, 1.2f);
            draw(3);
            made = state(DEVICE3_CREATE_BLEND_STATE, desc);
            CTX(BLEND_CALL, CONTEXT2_OM_SET_BLEND_STATE)(context, made, FACTOR, 0xFFFFFFFF);
            corner(0, -1, 1, 0.25f, 1, 0.9f, 0.05f, 0.4f, 1.1f);
            corner(1, 3, 1, 0.25f, 1, -0.2f, 1.5f, 0.6f, 0.8f);
            corner(2, -1, -3, 0.25f, 1, 0.3f, 0.7f, 1.9f, -0.9f);
            draw(3);
            put_value("mix", i);
            show(" pixels", &into, (f == 0 && i < 2) || i == 1);
            CTX(BLEND_CALL, CONTEXT2_OM_SET_BLEND_STATE)(context, NULL, NULL, 0xFFFFFFFF);
            release(made);
        }
        for (i = 0; i < 16; i++) {
            DWORD desc[66];
            void *made;
            fill(desc, sizeof desc, 0);
            desc[3] = desc[6] = 2;
            desc[4] = desc[5] = desc[7] = desc[8] = 1;
            desc[9] = i;
            made = state(DEVICE3_CREATE_BLEND_STATE, desc);
            CTX(BLEND_CALL, CONTEXT2_OM_SET_BLEND_STATE)(context, made, NULL, 0xFFFFFFFF);
            clear(&into, 0.2f, 0.4f, 0.6f, 0.8f);
            whole(0.5f, 0.9f, 0.7f, 0.5f, 0.3f, 0.1f, 1);
            put_value("mask", i);
            show(" pixels", &into, 0);
            CTX(BLEND_CALL, CONTEXT2_OM_SET_BLEND_STATE)(context, NULL, NULL, 0xFFFFFFFF);
            release(made);
        }
        drop(&into);
    }
}

static void depths(void) {
    TEXTURE2 deep = {8, 8, 1, 1, DEEP, 1, 0, USAGE_DEFAULT, BIND_DSV, 0, 0};
    DWORD i;
    TARGET into = target(8, 8, BYTES);
    use(ps_pass);
    for (i = 0; i < 8; i++) {
        /* 比べ方を一つずつ。書くのは初めの四つ。 */
        DWORD desc[13] = {1, i < 4, 1 + i, 0, 0xFFFF, 1, 1, 1, 8, 1, 1, 1, 8};
        void *made = state(DEVICE3_CREATE_DEPTH_STENCIL_STATE, desc);
        clear(&into, 0, 0, 0, 0);
        CTX(CLEAR_DEPTH, CONTEXT2_CLEAR_DEPTH_STENCIL_VIEW)(context, into.deep_view, 3, 0.5f, 0x5A);
        CTX(DEPTH_CALL, CONTEXT2_OM_SET_DEPTH_STENCIL_STATE)(context, made, 0);
        corner(0, -1, 1, 0.1f, 1, 1, 0.5f, 0.25f, 1);
        corner(1, 3, 1, 1.7f, 1, 1, 0.5f, 0.25f, 1);
        corner(2, -1, -3, 0.1f, 1, 1, 0.5f, 0.25f, 1);
        draw(3);
        whole(0.5f, 0.5f, 0.5f, 0.5f, 0.5f, 0.75f, 0.5f);
        put_value("compare", 1 + i);
        show(" pixels", &into, 0);
        show_memory(" depth", into.deep, &deep, i == 1);
        CTX(DEPTH_CALL, CONTEXT2_OM_SET_DEPTH_STENCIL_STATE)(context, NULL, 0);
        release(made);
    }
    for (i = 0; i < 24; i++) {
        /* ステンシルの書き方を、比べて落ちる・深さで落ちる・通るの順に一つずつ。 */
        DWORD act = 1 + i % 8, slot = i / 8;
        DWORD desc[13] = {1, 1, 2, 1, 0x3FF0, 1, 1, 1, slot == 0 ? 1 : 8, 1, 1, 1, 3};
        void *made, *both;
        desc[5 + slot] = act;
        desc[9 + slot] = 1 + (i + 3) % 8;
        made = state(DEVICE3_CREATE_DEPTH_STENCIL_STATE, desc);
        clear(&into, 0, 0, 0, 0);
        CTX(CLEAR_DEPTH, CONTEXT2_CLEAR_DEPTH_STENCIL_VIEW)(context, into.deep_view, 3, 0.5f, i % 3 == 0 ? 0xFF : i % 3 == 1 ? 0 : 0x37);
        CTX(DEPTH_CALL, CONTEXT2_OM_SET_DEPTH_STENCIL_STATE)(context, made, 0x2C);
        corner(0, -1, 1, slot == 1 ? 0.75f : 0.25f, 1, 1, 0.5f, 0.25f, 1);
        corner(1, 0, 1, slot == 1 ? 0.75f : 0.25f, 1, 1, 0.5f, 0.25f, 1);
        corner(2, -1, -1, slot == 1 ? 0.75f : 0.25f, 1, 1, 0.5f, 0.25f, 1);
        corner(3, 1, 1, slot == 1 ? 0.75f : 0.25f, 1, 0.5f, 0.5f, 0.25f, 1);
        corner(4, 0, 1, slot == 1 ? 0.75f : 0.25f, 1, 0.5f, 0.5f, 0.25f, 1);
        corner(5, 1, -1, slot == 1 ? 0.75f : 0.25f, 1, 0.5f, 0.5f, 0.25f, 1);
        both = both_faces();
        draw(6);
        CTX(ONE_CALL, CONTEXT2_RS_SET_STATE)(context, NULL);
        release(both);
        put_value("stencil", i);
        show(" pixels", &into, 0);
        show_memory(" depth", into.deep, &deep, 0);
        CTX(DEPTH_CALL, CONTEXT2_OM_SET_DEPTH_STENCIL_STATE)(context, NULL, 0);
        release(made);
    }
    drop(&into);
}

/* 番号で引く頂点と、線・点・帯の並べ方。 */
static void shapes(void) {
    static const unsigned short INDICES[] = {9, 9, 0, 1, 2, 2, 1, 3};
    static const DWORD LONGS[] = {0, 1, 2, 2, 1, 3, 0, 0};
    DWORD i;
    void *halves = buffer(sizeof INDICES, BIND_IB), *longs = buffer(sizeof LONGS, BIND_IB);
    TARGET into = target(8, 8, FLOATS);
    use(ps_pass);
    update(halves, INDICES);
    update(longs, LONGS);
    for (i = 0; i < 8; i++) {
        corner(i, (i & 1) ? 0.9f : -0.8f, (i & 2) ? -0.7f : 0.6f, 0.5f, 1, (float)i, (float)(i * i), 1, 2);
    }
    update(vertices, corners);
    CTX(INDICES_CALL, CONTEXT2_IA_SET_INDEX_BUFFER)(context, halves, 0x39, 0);
    clear(&into, 0, 0, 0, 0);
    CTX(INDEXED_CALL, CONTEXT2_DRAW_INDEXED)(context, 6, 2, 0);
    show("indexed", &into, 1);
    clear(&into, 0, 0, 0, 0);
    CTX(INDEXED_CALL, CONTEXT2_DRAW_INDEXED)(context, 6, 2, 4);
    show("indexed.base", &into, 0);
    CTX(INDICES_CALL, CONTEXT2_IA_SET_INDEX_BUFFER)(context, halves, 0x39, 4);
    clear(&into, 0, 0, 0, 0);
    CTX(INDEXED_CALL, CONTEXT2_DRAW_INDEXED)(context, 6, 0, 0);
    show("indexed.offset", &into, 0);
    CTX(INDICES_CALL, CONTEXT2_IA_SET_INDEX_BUFFER)(context, longs, 0x2A, 0);
    clear(&into, 0, 0, 0, 0);
    CTX(INDEXED_CALL, CONTEXT2_DRAW_INDEXED)(context, 6, 0, 0);
    show("indexed.long", &into, 0);
    clear(&into, 0, 0, 0, 0);
    CTX(INDEXED_CALL, CONTEXT2_DRAW_INDEXED)(context, 5, 0, 0);
    show("indexed.five", &into, 0);
    CTX(NUMBER_CALL, CONTEXT2_IA_SET_PRIMITIVE_TOPOLOGY)(context, 5);
    clear(&into, 0, 0, 0, 0);
    CTX(DRAW_CALL, CONTEXT2_DRAW)(context, 4, 0);
    show("strip", &into, 0);
    CTX(NUMBER_CALL, CONTEXT2_IA_SET_PRIMITIVE_TOPOLOGY)(context, 4);
    drop(&into);
    release(halves);
    release(longs);
}

void entry(void) {
    void *constants[2];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11draw: start\r\n");
    open_paint();
    ps_pass = shader(PS_PASS, sizeof PS_PASS);
    ps_place = shader(PS_PLACE, sizeof PS_PLACE);
    ps_sample = shader(PS_SAMPLE, sizeof PS_SAMPLE);
    ps_level = shader(PS_LEVEL, sizeof PS_LEVEL);
    ps_ops = shader(PS_OPS, sizeof PS_OPS);
    constants[0] = numbers = buffer(16, BIND_CB);
    constants[1] = table = buffer(64 * 16, BIND_CB);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_CONSTANT_BUFFERS)(context, 0, 2, constants);
    operations();
    triangles();
    samples();
    levels();
    blends();
    depths();
    shapes();
    put("d3d11draw: end\r\n");
    ExitProcess(42);
}
