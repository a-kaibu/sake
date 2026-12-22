/*
 * Direct3D 11 の書く口: 計算の段の順番の無い見え方と、描く先と並べる順番の無い見え方。
 *
 * - 口の端までの範囲と、同じ見え方を二つの口へ渡したとき。
 * - 同じテクスチャを、読む口・計算の段の書く口・描く先・画素の段の書く口のうち二つへ結び付けたときに、どちらが外れるか。
 * - 描く先だけ、書く口だけを残して替える呼び出し。
 */
#include "d3d11.h"

typedef void(WINAPI *SLOTS_CALL)(void *context, DWORD first, DWORD many, void **objects);
typedef void(WINAPI *TARGETS_CALL)(void *context, DWORD many, void **targets, void *depth);
typedef void(WINAPI *TARGETS_TAKE)(void *context, DWORD many, void **targets, void **depth);
typedef void(WINAPI *TARGETS_BOTH)(void *context, DWORD many, void **targets, void *depth, DWORD first, DWORD views, void **unordered, const DWORD *counts);
typedef void(WINAPI *TARGETS_BOTH_TAKE)(void *context, DWORD many, void **targets, void **depth, DWORD first, DWORD views, void **unordered);
typedef void(WINAPI *UAV_CALL)(void *context, DWORD first, DWORD many, void **views, const DWORD *counts);
typedef void(WINAPI *PLAIN_CALL)(void *context);

#define CTX(type, slot) SLOT(type, context, slot)
#define CS_VIEWS CTX(UAV_CALL, CONTEXT2_CS_SET_UNORDERED_ACCESS_VIEWS)
#define BOTH CTX(TARGETS_BOTH, CONTEXT2_OM_SET_RENDER_TARGETS_AND_UNORDERED_ACCESS_VIEWS)
#define KEEP 0xFFFFFFFF

/* 名前を付けた物。口から取った番地を名前の字で書く。 */
static void *named[16];
static DWORD names;

static void *keep(void *object) {
    named[names++] = object;
    return object;
}

/* 取った物を、名前の字 (a から)、0 (NULL)、. (触らない)、? (知らない) で書いて手放す。 */
static void shown(void *object) {
    DWORD i;
    char name[2] = "?";
    if (object == NULL) {
        name[0] = '0';
    } else if (object == (void *)0x11) {
        name[0] = '.';
    } else {
        for (i = 0; i < names; i++) {
            if (named[i] == object) {
                name[0] = (char)('a' + i);
            }
        }
        if (name[0] != '?') {
            SLOT(COUNT, object, RELEASE)(object);
        }
    }
    put(name);
}

/* 装置が失われた訳。 */
static void removed(const char *name) {
    put(name);
    put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
    done();
}

/* 口 0 から `many` までを、一つずつ取って書く。 */
static void slots(const char *name, DWORD take, DWORD many) {
    DWORD i;
    put(name);
    put(" ");
    for (i = 0; i < many; i++) {
        void *got = (void *)0x11;
        CTX(SLOTS_CALL, take)(context, i, 1, &got);
        shown(got);
    }
    done();
}

/* 計算の段の順番の無い見え方と、読む口。 */
static void unordered(void *uav, void *uav2, void *srv) {
    void *pair[2] = {uav, uav2}, *none[8] = {NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL};
    DWORD counts[2] = {0xFFFFFFFF, 0xFFFFFFFF}, zero[2] = {0, 0};
    slots("unordered.none", CONTEXT2_CS_GET_UNORDERED_ACCESS_VIEWS, 8);
    CS_VIEWS(context, 0, 2, pair, counts);
    slots("unordered.two", CONTEXT2_CS_GET_UNORDERED_ACCESS_VIEWS, 8);
    CS_VIEWS(context, 4, 1, pair, NULL);
    slots("unordered.again", CONTEXT2_CS_GET_UNORDERED_ACCESS_VIEWS, 8);
    CS_VIEWS(context, 7, 2, pair, NULL);
    slots("unordered.edge", CONTEXT2_CS_GET_UNORDERED_ACCESS_VIEWS, 64);
    CS_VIEWS(context, 63, 1, pair, NULL);
    slots("unordered.last", CONTEXT2_CS_GET_UNORDERED_ACCESS_VIEWS, 64);
    pair[1] = uav;
    CS_VIEWS(context, 0, 2, pair, NULL);
    removed("unordered");
    slots("unordered.twice", CONTEXT2_CS_GET_UNORDERED_ACCESS_VIEWS, 8);
    pair[1] = uav2;
    CTX(SLOTS_CALL, CONTEXT2_CS_SET_SHADER_RESOURCES)(context, 0, 1, &srv);
    slots("unordered.then.resource", CONTEXT2_CS_GET_SHADER_RESOURCES, 1);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &srv);
    slots("unordered.then.pixel", CONTEXT2_PS_GET_SHADER_RESOURCES, 1);
    CS_VIEWS(context, 0, 8, none, NULL);
    CS_VIEWS(context, 63, 1, none, NULL);
    CTX(SLOTS_CALL, CONTEXT2_CS_SET_SHADER_RESOURCES)(context, 0, 1, &srv);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &srv);
    CS_VIEWS(context, 0, 1, pair, zero);
    slots("resource.then.unordered", CONTEXT2_CS_GET_SHADER_RESOURCES, 1);
    slots("pixel.then.unordered", CONTEXT2_PS_GET_SHADER_RESOURCES, 1);
    slots("unordered.last", CONTEXT2_CS_GET_UNORDERED_ACCESS_VIEWS, 2);
    CS_VIEWS(context, 0, 8, none, NULL);
}

