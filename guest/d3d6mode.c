/*
 * Direct3D 5・6 のソフトウェアの装置のテクスチャの残り: 面の形式・カラーキー・混ぜ方ごとの透明さ・縮めるときの補間。
 */
#include "d3d6pix.h"
#include "texels.h"

int _fltused = 0;

static void *texture;
static DWORD textured;

static struct placed plain[4] = {
    {{0.0f, 0.0f, 0.5f, 1.0f}, 0xffffffffu, 0xff000000u, {0.0f, 0.0f}},
    {{8.0f, 0.0f, 0.5f, 1.0f}, 0x90ffffffu, 0xff000000u, {1.0f, 0.0f}},
    {{0.0f, 8.0f, 0.5f, 1.0f}, 0x40ffffffu, 0xff000000u, {0.0f, 1.0f}},
    {{8.0f, 8.0f, 0.5f, 1.0f}, 0x00ffffffu, 0xff000000u, {1.0f, 1.0f}},
};
static const struct placed TINTED[4] = {
    {{0.0f, 0.0f, 0.5f, 1.0f}, 0xffffffffu, 0xff0c0804u, {0.0f, 0.0f}},
    {{8.0f, 0.0f, 0.5f, 1.0f}, 0x80ff8040u, 0xff0c0804u, {1.0f, 0.0f}},
    {{0.0f, 8.0f, 0.5f, 1.0f}, 0x4080c0ffu, 0xff0c0804u, {0.0f, 1.0f}},
    {{8.0f, 8.0f, 0.5f, 1.0f}, 0x00404040u, 0xff0c0804u, {1.0f, 1.0f}},
};

static void render(DWORD index, DWORD value) {
    DEVICE(set_render_state)(device, index, value);
}

static void use(void *of) {
    if (at->number == 2) {
        DWORD handle = 0;
        if (of != NULL) {
            (*(const DIRECT3DTEXTURE2VTBL *const *)of)->get_handle(of, device, &handle);
        }
        render(1, handle);
    } else {
        ON(DEVICE3, device, set_texture)(device, 0, of);
    }
}

static void clear_seen(DWORD on) {
    render(27, on);
    render(19, on != 0 ? 5 : 2);
    render(20, 1);
}

static void version_of(DWORD version) {
    static const float TIMES[4] = {0.5f, 1.0f, 2.0f, 5.0f};
    DWORD form;
    DWORD value;
    DWORD i;
    textured = version == 0 ? 3 : 0x1c4;
    open_version(version, SIDE);
    put(at->name);
    put("\r\n");
    render(22, 1);
    render(4, 0);
    open_view();
    for (form = 0; form < 7; form++) {
        put(TEXTURES[form].name);
        open_image(at->root, form);
        ((CALL3)SLOT(image, 0))(image, &FACES[7].iid, &texture);
        use(texture);
        put("\r\n");
        scene("point", 5, textured, TINTED, 4, 0);
        render(17, 2);
        render(18, 2);
        scene("linear", 5, textured, TINTED, 4, 0);
        key_image(form, 5);
        put("\r\n");
        scene("off", 5, textured, plain, 4, 0);
        render(41, 1);
        scene("keyed", 5, textured, plain, 4, 0);
        render(17, 1);
        render(18, 1);
        scene("keyed", 5, textured, plain, 4, 0);
        render(41, 0);
        /* 混ぜ方ごとの透明さ。頂点の色もテクスチャの色も、透明さを掛けて見る。 */
        clear_seen(1);
        for (value = 1; value <= 8; value++) {
            if (form == 0 || form == 1 || form == 3 || value == 2) {
                render(21, value);
                word("blend", value);
                scene("", 5, textured, plain, 4, 0);
            }
        }
        render(21, 2);
        clear_seen(0);
        render(29, 1);
        scene("glossy", 5, textured, TINTED, 4, 0);
        render(29, 0);
        if (form == 0) {
            for (i = 0; i < 4; i++) {
                plain[1].uv[0] = plain[3].uv[0] = plain[2].uv[1] = plain[3].uv[1] = TIMES[i];
                for (value = 1; value <= 6; value++) {
                    render(18, value);
                    word("small", i << 4 | value);
                    scene("", 5, textured, plain, 4, 0);
                }
                render(18, 1);
            }
            plain[1].uv[0] = plain[3].uv[0] = plain[2].uv[1] = plain[3].uv[1] = 1.0f;
        }
        use(NULL);
        word("end", release(texture));
        close_image();
    }
    word("view", release(view));
    close_version();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6mode: start\r\n");
    open_all(OLD);
    version_of(0);
    version_of(1);
    end_all();
    put("d3d6mode: exit\r\n");
    ExitProcess(42);
}
