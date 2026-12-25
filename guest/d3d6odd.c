/*
 * Direct3D 5・6 の装置の、順の外れた呼び方: 場面の外の描画、装置に付けていないビューポートの消去、図形の種類と数の外れた描画、選んだビューポートを残した装置の終わり。
 * 現在のビューポートの無い装置に描くと Windows が壊れるので、測らない。
 */
#include "d3d6pix.h"

int _fltused = 0;

static const struct placed QUAD[4] = {
    {{1.0f, 1.0f, 0.25f, 1.0f}, 0xff204080u, 0xff000000u, {0.0f, 0.0f}},
    {{15.0f, 1.0f, 0.5f, 1.0f}, 0xffe01040u, 0xff000000u, {1.0f, 0.0f}},
    {{1.0f, 14.0f, 0.75f, 1.0f}, 0xff10c0f0u, 0xff000000u, {0.0f, 1.0f}},
    {{15.0f, 14.0f, 1.0f, 1.0f}, 0xfff0f020u, 0xff000000u, {1.0f, 1.0f}},
};
static DWORD form;

static void version_of(DWORD version) {
    static const LONG WHOLE[4] = {0, 0, SIDE, SIDE};
    void *other = NULL;
    form = version == 0 ? 3 : 0x1c4;
    open_version(version, SIDE);
    put(at->name);
    put("\r\n");
    DEVICE(set_render_state)(device, 22, 1);
    ROOT(create_viewport)(root3d, &other, NULL);
    DEVICE(add_viewport)(device, other);
    open_view();
    wipe();
    say("clear nothing", VIEW(view, clear)(view, 1, WHOLE, 0));
    say("clear stencil", VIEW(view, clear)(view, 1, WHOLE, 4));
    say("clear odd", VIEW(view, clear)(view, 1, WHOLE, 8));
    dump();
    if (version == 1) {
        wipe();
        say("clear2 nothing", VIEW(view, clear2)(view, 1, WHOLE, 0, 0xffffffffu, 1.0f, 0));
        say("clear2 stencil", VIEW(view, clear2)(view, 1, WHOLE, 4, 0xffffffffu, 1.0f, 0));
        say("clear2 odd", VIEW(view, clear2)(view, 1, WHOLE, 9, 0xffffffffu, 1.0f, 0));
        dump();
    }
    wipe();
    say("no scene", DEVICE(draw_primitive)(device, 5, form, QUAD, 4, 0));
    dump();
    scene("nothing", 5, form, QUAD, 0, 0);
    scene("too few", 5, form, QUAD, 2, 0);
    scene("kind 0", 0, form, QUAD, 4, 0);
    scene("kind 7", 7, form, QUAD, 4, 0);
    say("zero", DEVICE(set_render_state)(device, 0, 1));
    put("\r\n");
    word("view", refs(view));
    word("other", refs(other));
    word("root", refs(root3d));
    word("device", release(device));
    word("view", refs(view));
    word("other", refs(other));
    word("root", refs(root3d));
    word("view", release(view));
    word("other", release(other));
    word("target", release(target));
    word("root", release(root3d));
    put("\r\n");
}

/* 装置に付けていないビューポートと、視野の決まっていないビューポートの消去。Windows が壊れうるので、最後に測る。 */
static void unset(DWORD version) {
    static const LONG WHOLE[4] = {0, 0, SIDE, SIDE};
    void *other = NULL;
    open_version(version, SIDE);
    put(at->name);
    ROOT(create_viewport)(root3d, &other, NULL);
    DEVICE(add_viewport)(device, other);
    wipe();
    say("clear unset", VIEW(other, clear)(other, 1, WHOLE, 1));
    dump();
    DEVICE(delete_viewport)(device, other);
    say("clear lone", VIEW(other, clear)(other, 1, WHOLE, 1));
    word("other", release(other));
    close_version();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6odd: start\r\n");
    open_all(OLD);
    version_of(0);
    version_of(1);
    unset(0);
    unset(1);
    end_all();
    put("d3d6odd: exit\r\n");
    ExitProcess(42);
}
