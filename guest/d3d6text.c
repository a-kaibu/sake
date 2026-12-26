/*
 * Direct3D 5・6 のソフトウェアの装置のテクスチャ: 番号、レンダーステートと段の状態の関わり、混ぜ方・補間・端の扱い・遠近。
 */
#include "d3d6pix.h"

int _fltused = 0;

#define TEXELS 4

static const struct form TEXTURES[4] = {IS_RGB32, IS_ARGB32, IS_RGB565, IS_A1RGB5};
static const DWORD PATTERN[TEXELS * TEXELS] = {
    0xff102030u, 0x80f04080u, 0x40a0c0e0u, 0xff3060f0u, 0x00ff8040u, 0xffffffffu, 0xc0208060u, 0x20c01010u,
    0xffe0e020u, 0x9040a0ffu, 0xff000000u, 0x7090d050u, 0xff6010b0u, 0x30ffc080u, 0xff20f0a0u, 0xe0807060u,
};
static void *texture;
static void *image;
static DWORD handle;
/* 変換の済んだ頂点の形。版 2 は種類の番号、版 3 は FVF。 */
static DWORD textured;

/* 斜めに並んだ二つの三角形。四隅で色・透明さ・遠近が違う。 */
static const struct placed QUAD[4] = {
    {{0.0f, 0.0f, 0.5f, 1.0f}, 0xffffffffu, 0xff000000u, {0.0f, 0.0f}},
    {{16.0f, 0.0f, 0.5f, 0.5f}, 0x80ff8040u, 0xff000000u, {1.5f, 0.0f}},
    {{0.0f, 16.0f, 0.5f, 0.25f}, 0x4080c0ffu, 0xff000000u, {-0.5f, 2.0f}},
    {{16.0f, 16.0f, 0.5f, 1.0f}, 0x00404040u, 0xff000000u, {1.5f, 2.0f}},
};

static DWORD packed(DWORD color, DWORD form) {
    if (form == 2) {
        return (color >> 8 & 0xf800) | (color >> 5 & 0x7e0) | (color >> 3 & 0x1f);
    }
    if (form == 3) {
        return (color >> 16 & 0x8000) | (color >> 9 & 0x7c00) | (color >> 6 & 0x3e0) | (color >> 3 & 0x1f);
    }
    return color;
}

static void open_texture(DWORD form) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, TEXELS, TEXELS, 0, {TEXTURE | SYSTEM, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    DWORD bytes = form < 2 ? 4 : 2;
    BYTE *pixels;
    DWORD i;
    for (i = 0; i < 7; i++) {
        wanted.format[i] = TEXTURES[form].format[i];
    }
    put(TEXTURES[form].name);
    word("make", (DWORD)make(at->root, &wanted, &image));
    pixels = open_pixels(image);
    for (i = 0; i < TEXELS * TEXELS; i++) {
        store(pixels + i / TEXELS * got[4] + i % TEXELS * bytes, bytes, packed(PATTERN[i], form));
    }
    close_pixels(image);
    word("ask", (DWORD)((CALL3)SLOT(image, 0))(image, &FACES[7].iid, &texture));
    put("\r\n");
}

/* テクスチャを据える。版 2 は番号のレンダーステート、版 3 は SetTexture。 */
static void use(void *of) {
    if (at->number == 2) {
        handle = 0;
        if (of != NULL) {
            say("handle", (*(const DIRECT3DTEXTURE2VTBL *const *)of)->get_handle(of, device, &handle));
            word("some", handle != 0);
        }
        say("use", DEVICE(set_render_state)(device, 1, handle));
    } else {
        say("use", ON(DEVICE3, device, set_texture)(device, 0, of));
    }
    put("\r\n");
}

static void stages(void) {
    DWORD i;
    if (at->number == 2) {
        return;
    }
    put("    stage");
    for (i = 1; i <= 18; i++) {
        DWORD value = 0x5a5a5a5au;
        ON(DEVICE3, device, get_texture_stage_state)(device, 0, i, &value);
        put(" ");
        put_hex(value);
    }
    put("\r\n");
}

