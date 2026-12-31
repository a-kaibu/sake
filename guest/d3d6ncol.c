/*
 * Direct3D 6 のソフトウェアの装置で、法線と色の両方を持つ頂点を照らす: 頂点の形、光の状態 COLORVERTEX、材料と光の有無を変えながら、点を一つずつ
 * 描いて色を読む。
 */
#include "d3d6.h"

int _fltused = 0;

#define SIDE 4

static void *view;
static void *material;
static void *light;

static void shown(DWORD form, const void *vertex) {
    BYTE *pixels = open_pixels(target);
    DWORD i;
    DWORD hr;
    for (i = 0; i < SIDE * SIDE; i++) {
        store(pixels + i / SIDE * got[4] + i % SIDE * 4, 4, 0xff);
    }
    close_pixels(target);
    DEVICE(begin_scene)(device);
    hr = (DWORD)DEVICE(draw_primitive)(device, 1, form, vertex, 1, 0);
    DEVICE(end_scene)(device);
    if (hr != 0) {
        word("draw", hr);
    }
    pixels = open_pixels(target);
    for (i = 0; i < SIDE * SIDE; i++) {
        DWORD color = load(pixels + i / SIDE * got[4] + i % SIDE * 4, 4);
        if (color != 0xff) {
            put(" ");
            digits(color >> 16 & 0xff);
            digits(color >> 8 & 0xff);
            digits(color & 0xff);
        }
    }
    close_pixels(target);
}

struct mixed {
    float at[3];
    float normal[3];
    DWORD color;
    DWORD specular;
};

/* 材料の拡散・環境・鏡面・放射は色が別々で、どれが使われたかが画素で分かる。 */
static void shining(void) {
    DWORD given[20];
    DWORD i;
    for (i = 0; i < 20; i++) {
        given[i] = 0;
    }
    given[0] = 80;
    given[1] = bits_of(0.25f);
    given[2] = bits_of(0.75f);
    given[3] = bits_of(0.5f);
    given[4] = bits_of(1.0f);
    given[5] = bits_of(0.5f);
    given[6] = bits_of(0.25f);
    given[7] = bits_of(1.0f);
    given[9] = bits_of(0.5f);
    given[17] = bits_of(4.0f);
    given[19] = 1;
    MATERIAL(material, set_material)(material, given);
}

/* `form` の頂点を、環境の色 `ambient`、光 `lamp` の有無で描く。 */
static void one(DWORD form, DWORD vertex_colour) {
    struct mixed vertex = {{0.25f, -0.25f, 0.5f}, {0.0f, 0.0f, -1.0f}, 0, 0xff406080u};
    static const DWORD COLOURS[4] = {0xffffffffu, 0x80c04020u, 0xff20a0f0u, 0};
    DWORD i;
    for (i = 0; i < 4; i++) {
        vertex.color = vertex_colour != 0 ? COLOURS[i] : COLOURS[0];
        word("form", form);
        word("colour", vertex.color);
        shown(form, &vertex);
        put("\r\n");
    }
}

struct shaded {
    float at[3];
    float normal[3];
    DWORD specular;
};

/* 法線と鏡面の色だけの頂点。 */
static void only_specular(void) {
    struct shaded vertex = {{0.25f, -0.25f, 0.5f}, {0.0f, 0.0f, -1.0f}, 0};
    static const DWORD COLOURS[3] = {0xff406080u, 0x80c04020u, 0};
    DWORD i;
    for (i = 0; i < 3; i++) {
        vertex.specular = COLOURS[i];
        word("form", 0x92);
        word("specular", vertex.specular);
        shown(0x92, &vertex);
        put("\r\n");
    }
}

/* 出た色のアルファは、青の地との混ぜ具合で分かる。 */
static void blended(void) {
    DEVICE(set_render_state)(device, 19, 5);
    DEVICE(set_render_state)(device, 20, 6);
    DEVICE(set_render_state)(device, 27, 1);
    one(0x52, 1);
    one(0xd2, 1);
    DEVICE(set_render_state)(device, 27, 0);
}

static void passes(const char *name) {
    put(name);
    put("\r\n");
    one(0x52, 1);
    one(0xd2, 1);
    only_specular();
    blended();
}

static void version_of(DWORD version) {
    static const DWORD BOX[11] = {44, 0, 0, SIDE, SIDE, 0xbf800000u, 0x3f800000u, 0x40000000u, 0x40000000u, 0, 0x3f800000u};
    DWORD given[20];
    DWORD handle = 0;
    DWORD i;
    open_version(version, SIDE);
    put(at->name);
    put("\r\n");
    DEVICE(set_render_state)(device, 22, 1);
    DEVICE(set_render_state)(device, 29, 1);
    ROOT(create_viewport)(root3d, &view, NULL);
    ROOT(create_material)(root3d, &material, NULL);
    ROOT(create_light)(root3d, &light, NULL);
    DEVICE(add_viewport)(device, view);
    VIEW(view, set_viewport2)(view, BOX);
    DEVICE(set_current_viewport)(device, view);
    shining();
    MATERIAL(material, get_handle)(material, device, &handle);
    for (i = 0; i < 20; i++) {
        given[i] = 0;
    }
    given[0] = 80;
    given[1] = 3;
    given[2] = bits_of(0.5f);
    given[3] = bits_of(1.0f);
    given[4] = bits_of(0.75f);
    given[5] = bits_of(1.0f);
    given[11] = bits_of(1.0f);
    given[19] = 1;
    ON(LIGHT, light, set_light)(light, given);
    DEVICE(set_light_state)(device, 2, 0x00204060u);
    passes("no material no light");
    VIEW(view, add_light)(view, light);
    passes("no material");
    DEVICE(set_light_state)(device, 1, handle);
    passes("material and light");
    say("off", DEVICE(set_light_state)(device, 8, 0));
    put("\r\n");
    passes("colorvertex off");
    VIEW(view, delete_light)(view, light);
    passes("colorvertex off no light");
    say("on", DEVICE(set_light_state)(device, 8, 1));
    put("\r\n");
    passes("material no light");
    word("end", release(view));
    word("end", release(light));
    word("end", release(material));
    close_version();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6ncol: start\r\n");
    open_all(OLD);
    version_of(1);
    end_all();
    put("d3d6ncol: exit\r\n");
    ExitProcess(42);
}
