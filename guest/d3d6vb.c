/*
 * Direct3D 6 の装置の頂点バッファ、飛び飛びの配列の描画、球の見え方。
 */
#include "d3d6pix.h"

int _fltused = 0;

#define VB(buffer, method) ((*(const D3DVB_VTBL *const *)(buffer))->method)
#define ROOT3(method) ((*(const DIRECT3D3VTBL *const *)root3d)->method)

static const struct known PARTS[] = {
    {"vb1", {0x7a503555u, 0x4a83, 0x11d1, {0xa5, 0xdb, 0x00, 0xa0, 0xc9, 0x03, 0x67, 0xf8}}},
    {"vb7", {0xf5049e7du, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}}},
    {"unk", {0x00000000u, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}}},
};

static const struct placed QUAD[4] = {
    {{1.0f, 1.0f, 0.25f, 1.0f}, 0xff204080u, 0xff000000u, {0.0f, 0.0f}},
    {{15.0f, 1.0f, 0.5f, 1.0f}, 0xffe01040u, 0xff000000u, {1.0f, 0.0f}},
    {{1.0f, 14.0f, 0.75f, 1.0f}, 0xff10c0f0u, 0xff000000u, {0.0f, 1.0f}},
    {{15.0f, 14.0f, 1.0f, 1.0f}, 0xfff0f020u, 0xff000000u, {1.0f, 1.0f}},
};
static const struct colored TURNED[4] = {
    {{-0.75f, -0.75f, 0.0f}, 0, 0xff204080u, 0xff000000u, {0.0f, 0.0f}},
    {{-0.75f, 0.875f, 0.5f}, 0, 0xffe01040u, 0xff000000u, {0.0f, 0.0f}},
    {{0.875f, 0.5f, 1.0f}, 0, 0xff10c0f0u, 0xff000000u, {0.0f, 0.0f}},
    {{0.75f, -0.75f, 0.25f}, 0, 0xfff0f020u, 0xff000000u, {0.0f, 0.0f}},
};
static const WORD INDICES[6] = {0, 1, 2, 2, 1, 3};

static void clip_now(void) {
    DWORD got[8];
    DWORD i;
    for (i = 0; i < 8; i++) {
        got[i] = 0x5a5a5a5au;
    }
    say("clip", DEVICE(get_clip_status)(device, got));
    words(got, 6);
    put("\r\n");
}

static void asked(void *object) {
    DWORD i;
    for (i = 0; i < sizeof PARTS / sizeof PARTS[0]; i++) {
        void *got = (void *)0x5a5a5a5a;
        HRESULT hr = ((CALL3)SLOT(object, 0))(object, &PARTS[i].iid, &got);
        say("vb", hr);
        put(" ");
        put(PARTS[i].name);
        if (hr != 0) {
            word("out", (DWORD)got);
        } else {
            word("same", got == object);
            word("refs", refs(object));
            word("left", release(got));
        }
        put("\r\n");
    }
}

static void vb_made(const char *name, DWORD size, DWORD caps, DWORD fvf, DWORD count, DWORD flags, void **buffer) {
    DWORD desc[4] = {size, caps, fvf, count};
    *buffer = (void *)0x5a5a5a5a;
    say(name, ROOT3(create_vertex_buffer)(root3d, desc, buffer, flags, NULL));
    word("out", *buffer != (void *)0x5a5a5a5a);
    put("\r\n");
}

static void filled(void *buffer, const void *from, DWORD bytes) {
    BYTE *at_bytes = NULL;
    DWORD size = 9;
    DWORD i;
    say("lock", VB(buffer, lock)(buffer, 0, &at_bytes, &size));
    word("size", size);
    for (i = 0; i < bytes; i++) {
        at_bytes[i] = ((const BYTE *)from)[i];
    }
    say("unlock", VB(buffer, unlock)(buffer));
    put("\r\n");
}

static void drawn(const char *name, HRESULT hr) {
    say(name, hr);
    dump();
    clip_now();
}

