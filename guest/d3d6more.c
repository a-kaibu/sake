/*
 * Direct3D 5・6 の装置の描画先の付け替え、据えたテクスチャと検証。
 */
#include "d3d6pix.h"
#include "texels.h"

int _fltused = 0;

static const struct placed QUAD[4] = {
    {{1.0f, 1.0f, 0.25f, 1.0f}, 0xff204080u, 0xff000000u, {0.0f, 0.0f}},
    {{15.0f, 1.0f, 0.5f, 1.0f}, 0xffe01040u, 0xff000000u, {1.0f, 0.0f}},
    {{1.0f, 14.0f, 0.75f, 1.0f}, 0xff10c0f0u, 0xff000000u, {0.0f, 1.0f}},
    {{15.0f, 14.0f, 1.0f, 1.0f}, 0xfff0f020u, 0xff000000u, {1.0f, 1.0f}},
};

static void targets(DWORD form) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 8, 8, 0, {PLAIN | SYSTEM | 0x2000, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    struct wanted plain = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 8, 8, 0, {PLAIN | SYSTEM, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    void *second = NULL;
    void *flat = NULL;
    void *got_target = NULL;
    void *first = target;
    DWORD i;
    for (i = 0; i < 7; i++) {
        wanted.format[i] = plain.format[i] = SOFT_COLOR.format[i];
    }
    make(at->root, &wanted, &second);
    make(at->root, &plain, &flat);
    say("target", DEVICE(get_render_target)(device, &got_target));
    word("same", got_target == target);
    word("refs", refs(target));
    word("left", release(got_target));
    say("null", DEVICE(set_render_target)(device, NULL, 0));
    say("flat", DEVICE(set_render_target)(device, flat, 0));
    say("change", DEVICE(set_render_target)(device, second, 0));
    word("old", refs(first));
    word("new", refs(second));
    got_target = NULL;
    say("target", DEVICE(get_render_target)(device, &got_target));
    word("same", got_target == second);
    word("left", release(got_target));
    put("\r\n");
    scene("beyond", 5, form, QUAD, 4, 0);
    say("back", DEVICE(set_render_target)(device, first, 0));
    word("old", refs(first));
    word("new", release(second));
    word("flat", release(flat));
    put("\r\n");
    scene("again", 5, form, QUAD, 4, 0);
}

/* 版 3 の段に据えたテクスチャと、段の組の検証。 */
static void bound(void) {
    void *texture = NULL;
    void *got = (void *)0x5a5a5a5a;
    DWORD passes = 9;
    say("none", ON(DEVICE3, device, get_texture)(device, 0, &got));
    word("out", (DWORD)got);
    open_image(at->root, 0);
    ((CALL3)SLOT(image, 0))(image, &FACES[7].iid, &texture);
    say("use", ON(DEVICE3, device, set_texture)(device, 0, texture));
    word("refs", refs(texture));
    say("bound", ON(DEVICE3, device, get_texture)(device, 0, &got));
    word("same", got == texture);
    word("refs", refs(texture));
    word("left", release(got));
    got = (void *)0x5a5a5a5a;
    say("stage", ON(DEVICE3, device, get_texture)(device, 1, &got));
    word("out", (DWORD)got);
    got = (void *)0x5a5a5a5a;
    say("beyond", ON(DEVICE3, device, get_texture)(device, 8, &got));
    word("out", (DWORD)got);
    say("validate", ON(DEVICE3, device, validate_device)(device, &passes));
    word("passes", passes);
    ON(DEVICE3, device, set_texture)(device, 0, NULL);
    word("texture", release(texture));
    word("image", release(image));
    put("\r\n");
}

static void version_of(DWORD version) {
    DWORD form = version == 0 ? 3 : 0x1c4;
    open_version(version, SIDE);
    put(at->name);
    put("\r\n");
    DEVICE(set_render_state)(device, 22, 1);
    open_view();
    targets(form);
    if (version == 1) {
        bound();
    }
    word("end", release(view));
    close_version();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6more: start\r\n");
    open_all(OLD);
    version_of(0);
    version_of(1);
    end_all();
    put("d3d6more: exit\r\n");
    ExitProcess(42);
}
