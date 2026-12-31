/*
 * Direct3D 5・6 の装置の、番号や順の外れた状態の呼び方: 無い番号の光の状態とレンダーステート、索引の無い組への Index、
 * 頂点を足した後の二度目の Begin、0 でない旗の End、法線と色の両方を持つ頂点の描画。
 * 現在のビューポートの無い装置に描くことと、索引の組への Vertex (End の後で落ちる) は Windows が壊れるので、測らない。256 からのレンダーステートは書かない。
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

static void read_light(DWORD index) {
    DWORD value = 0x5a5a5a5au;
    say("light index", (HRESULT)index);
    say("get", DEVICE(get_light_state)(device, index, &value));
    word("value", value);
}

static void read_render(DWORD index) {
    DWORD value = 0x5a5a5a5au;
    say("render index", (HRESULT)index);
    say("get", DEVICE(get_render_state)(device, index, &value));
    word("value", value);
}

static void states(void) {
    static const DWORD LIGHTS[6] = {0, 1, 8, 9, 10, 100};
    static const DWORD RENDERS[10] = {0, 20, 100, 135, 136, 152, 153, 200, 254, 255};
    DWORD i;
    for (i = 0; i < 6; i++) {
        read_light(LIGHTS[i]);
        put("\r\n");
    }
    say("set ambient", DEVICE(set_light_state)(device, 2, 0x00405060u));
    read_light(2);
    put("\r\n");
    for (i = 0; i < 10; i++) {
        read_render(RENDERS[i]);
        say("set", DEVICE(set_render_state)(device, RENDERS[i], 7));
        read_render(RENDERS[i]);
        put("\r\n");
    }
}

/* 索引の組に `count` 本の索引を足して終える。 */
static void few(DWORD count) {
    DWORD i;
    say("begin indexed", DEVICE(begin_indexed)(device, 4, form, QUAD, 4, 0));
    for (i = 0; i < count; i++) {
        say("index", DEVICE(index)(device, i));
    }
    wipe();
    say("end", DEVICE(end)(device, 0));
    dump();
}

/* 索引の無い組に `before` 頂点の後で `count` 本の索引を足し、`after` 頂点を足して終える。`early` なら最初にも索引を足す。 */
static void late(DWORD early, DWORD before, DWORD count, DWORD after) {
    DWORD i;
    say("begin", DEVICE(begin)(device, 4, form, 0));
    if (early != 0) {
        say("early index", DEVICE(index)(device, 0));
    }
    for (i = 0; i < before; i++) {
        say("vertex", DEVICE(vertex)(device, &QUAD[i]));
    }
    for (i = 0; i < count; i++) {
        say("index", DEVICE(index)(device, i));
    }
    for (i = 0; i < after; i++) {
        say("vertex", DEVICE(vertex)(device, &QUAD[before + i]));
    }
    wipe();
    say("end", DEVICE(end)(device, 0));
    dump();
}

static void batches(void) {
    DWORD i;
    say("scene", DEVICE(begin_scene)(device));
    /* 索引の無い組への Index。 */
    say("begin", DEVICE(begin)(device, 4, form, 0));
    say("index", DEVICE(index)(device, 0));
    for (i = 0; i < 3; i++) {
        say("vertex", DEVICE(vertex)(device, &QUAD[i]));
    }
    wipe();
    say("end", DEVICE(end)(device, 0));
    dump();
    /* 頂点を足した後の、索引の無い組への Index と、その後の End。 */
    say("begin", DEVICE(begin)(device, 4, form, 0));
    for (i = 0; i < 3; i++) {
        say("vertex", DEVICE(vertex)(device, &QUAD[i]));
    }
    say("late index", DEVICE(index)(device, 0));
    say("vertex after", DEVICE(vertex)(device, &QUAD[3]));
    wipe();
    say("end", DEVICE(end)(device, 0));
    say("end again", DEVICE(end)(device, 0));
    dump();
    /* 頂点を足した後の二度目の Begin。 */
    say("begin", DEVICE(begin)(device, 4, form, 0));
    say("vertex", DEVICE(vertex)(device, &QUAD[1]));
    say("again", DEVICE(begin)(device, 4, form, 0));
    for (i = 0; i < 3; i++) {
        say("vertex", DEVICE(vertex)(device, &QUAD[i]));
    }
    wipe();
    say("end", DEVICE(end)(device, 0));
    dump();
    /* 索引の無い組に、頂点の後で索引を足して描く。 */
    say("begin", DEVICE(begin)(device, 4, form, 0));
    for (i = 0; i < 4; i++) {
        say("vertex", DEVICE(vertex)(device, &QUAD[i]));
    }
    for (i = 1; i < 4; i++) {
        say("late index", DEVICE(index)(device, i));
    }
    say("index past", DEVICE(index)(device, 4));
    wipe();
    say("end", DEVICE(end)(device, 0));
    dump();
    /* 索引の組の、頂点の数の外の索引。 */
    say("begin indexed", DEVICE(begin_indexed)(device, 4, form, QUAD, 3, 0));
    say("index", DEVICE(index)(device, 0));
    say("index", DEVICE(index)(device, 1));
    say("index past", DEVICE(index)(device, 3));
    say("index", DEVICE(index)(device, 2));
    wipe();
    say("end", DEVICE(end)(device, 0));
    dump();
    few(1);
    few(2);
    few(3);
    late(0, 3, 3, 0);
    late(0, 3, 3, 1);
    late(0, 4, 2, 0);
    late(1, 3, 3, 0);
    /* 0 でない旗の End。 */
    say("begin", DEVICE(begin)(device, 4, form, 0));
    for (i = 0; i < 3; i++) {
        say("vertex", DEVICE(vertex)(device, &QUAD[i]));
    }
    wipe();
    say("end 1", DEVICE(end)(device, 1));
    dump();
    wipe();
    say("end 0", DEVICE(end)(device, 0));
    dump();
    /* 索引を足さない索引の組と、点の索引の組。 */
    say("begin indexed", DEVICE(begin_indexed)(device, 4, form, QUAD, 4, 0));
    say("end none", DEVICE(end)(device, 0));
    say("begin indexed", DEVICE(begin_indexed)(device, 1, form, QUAD, 4, 0));
    for (i = 0; i < 4; i++) {
        say("index", DEVICE(index)(device, i));
    }
    wipe();
    say("end points", DEVICE(end)(device, 0));
    dump();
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
    states();
    word("view", release(view));
    close_version();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6guard: start\r\n");
    open_all(OLD);
    version_of(0);
    version_of(1);
    end_all();
    put("d3d6guard: exit\r\n");
    ExitProcess(42);
}