static void renders(void) {
    static const DWORD STATES[] = {1, 3, 4, 5, 6, 17, 18, 21, 27, 43, 44, 45, 46, 48, 49};
    DWORD i;
    put("    render");
    for (i = 0; i < sizeof STATES / sizeof STATES[0]; i++) {
        DWORD value = 0x5a5a5a5au;
        DEVICE(get_render_state)(device, STATES[i], &value);
        put(" ");
        put_hex(STATES[i] == 1 ? value != 0 : value);
    }
    put("\r\n");
}

/* 状態 `index` を `from` から `to` まで置いて描く。 */
static void sweep(const char *name, DWORD index, DWORD from, DWORD to, DWORD back) {
    DWORD value;
    for (value = from; value <= to; value++) {
        say(name, DEVICE(set_render_state)(device, index, value));
        word("value", value);
        put("\r\n");
        stages();
        scene("quad", 5, textured, QUAD, 4, 0);
    }
    DEVICE(set_render_state)(device, index, back);
}

/* 版 3 の段の状態を置くと、レンダーステートがどう読めるか。 */
static void set_stage(DWORD index, DWORD value) {
    say("stage", ON(DEVICE3, device, set_texture_stage_state)(device, 0, index, value));
    word("index", index);
    word("value", value);
    put("\r\n");
    stages();
    renders();
    scene("quad", 5, textured, QUAD, 4, 0);
}

static void version_of(DWORD version) {
    DWORD form;
    textured = version == 0 ? 3 : 0x1c4;
    open_version(version, SIDE);
    put(at->name);
    put("\r\n");
    DEVICE(set_render_state)(device, 22, 1);
    open_view();
    renders();
    stages();
    scene("bare", 5, textured, QUAD, 4, 0);
    for (form = 0; form < 4; form++) {
        open_texture(form);
        use(texture);
        word("refs", refs(texture));
        word("image", refs(image));
        put("\r\n");
        renders();
        scene("quad", 5, textured, QUAD, 4, 0);
        if (form == 1) {
            sweep("far", 4, 0, 1, 0);
            sweep("blend", 21, 0, 9, 2);
            DEVICE(set_render_state)(device, 27, 1);
            sweep("source", 19, 1, 6, 2);
            DEVICE(set_render_state)(device, 27, 0);
            sweep("large", 17, 0, 7, 1);
            sweep("small", 18, 0, 7, 1);
            sweep("address", 3, 1, 4, 1);
            sweep("across", 44, 1, 4, 1);
            sweep("down", 45, 1, 4, 1);
            sweep("wrap", 5, 0, 1, 0);
            sweep("wrap", 6, 0, 1, 0);
            DEVICE(set_render_state)(device, 43, 0xffff0000u);
        }
        use(NULL);
        word("refs", refs(texture));
        scene("none", 5, textured, QUAD, 4, 0);
        word("end", release(texture));
        word("end", release(image));
        put("\r\n");
    }
    if (version == 1) {
        open_texture(1);
        use(texture);
        set_stage(16, 2);
        set_stage(16, 1);
        set_stage(17, 2);
        set_stage(17, 1);
        set_stage(18, 2);
        set_stage(18, 1);
        set_stage(12, 3);
        set_stage(13, 1);
        set_stage(14, 2);
        set_stage(1, 2);
        set_stage(1, 7);
        set_stage(2, 0);
        set_stage(3, 2);
        set_stage(4, 4);
        set_stage(1, 1);
        DEVICE(set_render_state)(device, 21, 2);
        stages();
        scene("quad", 5, textured, QUAD, 4, 0);
        use(NULL);
        word("end", release(texture));
        word("end", release(image));
    }
    word("view", release(view));
    close_version();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6text: start\r\n");
    open_all(OLD);
    version_of(0);
    version_of(1);
    end_all();
    put("d3d6text: exit\r\n");
    ExitProcess(42);
}