static void descriptions(void) {
    void *buffer = NULL;
    vb_made("size", 12, 0, 0x1c4, 4, 0, &buffer);
    vb_made("count", 16, 0, 0x1c4, 0, 0, &buffer);
    vb_made("form", 16, 0, 0, 4, 0, &buffer);
    vb_made("flags", 16, 0, 0x1c4, 4, 1, &buffer);
    if (buffer != (void *)0x5a5a5a5a && buffer != NULL) {
        word("end", release(buffer));
        put("\r\n");
    }
    vb_made("diffuse", 16, 0, 0x40, 4, 0, &buffer);
    vb_made("turned", 16, 0, 0x1c2, 4, 0, &buffer);
    if (buffer != (void *)0x5a5a5a5a && buffer != NULL) {
        word("end", release(buffer));
        put("\r\n");
    }
}

static void stored(void) {
    DWORD desc[4] = {16, 9, 9, 9};
    void *placed_vb = NULL;
    void *turned_vb = NULL;
    void *out = NULL;
    BYTE *at_bytes = NULL;
    DWORD size = 9;
    DWORD i;
    vb_made("placed", 16, 0x800, 0x1c4, 4, 0, &placed_vb);
    vb_made("turned", 16, 0x800, 0x1e2, 4, 0, &turned_vb);
    asked(placed_vb);
    say("desc", VB(placed_vb, get_vertex_buffer_desc)(placed_vb, desc));
    words(desc, 4);
    put("\r\n");
    desc[0] = 12;
    say("desc", VB(placed_vb, get_vertex_buffer_desc)(placed_vb, desc));
    words(desc, 4);
    put("\r\n");
    say("unlock", VB(placed_vb, unlock)(placed_vb));
    say("lock", VB(placed_vb, lock)(placed_vb, 0, &at_bytes, NULL));
    say("lock", VB(placed_vb, lock)(placed_vb, 0, &at_bytes, &size));
    word("size", size);
    say("unlock", VB(placed_vb, unlock)(placed_vb));
    say("unlock", VB(placed_vb, unlock)(placed_vb));
    put("\r\n");
    filled(placed_vb, QUAD, sizeof QUAD);
    filled(turned_vb, TURNED, sizeof TURNED);
    wipe();
    DEVICE(begin_scene)(device);
    drawn("vb", ON(DEVICE3, device, draw_primitive_vb)(device, 5, placed_vb, 0, 4, 0));
    word("refs", refs(placed_vb));
    wipe();
    drawn("part", ON(DEVICE3, device, draw_primitive_vb)(device, 4, placed_vb, 1, 3, 0));
    wipe();
    drawn("turned", ON(DEVICE3, device, draw_primitive_vb)(device, 5, turned_vb, 0, 4, 0));
    wipe();
    drawn("indexed", ON(DEVICE3, device, draw_indexed_primitive_vb)(device, 4, turned_vb, INDICES, 6, 0));
    wipe();
    drawn("none", ON(DEVICE3, device, draw_primitive_vb)(device, 4, placed_vb, 0, 0, 0));
    wipe();
    say("locked", VB(placed_vb, lock)(placed_vb, 0, &at_bytes, NULL));
    drawn("locked", ON(DEVICE3, device, draw_primitive_vb)(device, 5, placed_vb, 0, 4, 0));
    VB(placed_vb, unlock)(placed_vb);
    say("optimize", VB(turned_vb, optimize)(turned_vb, device, 0));
    say("lock", VB(turned_vb, lock)(turned_vb, 0, &at_bytes, &size));
    wipe();
    drawn("optimized", ON(DEVICE3, device, draw_primitive_vb)(device, 5, turned_vb, 0, 4, 0));
    DEVICE(end_scene)(device);
    vb_made("into", 16, 0x800, 0x1c4, 4, 0, &out);
    say("process", VB(out, process_vertices)(out, 1, 0, 4, turned_vb, 0, device, 0));
    put("\r\n");
    for (i = 0; i < 2; i++) {
        vb_made("source", 16, 0x800, 0x1e2, 4, 0, &turned_vb);
        filled(turned_vb, TURNED, sizeof TURNED);
        say("process", VB(out, process_vertices)(out, i == 0 ? 1 : 5, 0, 4, turned_vb, 0, device, 0));
        say("lock", VB(out, lock)(out, 0, &at_bytes, &size));
        words((const DWORD *)at_bytes, 32);
        VB(out, unlock)(out);
        put("\r\n");
        clip_now();
        word("end", release(turned_vb));
    }
    wipe();
    DEVICE(begin_scene)(device);
    drawn("made", ON(DEVICE3, device, draw_primitive_vb)(device, 5, out, 0, 4, 0));
    DEVICE(end_scene)(device);
    word("end", release(out));
    word("end", release(placed_vb));
    put("\r\n");
}

