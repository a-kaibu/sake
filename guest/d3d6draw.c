/*
 * Direct3D 5・6 のソフトウェアの装置で描く画素: ビューポートの切り取る箱、材料と光、背景の材料での消去、頂点を一つずつ渡す描画。
 */
#include "d3d6pix.h"

int _fltused = 0;

static void drawn(const char *name, DWORD version, DWORD kind, DWORD form, const void *vertices, DWORD count, DWORD flags) {
    static const DWORD FORMS[2][3] = {{1, 2, 3}, {0x112, 0x1e2, 0x1c4}};
    HRESULT hr;
    wipe();
    say(name, DEVICE(begin_scene)(device));
    hr = DEVICE(draw_primitive)(device, kind, FORMS[version][form], vertices, count, flags);
    word("draw", (DWORD)hr);
    word("end", (DWORD)DEVICE(end_scene)(device));
    dump();
}

/* 面の向きが手前の、三つの角の法線が違う三角形。 */
static const float LIT[3][8] = {{-0.75f, -0.75f, 0.5f, 0.0f, 0.0f, -1.0f, 0.0f, 0.0f}, {-0.75f, 0.875f, 0.25f, 0.6f, 0.0f, -0.8f, 0.0f, 1.0f}, {0.875f, 0.5f, 0.75f, 0.0f, 0.8f, -0.6f, 1.0f, 0.0f}};

/* 旧い形 (SetViewport) と新しい形 (SetViewport2) の箱。 */
static void box(DWORD form, DWORD x, DWORD y, DWORD wide, DWORD high, float a, float b, float c, float d, float e, float f) {
    DWORD given[11];
    given[0] = 44;
    given[1] = x;
    given[2] = y;
    given[3] = wide;
    given[4] = high;
    given[5] = bits_of(a);
    given[6] = bits_of(b);
    given[7] = bits_of(c);
    given[8] = bits_of(d);
    given[9] = bits_of(e);
    given[10] = bits_of(f);
    say(form == 0 ? "viewport1" : "viewport2", (form == 0 ? VIEW(view, set_viewport) : VIEW(view, set_viewport2))(view, given));
    put("\r\n");
}

static void shapes(DWORD version) {
    static const struct colored COLORED[3] = {{{-0.75f, -0.75f, 0.5f}, 0, 0xff204080u, 0xff000000u, {0.0f, 0.0f}}, {{-0.75f, 0.875f, 0.25f}, 0, 0xffe01040u, 0xff000000u, {0.0f, 0.0f}}, {{0.875f, 0.5f, 0.75f}, 0, 0xff10c0f0u, 0xff000000u, {0.0f, 0.0f}}};
    static const struct placed PLACED[3] = {{{2.0f, 1.0f, 0.5f, 1.0f}, 0xff204080u, 0xff000000u, {0.0f, 0.0f}}, {{14.5f, 3.0f, 0.5f, 1.0f}, 0xffe01040u, 0xff000000u, {0.0f, 0.0f}}, {{4.0f, 15.0f, 0.5f, 1.0f}, 0xff10c0f0u, 0xff000000u, {0.0f, 0.0f}}};
    drawn("lit", version, 4, 0, LIT, 3, 0);
    drawn("colored", version, 4, 1, COLORED, 3, 0);
    drawn("placed", version, 4, 2, PLACED, 3, 0);
    drawn("placed/noclip", version, 4, 2, PLACED, 3, 4);
}

static void light_kind(DWORD version, DWORD kind, DWORD size, DWORD flags) {
    DWORD given[20];
    DWORD i;
    for (i = 0; i < 20; i++) {
        given[i] = 0;
    }
    given[0] = size;
    given[1] = kind;
    given[2] = bits_of(0.875f);
    given[3] = bits_of(0.625f);
    given[4] = bits_of(0.375f);
    given[6] = bits_of(0.25f);
    given[7] = bits_of(0.5f);
    given[8] = bits_of(-1.5f);
    given[9] = bits_of(-0.25f);
    given[10] = bits_of(-0.25f);
    given[11] = bits_of(1.0f);
    given[12] = bits_of(10.0f);
    given[13] = bits_of(1.0f);
    given[14] = bits_of(0.5f);
    given[15] = bits_of(0.25f);
    given[16] = bits_of(0.125f);
    given[17] = bits_of(0.5f);
    given[18] = bits_of(1.0f);
    given[19] = flags;
    say("light", ON(LIGHT, light, set_light)(light, given));
    word("kind", kind);
    word("size", size);
    word("flags", flags);
    put("\r\n");
    drawn("lit", version, 4, 0, LIT, 3, 0);
}