/* 描く先 4 つ・深さ・書く口 8 つ・計算の段の書く口と読む口。 */
static void all(const char *name) {
    void *targets[4], *views[8], *depth = (void *)0x11;
    DWORD i;
    for (i = 0; i < 4; i++) {
        targets[i] = (void *)0x11;
    }
    for (i = 0; i < 8; i++) {
        views[i] = (void *)0x11;
    }
    CTX(TARGETS_TAKE, CONTEXT2_OM_GET_RENDER_TARGETS)(context, 4, targets, &depth);
    put(name);
    put(" ");
    for (i = 0; i < 4; i++) {
        shown(targets[i]);
    }
    put(" ");
    shown(depth);
    CTX(TARGETS_BOTH_TAKE, CONTEXT2_OM_GET_RENDER_TARGETS_AND_UNORDERED_ACCESS_VIEWS)(context, 0, NULL, NULL, 0, 8, views);
    put(" ");
    for (i = 0; i < 8; i++) {
        shown(views[i]);
    }
    slots("", CONTEXT2_CS_GET_UNORDERED_ACCESS_VIEWS, 2);
    slots(" pixel", CONTEXT2_PS_GET_SHADER_RESOURCES, 2);
    slots(" compute", CONTEXT2_CS_GET_SHADER_RESOURCES, 2);
    removed("");
}

static void output(void **rtv, void **uav, void **srv, void *depth) {
    void *pair[2];
    DWORD counts[2] = {0, 0};
    all("none");
    BOTH(context, 1, rtv, depth, 1, 1, uav + 1, counts);
    all("both");
    BOTH(context, KEEP, NULL, NULL, 1, 1, uav + 2, NULL);
    all("keep.targets");
    BOTH(context, 1, rtv + 1, NULL, 0, KEEP, NULL, NULL);
    all("keep.views");
    BOTH(context, 0, NULL, NULL, 0, 1, uav, NULL);
    all("only.views");
    BOTH(context, 2, rtv, NULL, 1, 1, uav + 2, NULL);
    all("start.inside");
    BOTH(context, 1, rtv, NULL, 3, 1, uav + 2, NULL);
    all("start.gap");
    BOTH(context, 1, rtv, NULL, 1, 0, NULL, NULL);
    all("zero.views");
    BOTH(context, 0, NULL, NULL, 2, 2, uav, NULL);
    all("two.views");
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, rtv + 2, depth);
    all("targets.after");
    BOTH(context, 1, rtv, NULL, 1, 1, uav, NULL);
    all("same.texture");
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 0, NULL, NULL);
    pair[0] = pair[1] = uav[0];
    BOTH(context, 0, NULL, NULL, 0, 2, pair, NULL);
    all("twice");
    CTX(PLAIN_CALL, CONTEXT2_CLEAR_STATE)(context);
    CS_VIEWS(context, 0, 1, uav, NULL);
    BOTH(context, 0, NULL, NULL, 0, 1, uav, NULL);
    all("compute.then.output");
    CS_VIEWS(context, 1, 1, uav, NULL);
    all("output.then.compute");
    CTX(PLAIN_CALL, CONTEXT2_CLEAR_STATE)(context);
    CS_VIEWS(context, 0, 1, uav, NULL);
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, rtv, NULL);
    all("compute.then.target");
    CS_VIEWS(context, 0, 1, uav, NULL);
    all("target.then.compute");
    CTX(PLAIN_CALL, CONTEXT2_CLEAR_STATE)(context);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 2, srv);
    CTX(SLOTS_CALL, CONTEXT2_CS_SET_SHADER_RESOURCES)(context, 0, 2, srv);
    BOTH(context, 0, NULL, NULL, 0, 1, uav, NULL);
    all("resource.then.output");
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 2, srv);
    all("output.then.resource");
    BOTH(context, KEEP, NULL, NULL, 0, KEEP, NULL, NULL);
    all("keep.all");
    CTX(PLAIN_CALL, CONTEXT2_CLEAR_STATE)(context);
    all("cleared");
    put_value("count", count(uav[0]));
    done();
}

void entry(void) {
    static const DWORD DESC[11] = {16, 16, 1, 1, 42, 1, 0, USAGE_DEFAULT, BIND_SRV | BIND_UAV | BIND_RTV, 0, 0};
    static const DWORD DEPTH[11] = {16, 16, 1, 1, 40, 1, 0, USAGE_DEFAULT, BIND_DSV, 0, 0};
    void *textures[3], *srv[3], *uav[3], *rtv[3], *deep = NULL, *dsv = NULL;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11views: start\r\n");
    open_device();
    for (i = 0; i < 3; i++) {
        put_value("texture", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, DESC, NULL, &textures[i]));
        put_value("srv", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, textures[i], NULL, &srv[i]));
        put_value("uav", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW)(device, textures[i], NULL, &uav[i]));
        put_value("rtv", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, textures[i], NULL, &rtv[i]));
        done();
        keep(textures[i]);
        keep(srv[i]);
        keep(uav[i]);
        keep(rtv[i]);
    }
    put_value("texture", SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, DEPTH, NULL, &deep));
    put_value("dsv", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_DEPTH_STENCIL_VIEW)(device, deep, NULL, &dsv));
    done();
    keep(deep);
    keep(dsv);
    unordered(uav[0], uav[1], srv[0]);
    removed("unordered");
    CTX(PLAIN_CALL, CONTEXT2_CLEAR_STATE)(context);
    output(rtv, uav, srv, dsv);
    for (i = 0; i < names; i++) {
        put_value("release", SLOT(COUNT, named[i], RELEASE)(named[i]));
    }
    done();
    put_value("context.release", SLOT(COUNT, context, RELEASE)(context));
    put_value("device.release", SLOT(COUNT, device, RELEASE)(device));
    put("\r\nd3d11views: end\r\n");
    ExitProcess(42);
}