static void strides(void) {
    DWORD strided[24];
    DWORD i;
    for (i = 0; i < 24; i++) {
        strided[i] = 0;
    }
    strided[0] = (DWORD)TURNED[0].at;
    strided[1] = sizeof(struct colored);
    strided[4] = (DWORD)&TURNED[0].color;
    strided[5] = sizeof(struct colored);
    strided[6] = (DWORD)&TURNED[0].specular;
    strided[7] = sizeof(struct colored);
    wipe();
    DEVICE(begin_scene)(device);
    drawn("strided", ON(DEVICE3, device, draw_primitive_strided)(device, 5, 0xc2, strided, 4, 0));
    wipe();
    drawn("strided", ON(DEVICE3, device, draw_indexed_primitive_strided)(device, 4, 0xc2, strided, 4, INDICES, 6, 0));
    wipe();
    drawn("screen", ON(DEVICE3, device, draw_primitive_strided)(device, 5, 0x1c4, strided, 4, 0));
    DEVICE(end_scene)(device);
}

static void visible(const char *name, const float (*centers)[3], const float *sizes, DWORD count) {
    DWORD got[8];
    DWORD i;
    for (i = 0; i < 8; i++) {
        got[i] = 9;
    }
    say(name, ON(DEVICE3, device, compute_sphere_visibility)(device, centers, sizes, count, 0, got));
    words(got, count);
    put("\r\n");
}

/* 一つの軸に沿って、位置と半径を変えた球を並べる。 */
static void swept(const char *name, DWORD axis, const float places[8]) {
    static const float SIZES[6] = {0.05f, 0.2f, 0.3f, 0.45f, 0.75f, 1.5f};
    float centers[8][3];
    float sizes[8];
    DWORD i;
    DWORD j;
    for (j = 0; j < 6; j++) {
        for (i = 0; i < 8; i++) {
            centers[i][0] = 0.0f;
            centers[i][1] = 0.0f;
            centers[i][2] = 0.5f;
            centers[i][axis] = places[i];
            sizes[i] = SIZES[j];
        }
        visible(name, (const float(*)[3])centers, sizes, 8);
    }
}

static void reset(void) {
    static const DWORD NOTHING[8] = {3, 0, 0x45000000u, 0, 0x45000000u, 0, 0, 0};
    say("reset", DEVICE(set_clip_status)(device, NOTHING));
    put("\r\n");
}