static void clears(DWORD version) {
    static const LONG RECTS[2][4] = {{2, 3, 7, 9}, {6, 1, 20, 5}};
    static const DWORD FLAGS[3] = {1, 2, 3};
    DWORD i;
    for (i = 0; i < 3; i++) {
        wipe();
        say("clear", VIEW(view, clear)(view, 2, RECTS[0], FLAGS[i]));
        word("flags", FLAGS[i]);
        dump();
    }
    wipe();
    say("clear/none", VIEW(view, clear)(view, 0, NULL, 1));
    dump();
    if (version == 1) {
        for (i = 0; i < 3; i++) {
            wipe();
            say("clear2", VIEW(view, clear2)(view, 2, RECTS[0], FLAGS[i], 0x80a0b0c0u, 0.5f, 0));
            word("flags", FLAGS[i]);
            dump();
        }
        wipe();
        say("clear2/none", VIEW(view, clear2)(view, 0, NULL, 1, 0x80a0b0c0u, 0.5f, 0));
        dump();
    }
}

/* 頂点を一つずつ渡す描画 (Begin・Vertex・End)。 */
static void one_by_one(DWORD version) {
    static const DWORD FORMS[2] = {1, 0x112};
    DWORD i;
    wipe();
    say("scene", DEVICE(begin_scene)(device));
    word("begin", (DWORD)DEVICE(begin)(device, 4, FORMS[version], 0));
    for (i = 0; i < 3; i++) {
        word("vertex", (DWORD)DEVICE(vertex)(device, LIT[i]));
    }
    word("done", (DWORD)DEVICE(end)(device, 0));
    word("end", (DWORD)DEVICE(end_scene)(device));
    dump();
}

static void version_of(DWORD version) {
    DWORD given[20];
    DWORD handle = 0;
    DWORD i;
    open_version(version, SIDE);
    put(at->name);
    put("\r\n");
    DEVICE(set_render_state)(device, 22, 1);
    ROOT(create_viewport)(root3d, &view, NULL);
    ROOT(create_material)(root3d, &material, NULL);
    ROOT(create_light)(root3d, &light, NULL);
    DEVICE(add_viewport)(device, view);
    box(1, 0, 0, SIDE, SIDE, -1.0f, 1.0f, 2.0f, 2.0f, 0.0f, 1.0f);
    say("current", DEVICE(set_current_viewport)(device, view));
    put("\r\n");
    clears(version);
    for (i = 0; i < 20; i++) {
        given[i] = 0;
    }
    given[0] = 80;
    given[1] = bits_of(0.75f);
    given[2] = bits_of(0.5f);
    given[3] = bits_of(1.0f);
    given[4] = bits_of(1.0f);
    given[5] = bits_of(0.5f);
    given[6] = bits_of(1.0f);
    given[7] = bits_of(0.25f);
    given[9] = bits_of(0.5f);
    given[10] = bits_of(0.75f);
    given[11] = bits_of(0.25f);
    given[13] = bits_of(0.0625f);
    given[14] = bits_of(0.125f);
    given[15] = bits_of(0.0f);
    given[17] = bits_of(8.0f);
    given[19] = 1;
    MATERIAL(material, set_material)(material, given);
    MATERIAL(material, get_handle)(material, device, &handle);
    say("background", VIEW(view, set_background)(view, handle));
    put("\r\n");
    clears(version);
    say("material", DEVICE(set_light_state)(device, 1, handle));
    say("ambient", DEVICE(set_light_state)(device, 2, 0xff404040u));
    put("\r\n");
    shapes(version);
    VIEW(view, add_light)(view, light);
    light_kind(version, 1, 76, 0);
    light_kind(version, 1, 80, 3);
    light_kind(version, 1, 80, 1);
    light_kind(version, 1, 80, 0);
    light_kind(version, 2, 80, 1);
    light_kind(version, 3, 80, 1);
    light_kind(version, 3, 80, 3);
    DEVICE(set_render_state)(device, 29, 0);
    drawn("no specular", version, 4, 0, LIT, 3, 0);
    DEVICE(set_render_state)(device, 29, 1);
    drawn("specular", version, 4, 0, LIT, 3, 0);
    drawn("unlit flag", version, 4, 0, LIT, 3, 8);
    one_by_one(version);
    box(1, 3, 2, 10, 12, -0.5f, 0.75f, 1.0f, 1.5f, 0.25f, 0.75f);
    shapes(version);
    box(0, 3, 2, 10, 12, 4.0f, 5.0f, 1.0f, 1.0f, 0.0f, 1.0f);
    shapes(version);
    clears(version);
    word("end", release(view));
    word("end", release(light));
    word("end", release(material));
    close_version();
}

