/*
 * Direct3D 11.1 の状態の物と、文脈の外殻・領域・形のシェーダの口 (体験版 35b2 の Unity)。
 *
 * - CreateBlendState1・CreateRasterizerState1 と、版 0 の説明で作った物が同じ物になるか、両方の GetDesc。
 * - 縁を使わない標本の取り方の縁の色、比べる標本の取り方。
 * - HS・DS・GS の口への NULL のシェーダと、シェーダの資源。描く先にした資源を外すか。
 * - 正しい範囲と誤った範囲を並べた RSSetViewports。
 */
#include "d3d11.h"

typedef struct {
    DWORD width, height, mips, array, format, samples, quality, usage, bind, cpu, misc;
} TEXTURE2;

typedef void(WINAPI *PLAIN_CALL)(void *context);
typedef void(WINAPI *SLOTS_CALL)(void *context, DWORD first, DWORD many, void **objects);
typedef void(WINAPI *TARGETS_CALL)(void *context, DWORD many, void **targets, void *depth);
typedef void(WINAPI *RECTS_CALL)(void *context, DWORD many, const void *rects);
typedef void(WINAPI *RECTS_TAKE)(void *context, DWORD *many, void *rects);
typedef void(WINAPI *SHADER_CALL)(void *context, void *shader, void **classes, DWORD many);

#define CTX(type, slot) SLOT(type, context, slot)

static DWORD desc[96];

/* 混ぜ方の説明の RenderTargetWriteMask は 1 バイトで、語の残りは決まらない詰め物なので 0 にする。 */
static void show_blend(const char *name, void *object, DWORD slot, DWORD words, DWORD target) {
    DWORD i;
    fill(desc, sizeof desc, 0xCC);
    SLOT(DESC, object, slot)(object, desc);
    for (i = 0; i < 8; i++) {
        desc[1 + (i + 1) * target] &= 0xFF;
    }
    put(name);
    put_words(desc, words + 1);
    done();
}

/* 状態を作り、答えと、`like` と同じ物かを書く。 */
static void *state(const char *name, DWORD slot, const DWORD *words, void *like) {
    void *made = (void *)0x11;
    DWORD answer = SLOT(MAKE, device, slot)(device, words, &made);
    put(name);
    put_value("hr", answer);
    if (answer != 0) {
        put_value("out", (DWORD)made);
        done();
        return NULL;
    }
    put_value("same", made == like);
    put_value("count", count(made));
    done();
    return made;
}

static void show(const char *name, void *object, DWORD slot, DWORD words) {
    fill(desc, sizeof desc, 0xCC);
    SLOT(DESC, object, slot)(object, desc);
    put(name);
    put_words(desc, words + 1);
    done();
}

static void release(void *object) {
    if (object != NULL) {
        SLOT(COUNT, object, RELEASE)(object);
    }
}

static void blends(void) {
    static DWORD old[66], new[82];
    void *first, *second;
    DWORD i;
    for (i = 0; i < 8; i++) {
        DWORD *plain = old + 2 + i * 8, *logic = new + 2 + i * 10;
        plain[0] = 1;
        plain[1] = 5;
        plain[2] = 6;
        plain[3] = plain[6] = 1;
        plain[4] = 2;
        plain[5] = 1;
        plain[7] = 15;
        logic[0] = 1;
        logic[2] = 5;
        logic[3] = 6;
        logic[4] = logic[7] = 1;
        logic[5] = 2;
        logic[6] = 1;
        logic[8] = 4;
        logic[9] = 15;
    }
    first = state("blend", DEVICE3_CREATE_BLEND_STATE, old, NULL);
    second = state("blend1", DEVICE3_CREATE_BLEND_STATE1, new, first);
    show_blend("blend.desc", second, BLEND_STATE1_GET_DESC, 66, 8);
    show_blend("blend.desc1", first, BLEND_STATE1_GET_DESC1, 82, 10);
    release(second);
    new[10] = 9;
    second = state("blend1.unused_logic", DEVICE3_CREATE_BLEND_STATE1, new, first);
    release(second);
    new[11] = 0x1F;
    release(state("blend1.mask", DEVICE3_CREATE_BLEND_STATE1, new, first));
    new[11] = 0x7;
    second = state("blend1.other", DEVICE3_CREATE_BLEND_STATE1, new, first);
    show_blend("blend1.other.desc", second, BLEND_STATE1_GET_DESC, 66, 8);
    release(second);
    release(first);
}

static void rasterizers(void) {
    static DWORD words[11] = {3, 3, 0, 5, 0x3F800000, 0x40000000, 1, 0, 0, 0, 0};
    void *first = state("raster", DEVICE3_CREATE_RASTERIZER_STATE, words, NULL);
    void *second = state("raster1", DEVICE3_CREATE_RASTERIZER_STATE1, words, first);
    show("raster.desc", second, RASTERIZER_STATE1_GET_DESC, 10);
    show("raster.desc1", first, RASTERIZER_STATE1_GET_DESC1, 11);
    release(second);
    release(first);
    words[1] = 0;
    release(state("raster1.cull0", DEVICE3_CREATE_RASTERIZER_STATE1, words, NULL));
}

