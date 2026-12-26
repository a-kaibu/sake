/*
 * Direct3D 5・6 の装置の Begin・Vertex・Index・End の組: 順の外れた呼び方、索引つきの組、旗、図形の種類。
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

static void batches(void) {
    DWORD i;
    wipe();
    say("scene", DEVICE(begin_scene)(device));
    say("scene", DEVICE(begin_scene)(device));
    say("begin", DEVICE(begin)(device, 4, form, 0));
    say("begin", DEVICE(begin)(device, 4, form, 0));
    say("draw", DEVICE(draw_primitive)(device, 5, form, QUAD, 4, 0));
    for (i = 0; i < 3; i++) {
        say("vertex", DEVICE(vertex)(device, &QUAD[i]));
    }
    say("end", DEVICE(end)(device, 0));
    say("end", DEVICE(end)(device, 0));
    dump();
    wipe();
    say("begin", DEVICE(begin_indexed)(device, 4, form, QUAD, 4, 0));
    for (i = 0; i < 6; i++) {
        static const DWORD INDICES[6] = {0, 1, 2, 2, 1, 3};
        say("index", DEVICE(index)(device, INDICES[i]));
    }
    say("end", DEVICE(end)(device, 0));
    dump();
    wipe();
    say("begin", DEVICE(begin)(device, 5, form, 4));
    for (i = 0; i < 4; i++) {
        say("vertex", DEVICE(vertex)(device, &QUAD[i]));
    }
    say("end", DEVICE(end)(device, 0));
    dump();
    say("begin", DEVICE(begin)(device, 4, form, 0));
    say("empty", DEVICE(end)(device, 0));
    say("begin", DEVICE(begin)(device, 0, form, 0));
    say("begin", DEVICE(begin)(device, 7, form, 0));
    say("scene", DEVICE(end_scene)(device));
    say("scene", DEVICE(end_scene)(device));
    put("\r\n");
}

static void version_of(DWORD version) {
    form = version == 0 ? 3 : 0x1c4;
    open_version(version, SIDE);
    put(at->name);
    put("\r\n");
    DEVICE(set_render_state)(device, 22, 1);
    open_view();
    batches();
    word("view", release(view));
    close_version();
}

/* Begin の前の頂点と索引。Windows が壊れうるので、最後に測る。 */
static void alone(DWORD version) {
    open_version(version, SIDE);
    put(at->name);
    say("vertex", DEVICE(vertex)(device, &QUAD[0]));
    say("index", DEVICE(index)(device, 0));
    say("end", DEVICE(end)(device, 0));
    put("\r\n");
    close_version();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6pair: start\r\n");
    open_all(OLD);
    version_of(0);
    version_of(1);
    alone(0);
    alone(1);
    end_all();
    put("d3d6pair: exit\r\n");
    ExitProcess(42);
}