/* 材料を据えない描画、中身の無い光での描画、箱の無い視野での描画。Windows が壊れうるので、最後に測る。 */
static void bare(DWORD version) {
    open_version(version, SIDE);
    put("bare ");
    put(at->name);
    put("\r\n");
    DEVICE(set_render_state)(device, 22, 1);
    ROOT(create_viewport)(root3d, &view, NULL);
    ROOT(create_light)(root3d, &light, NULL);
    DEVICE(add_viewport)(device, view);
    box(1, 0, 0, SIDE, SIDE, -1.0f, 1.0f, 2.0f, 2.0f, 0.0f, 1.0f);
    DEVICE(set_current_viewport)(device, view);
    drawn("no material", version, 4, 0, LIT, 3, 0);
    VIEW(view, add_light)(view, light);
    drawn("light unset", version, 4, 0, LIT, 3, 0);
    VIEW(view, delete_light)(view, light);
    release(view);
    ROOT(create_viewport)(root3d, &view, NULL);
    DEVICE(add_viewport)(device, view);
    say("no box", DEVICE(set_current_viewport)(device, view));
    drawn("no box", version, 4, 0, LIT, 3, 0);
    release(view);
    release(light);
    close_version();
}

/* 描画の旗 (D3DDP_*) を一つずつ渡した答えと画素。知らない旗の組も含める。 */
static void draw_flags(DWORD version) {
    static const DWORD FLAGS[] = {0x01, 0x02, 0x03, 0x10, 0x11, 0x1d, 0x20, 0x100, 0x80000000u};
    DWORD i;
    open_version(version, SIDE);
    put("draw flags ");
    put(at->name);
    put("\r\n");
    DEVICE(set_render_state)(device, 22, 1);
    ROOT(create_viewport)(root3d, &view, NULL);
    DEVICE(add_viewport)(device, view);
    box(1, 0, 0, SIDE, SIDE, -1.0f, 1.0f, 2.0f, 2.0f, 0.0f, 1.0f);
    DEVICE(set_current_viewport)(device, view);
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        word("flags", FLAGS[i]);
        put("\r\n");
        drawn("flagged", version, 4, 0, LIT, 3, FLAGS[i]);
    }
    release(view);
    close_version();
}

/* Begin と BeginIndexed の旗 (D3DDP_*) を一つずつ渡した答えと画素。 */
static void begin_flags(DWORD version) {
    static const DWORD FLAGS[] = {0x01, 0x02, 0x10, 0x1d, 0x20, 0x100, 0x80000000u};
    static const DWORD FORMS[2] = {1, 0x112};
    DWORD i, indexed, k;
    open_version(version, SIDE);
    put("begin flags ");
    put(at->name);
    put("\r\n");
    DEVICE(set_render_state)(device, 22, 1);
    ROOT(create_viewport)(root3d, &view, NULL);
    DEVICE(add_viewport)(device, view);
    box(1, 0, 0, SIDE, SIDE, -1.0f, 1.0f, 2.0f, 2.0f, 0.0f, 1.0f);
    DEVICE(set_current_viewport)(device, view);
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        for (indexed = 0; indexed < 2; indexed++) {
            word("flags", FLAGS[i]);
            word("indexed", indexed);
            put("\r\n");
            wipe();
            say("scene", DEVICE(begin_scene)(device));
            if (indexed) {
                word("begin", (DWORD)DEVICE(begin_indexed)(device, 4, FORMS[version], LIT, 3, FLAGS[i]));
                for (k = 0; k < 3; k++) {
                    word("index", (DWORD)DEVICE(index)(device, k));
                }
            } else {
                word("begin", (DWORD)DEVICE(begin)(device, 4, FORMS[version], FLAGS[i]));
                for (k = 0; k < 3; k++) {
                    word("vertex", (DWORD)DEVICE(vertex)(device, LIT[k]));
                }
            }
            word("done", (DWORD)DEVICE(end)(device, 0));
            word("end", (DWORD)DEVICE(end_scene)(device));
            dump();
        }
    }
    release(view);
    close_version();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6draw: start\r\n");
    open_all(OLD);
    version_of(0);
    version_of(1);
    bare(1);
    bare(0);
    draw_flags(1);
    draw_flags(0);
    begin_flags(1);
    begin_flags(0);
    end_all();
    put("d3d6draw: exit\r\n");
    ExitProcess(42);
}