static void samplers(void) {
    static DWORD words[13] = {0x15, 1, 3, 2, 0, 0, 8, 0x3F800000, 0x3F000000, 0x3E800000, 0x3F800000, 0, 0x7F7FFFFF};
    void *made = state("sampler.border", DEVICE3_CREATE_SAMPLER_STATE, words, NULL), *other;
    show("sampler.border.desc", made, SAMPLER_STATE_GET_DESC, 13);
    words[7] = 0;
    other = state("sampler.border.other", DEVICE3_CREATE_SAMPLER_STATE, words, made);
    release(other);
    release(made);
    words[2] = 4;
    made = state("sampler.used", DEVICE3_CREATE_SAMPLER_STATE, words, NULL);
    show("sampler.used.desc", made, SAMPLER_STATE_GET_DESC, 13);
    release(made);
    words[0] = 0x95;
    words[6] = 4;
    made = state("sampler.compare", DEVICE3_CREATE_SAMPLER_STATE, words, NULL);
    show("sampler.compare.desc", made, SAMPLER_STATE_GET_DESC, 13);
    release(made);
}

static void stages(void) {
    static const TEXTURE2 TARGET = {16, 16, 1, 1, 0x1C, 1, 0, 0, BIND_SRV | BIND_RTV, 0, 0};
    static const DWORD SETS[] = {CONTEXT2_HS_SET_SHADER_RESOURCES, CONTEXT2_DS_SET_SHADER_RESOURCES, CONTEXT2_GS_SET_SHADER_RESOURCES};
    static const DWORD GETS[] = {CONTEXT2_HS_GET_SHADER_RESOURCES, CONTEXT2_DS_GET_SHADER_RESOURCES, CONTEXT2_GS_GET_SHADER_RESOURCES};
    static const DWORD SHADERS[] = {CONTEXT2_HS_SET_SHADER, CONTEXT2_DS_SET_SHADER, CONTEXT2_GS_SET_SHADER};
    void *texture = NULL, *rtv = NULL, *srv = NULL, *got, *many[32];
    DWORD i, k;
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, &TARGET, NULL, &texture);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, texture, NULL, &rtv);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, texture, NULL, &srv);
    for (i = 0; i < 32; i++) {
        many[i] = i == 7 ? srv : NULL;
    }
    for (i = 0; i < 3; i++) {
        CTX(SHADER_CALL, SHADERS[i])(context, NULL, NULL, 0);
        CTX(SLOTS_CALL, SETS[i])(context, 0, 32, many);
        put_value("stage", i);
        for (k = 6; k < 9; k++) {
            got = (void *)0x11;
            CTX(SLOTS_CALL, GETS[i])(context, k, 1, &got);
            put_value("null", got == NULL);
            put_value("same", got == srv);
            release(got);
        }
        CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &rtv, NULL);
        CTX(SLOTS_CALL, GETS[i])(context, 7, 1, &got);
        put_value("target.null", got == NULL);
        release(got);
        CTX(SLOTS_CALL, SETS[i])(context, 7, 1, &srv);
        CTX(SLOTS_CALL, GETS[i])(context, 7, 1, &got);
        put_value("while.null", got == NULL);
        release(got);
        CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 0, NULL, NULL);
        done();
    }
    put_value("count", count(srv));
    CTX(PLAIN_CALL, CONTEXT2_CLEAR_STATE)(context);
    release(srv);
    release(rtv);
    put_value("texture", SLOT(COUNT, texture, RELEASE)(texture));
    done();
}

static void viewports(void) {
    static const DWORD GOOD[][6] = {{0, 0, 0x42800000, 0x42400000, 0, 0x3F800000}, {0x3F800000, 0x40000000, 0x40400000, 0x40800000, 0, 0x3F000000}};
    static const DWORD MIXED[][6] = {{0, 0, 0x41800000, 0x41800000, 0, 0x3F800000}, {0, 0, 0xBF800000, 0x40800000, 0, 0x3F000000}};
    static DWORD got[18];
    DWORD many = 3;
    CTX(RECTS_CALL, CONTEXT2_RS_SET_VIEWPORTS)(context, 2, GOOD);
    CTX(RECTS_CALL, CONTEXT2_RS_SET_VIEWPORTS)(context, 2, MIXED);
    fill(got, sizeof got, 0xCC);
    CTX(RECTS_TAKE, CONTEXT2_RS_GET_VIEWPORTS)(context, &many, got);
    put_value("viewports.mixed", many);
    put_words(got, 18);
    done();
    CTX(RECTS_CALL, CONTEXT2_RS_SET_VIEWPORTS)(context, 0, NULL);
    CTX(RECTS_TAKE, CONTEXT2_RS_GET_VIEWPORTS)(context, &many, NULL);
    line("viewports.zero", many);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11state: start\r\n");
    open_device();
    SetLastError(1234u);
    blends();
    rasterizers();
    samplers();
    stages();
    viewports();
    line("error", GetLastError());
    put_value("context.release", SLOT(COUNT, context, RELEASE)(context));
    put_value("device.release", SLOT(COUNT, device, RELEASE)(device));
    put("\r\nd3d11state: end\r\n");
    ExitProcess(42);
}