/* 範囲を空にしてから描いて、重ねて描くと範囲がどう広がるかを測る。 */
static void grown(void) {
    void *turned_vb = NULL;
    static const WORD ONE[3] = {0, 1, 2};
    vb_made("turned", 16, 0x800, 0x1e2, 4, 0, &turned_vb);
    filled(turned_vb, TURNED, sizeof TURNED);
    wipe();
    DEVICE(begin_scene)(device);
    reset();
    drawn("first", ON(DEVICE3, device, draw_primitive_vb)(device, 4, turned_vb, 0, 3, 0));
    drawn("again", ON(DEVICE3, device, draw_primitive_vb)(device, 4, turned_vb, 0, 3, 0));
    drawn("thrice", ON(DEVICE3, device, draw_primitive_vb)(device, 4, turned_vb, 0, 3, 0));
    reset();
    drawn("one", ON(DEVICE3, device, draw_indexed_primitive_vb)(device, 4, turned_vb, ONE, 3, 0));
    drawn("one", ON(DEVICE3, device, draw_indexed_primitive_vb)(device, 4, turned_vb, ONE, 3, 0));
    reset();
    drawn("array", DEVICE(draw_primitive)(device, 4, 0x1e2, TURNED, 3, 0));
    drawn("array", DEVICE(draw_primitive)(device, 4, 0x1e2, TURNED, 3, 0));
    reset();
    drawn("picked", DEVICE(draw_indexed_primitive)(device, 4, 0x1e2, TURNED, 4, ONE, 3, 0));
    reset();
    drawn("strided", ON(DEVICE3, device, draw_primitive_vb)(device, 4, turned_vb, 1, 3, 0));
    DEVICE(end_scene)(device);
    word("end", release(turned_vb));
    put("\r\n");
}

static void balls(void) {
    static const float BALLS[5][3] = {{0.0f, 0.0f, 0.5f}, {3.0f, 0.0f, 0.5f}, {1.0f, 0.0f, 0.5f}, {0.0f, -1.0f, 0.0f}, {0.0f, 0.0f, -5.0f}};
    static const float SIZES[5] = {0.25f, 0.25f, 0.5f, 0.25f, 1.0f};
    static const float ACROSS[8] = {-2.0f, -1.25f, -1.0f, -0.75f, 0.0f, 0.75f, 1.0f, 2.0f};
    static const float ALONG[8] = {-1.0f, -0.25f, 0.0f, 0.25f, 0.75f, 1.0f, 1.25f, 2.0f};
    static const float WIDE[16] = {0.5f, 0, 0, 0, 0, 2.0f, 0, 0, 0, 0, 0.5f, 0, 0, 0, 0.25f, 1.0f};
    static const float FLAT[16] = {1.0f, 0, 0, 0, 0, 1.0f, 0, 0, 0, 0, 1.0f, 0, 0, 0, 0, 1.0f};
    static const DWORD BOX[11] = {44, 0, 0, SIDE, SIDE, 0xc0000000u, 0x40000000u, 0x40800000u, 0x40800000u, 0x3e800000u, 0x3f400000u};
    visible("balls", BALLS, SIZES, 5);
    visible("none", BALLS, SIZES, 0);
    {
        static const float EDGE[6][3] = {{-1.5f, 0.0f, 0.5f}, {1.5f, 0.0f, 0.5f}, {0.0f, 0.0f, -0.5f}, {0.0f, 0.0f, 1.5f}, {0.0f, 0.0f, 0.5f}, {-2.0f, 0.0f, 0.5f}};
        static const float REACH[6] = {0.5f, 0.5f, 0.5f, 0.5f, -0.25f, -0.25f};
        visible("edge", EDGE, REACH, 6);
    }
    swept("x", 0, ACROSS);
    swept("y", 1, ACROSS);
    swept("z", 2, ALONG);
    say("wide", DEVICE(set_transform)(device, 3, WIDE));
    put("\r\n");
    swept("x", 0, ACROSS);
    swept("y", 1, ACROSS);
    swept("z", 2, ALONG);
    DEVICE(set_transform)(device, 3, FLAT);
    say("box", VIEW(view, set_viewport2)(view, BOX));
    put("\r\n");
    swept("x", 0, ACROSS);
    swept("z", 2, ALONG);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6vb: start\r\n");
    open_all(OLD);
    open_version(1, SIDE);
    DEVICE(set_render_state)(device, 22, 1);
    open_view();
    descriptions();
    stored();
    strides();
    grown();
    balls();
    word("end", release(view));
    close_version();
    end_all();
    put("d3d6vb: exit\r\n");
    ExitProcess(42);
}
