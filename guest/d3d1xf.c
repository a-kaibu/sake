/*
 * IDirect3D の最初の版の実行バッファの変換と光: 行列の命令、PROCESSVERTICES の TRANSFORM と TRANSFORMLIGHT、光の状態の命令。
 * 描いた画素と、実行の後の dsStatus を書き出す。
 */
#include "d3d1run.h"

int _fltused = 0;

static DWORD world;
static DWORD shift;
static DWORD onward;
static DWORD projection;
static DWORD built;
static void *material;
static void *light;
static DWORD surface_handle;

static DWORD bits_of(float value) {
    return *(DWORD *)(void *)&value;
}

static void matrix(DWORD handle, float sx, float tx, float ty, float zw) {
    float m[16] = {0};
    m[0] = sx;
    m[5] = sx;
    m[10] = 1.0f;
    m[12] = tx;
    m[13] = ty;
    m[11] = zw;
    m[15] = zw == 0.0f ? 1.0f : 0.0f;
    say("set matrix", DEV(set_matrix)(device, handle, m));
    end_line();
}

static void matrix_back(const char *name, DWORD handle) {
    DWORD m[16] = {0};
    put(name);
    say("get", DEV(get_matrix)(device, handle, m));
    words_of(m, 16);
    end_line();
}

/* 変換する前の頂点 (D3DLVERTEX): 位置、予備、色、鏡面の色、テクスチャの座標。 */
static void unlit(float x, float y, float z, DWORD color) {
    push_float(x);
    push_float(y);
    push_float(z);
    push_dword(0);
    push_dword(color);
    push_dword(0);
    push_float(0.0f);
    push_float(0.0f);
}

/* 法線を持つ頂点 (D3DVERTEX)。 */
static void facing(float x, float y, float z) {
    push_float(x);
    push_float(y);
    push_float(z);
    push_float(0.0f);
    push_float(0.0f);
    push_float(-1.0f);
    push_float(0.0f);
    push_float(0.0f);
}

static void state(DWORD opcode, DWORD type, DWORD value) {
    instruction(opcode, 8, 1);
    push_dword(type);
    push_dword(value);
}

static void matrices(void) {
    state(6, 1, world);
    state(6, 2, shift);
    state(6, 3, projection);
}

static void process(DWORD op, DWORD first, DWORD to, DWORD count) {
    instruction(9, 16, 1);
    push_dword(op);
    push_dword(first | to << 16);
    push_dword(count);
    push_dword(0);
}

static void triangle_of(DWORD first) {
    instruction(3, 8, 1);
    push_dword(first | (first + 1) << 16);
    push_dword((first + 2) | 0x700u << 16);
}

static void finish(DWORD vertices, DWORD start) {
    instruction(11, 0, 0);
    say("unlock", BUFFER(unlock)(buffer));
    end_line();
    execute_data(vertices, start, at - start);
}

static void begin(const char *name) {
    put(name);
    end_line();
    lock("lock");
    at = 0;
}

/* 三角形を一つ、`op` の PROCESSVERTICES で作って描く。 */
static void one(const char *name, DWORD op, DWORD flags, float z, float reach) {
    DWORD start;
    begin(name);
    if (op == 0) {
        facing(-0.75f, 0.75f, z);
        facing(reach, 0.5f, z);
        facing(-0.5f, -reach, z);
    } else {
        unlit(-0.75f, 0.75f, z, 0xffff0000u);
        unlit(reach, 0.5f, z, 0xff00ff00u);
        unlit(-0.5f, -reach, z, 0xff0000ffu);
    }
    start = at;
    matrices();
    process(op, 0, 0, 3);
    triangle_of(0);
    finish(3, start);
    run("run", flags);
}

static void transforms(void) {
    matrix(world, 1.0f, 0.0f, 0.0f, 0.0f);
    matrix(shift, 1.0f, 0.0f, 0.0f, 0.0f);
    matrix(projection, 1.0f, 0.0f, 0.0f, 0.0f);
    one("transform identity", 1, 1, 0.5f, 0.75f);
    one("transform update extents", 9, 1, 0.5f, 0.75f);
    matrix(world, 0.5f, 0.25f, -0.25f, 0.0f);
    one("transform world", 1, 1, 0.5f, 0.75f);
    matrix(shift, 1.0f, -0.25f, 0.25f, 0.0f);
    one("transform view", 1, 1, 0.5f, 0.75f);
    matrix(world, 1.0f, 0.0f, 0.0f, 0.0f);
    matrix(shift, 1.0f, 0.0f, 0.0f, 0.0f);
    matrix(projection, 1.0f, 0.0f, 0.0f, 1.0f);
    one("transform perspective", 1, 1, 2.0f, 1.5f);
    matrix(projection, 1.0f, 0.0f, 0.0f, 0.0f);
    one("clipped", 1, 1, 0.5f, 1.75f);
    one("behind", 1, 1, 1.5f, 0.75f);
}

/* 行列の番号は置いた後の中身を追うか、命令の間で中身を変えるとどうなるか。 */
static void followed(void) {
    DWORD start;
    matrix(world, 1.0f, 0.0f, 0.0f, 0.0f);
    begin("set once");
    unlit(-0.75f, 0.75f, 0.5f, 0xffff0000u);
    unlit(0.75f, 0.5f, 0.5f, 0xff00ff00u);
    unlit(-0.5f, -0.75f, 0.5f, 0xff0000ffu);
    start = at;
    matrices();
    finish(3, start);
    run("run", 1);
    matrix(world, 0.5f, 0.0f, 0.0f, 0.0f);
    begin("after change");
    unlit(-0.75f, 0.75f, 0.5f, 0xffff0000u);
    unlit(0.75f, 0.5f, 0.5f, 0xff00ff00u);
    unlit(-0.5f, -0.75f, 0.5f, 0xff0000ffu);
    start = at;
    process(1, 0, 0, 3);
    triangle_of(0);
    finish(3, start);
    run("run", 1);
}

static void loaded(void) {
    DWORD start;
    matrix(world, 0.5f, 0.25f, 0.0f, 0.0f);
    matrix(onward, 1.0f, 0.0f, 0.5f, 0.0f);
    matrix(built, 1.0f, 0.0f, 0.0f, 0.0f);
    begin("load");
    unlit(-0.75f, 0.75f, 0.5f, 0xffff0000u);
    unlit(0.75f, 0.5f, 0.5f, 0xff00ff00u);
    unlit(-0.5f, -0.75f, 0.5f, 0xff0000ffu);
    start = at;
    state(4, built, world);
    matrices();
    state(6, 1, built);
    process(1, 0, 0, 3);
    triangle_of(0);
    finish(3, start);
    run("run", 1);
    matrix_back("loaded", built);
    begin("multiply");
    unlit(-0.75f, 0.75f, 0.5f, 0xffff0000u);
    unlit(0.75f, 0.5f, 0.5f, 0xff00ff00u);
    unlit(-0.5f, -0.75f, 0.5f, 0xff0000ffu);
    start = at;
    instruction(5, 12, 1);
    push_dword(built);
    push_dword(world);
    push_dword(onward);
    state(6, 1, built);
    process(1, 0, 0, 3);
    triangle_of(0);
    finish(3, start);
    run("run", 1);
    matrix_back("multiplied", built);
    matrix(world, 1.0f, 0.0f, 0.0f, 0.0f);
}

/* 頂点を作る範囲を分け、間で行列を変える。 */
static void halves(void) {
    DWORD start;
    DWORD i;
    matrix(world, 0.5f, -0.5f, 0.5f, 0.0f);
    matrix(onward, 0.5f, 0.5f, -0.5f, 0.0f);
    begin("halves");
    for (i = 0; i < 2; i++) {
        unlit(-0.75f, 0.75f, 0.5f, 0xffff0000u);
        unlit(0.75f, 0.5f, 0.5f, 0xff00ff00u);
        unlit(-0.5f, -0.75f, 0.5f, 0xff0000ffu);
    }
    start = at;
    matrices();
    process(1, 0, 0, 3);
    state(6, 1, onward);
    process(1, 3, 3, 3);
    triangle_of(0);
    triangle_of(3);
    finish(6, start);
    run("run", 1);
    matrix(world, 1.0f, 0.0f, 0.0f, 0.0f);
}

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
    say("material", (*(const DIRECT3DVTBL *const *)root3d)->create_material(root3d, &material, NULL));
    say("set", ON(MATERIAL1, material, set_material)(material, given));
    say("handle", ON(MATERIAL1, material, get_handle)(material, device, &surface_handle));
    end_line();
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
    say("light", (*(const DIRECT3DVTBL *const *)root3d)->create_light(root3d, &light, NULL));
    say("set", ON(LIGHT, light, set_light)(light, given));
    end_line();
}

/* 光の状態の命令を `count` 個置いて、法線のある三角形を作る。 */
static void lit(const char *name, DWORD count, DWORD material_handle, DWORD ambient) {
    DWORD start;
    begin(name);
    facing(-0.75f, 0.75f, 0.5f);
    facing(0.75f, 0.5f, 0.5f);
    facing(-0.5f, -0.75f, 0.5f);
    start = at;
    matrices();
    if (count > 0) {
        state(7, 2, ambient);
    }
    if (count > 1) {
        state(7, 1, material_handle);
    }
    process(0, 0, 0, 3);
    triangle_of(0);
    finish(3, start);
    run("run", 1);
}

static void lights(void) {
    shining();
    lit("lit no state", 0, 0, 0);
    lit("lit ambient", 1, 0, 0x00204060u);
    lit("lit material no light", 2, surface_handle, 0x00204060u);
    say("add light", VIEW(add_light)(view, light));
    end_line();
    lit("lit", 2, surface_handle, 0x00204060u);
    lit("lit kept", 0, 0, 0);
    lit("lit zero material", 2, 0, 0x00204060u);
    one("lit transform only", 1, 1, 0.5f, 0.75f);
    say("delete light", VIEW(delete_light)(view, light));
    end_line();
}

/* 光の向きと種類を変え、鏡面の描画の状態を変える。 */
static void more_lights(void) {
    DWORD given[20];
    DWORD start;
    DWORD i;
    DWORD specular;
    say("add light", VIEW(add_light)(view, light));
    end_line();
    for (specular = 0; specular < 2; specular++) {
        word("specular", specular);
        end_line();
        begin("lit at angle");
        facing(-0.75f, 0.75f, 0.5f);
        facing(0.75f, 0.5f, 0.5f);
        facing(-0.5f, -0.75f, 0.5f);
        start = at;
        state(8, 29, specular);
        matrices();
        state(7, 2, 0x00204060u);
        state(7, 1, surface_handle);
        process(0, 0, 0, 3);
        triangle_of(0);
        finish(3, start);
        run("run", 1);
    }
    for (i = 0; i < 20; i++) {
        given[i] = 0;
    }
    given[0] = 80;
    given[1] = 1;
    given[2] = bits_of(1.0f);
    given[3] = bits_of(1.0f);
    given[4] = bits_of(1.0f);
    given[8] = bits_of(-0.25f);
    given[12] = bits_of(100.0f);
    given[15] = bits_of(1.0f);
    given[19] = 1;
    say("point", ON(LIGHT, light, set_light)(light, given));
    end_line();
    lit("lit point", 2, surface_handle, 0x00204060u);
    say("delete light", VIEW(delete_light)(view, light));
    end_line();
}

static void set_status(DWORD flags, DWORD status) {
    instruction(14, 24, 1);
    push_dword(flags);
    push_dword(status);
    push_dword(0x100);
    push_dword(0x100);
    push_dword(0);
    push_dword(0);
}

/* 状態を戻してから小さな三角形を作り、実行の旗ごとの dsStatus を見る。 */
static void small_one(const char *name, DWORD op, DWORD flags, DWORD reset) {
    DWORD start;
    begin(name);
    unlit(-0.25f, 0.25f, 0.5f, 0xffff0000u);
    unlit(0.25f, 0.125f, 0.5f, 0xff00ff00u);
    unlit(-0.125f, -0.25f, 0.5f, 0xff0000ffu);
    start = at;
    if (reset != 0) {
        set_status(reset, 0);
    }
    matrices();
    process(op, 0, 0, 3);
    triangle_of(0);
    finish(3, start);
    run("run", flags);
}

static void statuses(void) {
    matrix(world, 1.0f, 0.0f, 0.0f, 0.0f);
    small_one("reset status", 1, 1, 1);
    small_one("reset extents", 1, 1, 2);
    small_one("reset both", 1, 1, 3);
    small_one("reset both, update extents", 9, 1, 3);
    small_one("reset both, unclipped", 1, 2, 3);
    small_one("no reset", 1, 1, 0);
}

/* 分岐: 状態が 0 の時と違う時に、一つ目の三角形を飛ばす。 */
static void branched(const char *name, DWORD mask, DWORD value, DWORD negate, DWORD offset) {
    DWORD start;
    begin(name);
    unlit(-0.75f, 0.75f, 0.5f, 0xffff0000u);
    unlit(0.0f, 0.75f, 0.5f, 0xff00ff00u);
    unlit(-0.75f, 0.0f, 0.5f, 0xff0000ffu);
    unlit(0.0f, 0.0f, 0.5f, 0xffffff00u);
    unlit(0.75f, 0.0f, 0.5f, 0xff00ffffu);
    unlit(0.0f, -0.75f, 0.5f, 0xffff00ffu);
    start = at;
    set_status(3, 0);
    matrices();
    process(1, 0, 0, 6);
    instruction(12, 16, 1);
    push_dword(mask);
    push_dword(value);
    push_dword(negate);
    push_dword(offset);
    triangle_of(0);
    triangle_of(3);
    finish(6, start);
    run("run", 1);
}

static void branches(void) {
    branched("branch over one", 0, 0, 0, 32);
    branched("branch negated", 0, 0, 1, 32);
    branched("branch mask not met", 0x01000000u, 0, 0, 32);
    branched("branch mask met", 0x01000000u, 0x01000000u, 0, 32);
    branched("branch zero offset", 0, 0, 0, 0);
}

/* MATRIXLOAD だけを置くか、三角形の後に置く。 */
static void loads(void) {
    DWORD start;
    matrix(world, 1.0f, 0.0f, 0.0f, 0.0f);
    begin("load alone");
    start = at;
    state(4, built, world);
    finish(0, start);
    run("run", 1);
    matrix_back("loaded alone", built);
    begin("load after triangle");
    unlit(-0.75f, 0.75f, 0.5f, 0xffff0000u);
    unlit(0.75f, 0.5f, 0.5f, 0xff00ff00u);
    unlit(-0.5f, -0.75f, 0.5f, 0xff0000ffu);
    start = at;
    matrices();
    process(1, 0, 0, 3);
    triangle_of(0);
    state(4, built, world);
    finish(3, start);
    run("run", 1);
}

/* 状態と範囲を置き直してから、頂点を作るだけか、三角形を何度か描くか。`reach` は右と上の頂点の端。 */
static void extent_one(const char *name, DWORD reset, float reach, float depth, DWORD draws, DWORD flags) {
    DWORD start;
    DWORD i;
    begin(name);
    unlit(-0.25f, 0.25f, depth, 0xffff0000u);
    unlit(reach, 0.125f, depth, 0xff00ff00u);
    unlit(-0.125f, -0.25f, depth, 0xff0000ffu);
    start = at;
    if (reset != 0) {
        set_status(reset, 0);
    }
    matrices();
    process(1, 0, 0, 3);
    for (i = 0; i < draws; i++) {
        triangle_of(0);
    }
    finish(3, start);
    run("run", flags);
}

/* 外側の符号を、左・上・手前・奥と、全てが外の時で別々に見る。 */
static void outside(const char *name, float x, float y, float z, DWORD draws, DWORD flags) {
    DWORD start;
    DWORD i;
    begin(name);
    unlit(x, y, z, 0xffff0000u);
    unlit(x + 0.25f, y, z, 0xff00ff00u);
    unlit(x, y - 0.25f, z, 0xff0000ffu);
    start = at;
    set_status(3, 0);
    matrices();
    process(1, 0, 0, 3);
    for (i = 0; i < draws; i++) {
        triangle_of(0);
    }
    finish(3, start);
    run("run", flags);
}

static void extents(void) {
    DWORD start;
    matrix(world, 1.0f, 0.0f, 0.0f, 0.0f);
    extent_one("process only", 3, 0.25f, 0.5f, 0, 1);
    extent_one("process only again", 0, 0.25f, 0.5f, 0, 1);
    extent_one("drawn once", 3, 0.25f, 0.5f, 1, 1);
    extent_one("drawn twice", 3, 0.25f, 0.5f, 2, 1);
    begin("triangle without process");
    start = at;
    triangle_of(0);
    finish(3, start);
    run("run", 1);
    begin("status only");
    start = at;
    set_status(3, 0x20);
    finish(0, start);
    run("run", 1);
    outside("out left", -1.5f, 0.0f, 0.5f, 1, 1);
    outside("out top", 0.0f, 1.5f, 0.5f, 1, 1);
    outside("out near", 0.0f, 0.0f, -0.5f, 1, 1);
    outside("out far", 0.0f, 0.0f, 1.5f, 1, 1);
    outside("out right, no draw", 1.5f, 0.0f, 0.5f, 0, 1);
    outside("part right", 0.875f, 0.0f, 0.5f, 1, 1);
    outside("part left, unclipped, no draw", -1.125f, 0.0f, 0.5f, 0, 2);
}

static void buffers(void) {
    DWORD desc[5] = {20, 1, 0, 1024, 0};
    say("create", DEV(create_execute_buffer)(device, desc, &buffer, NULL));
    say("world", DEV(create_matrix)(device, &world));
    say("view", DEV(create_matrix)(device, &shift));
    say("projection", DEV(create_matrix)(device, &projection));
    say("onward", DEV(create_matrix)(device, &onward));
    say("built", DEV(create_matrix)(device, &built));
    end_line();
    transforms();
    followed();
    loaded();
    halves();
    lights();
    more_lights();
    statuses();
    loads();
    branches();
    extents();
    say("release", (HRESULT)release(buffer));
    end_line();
}

void entry(void) {
    HRESULT hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d1xf: start\r\n");
    open_all(OLD);
    hr = ((CALL3)SLOT(dd[3], 0))(dd[3], &D3DS[0].iid, &root3d);
    say("root", hr);
    end_line();
    open_device();
    viewport();
    buffers();
    say("delete", DEV(delete_viewport)(device, view));
    end_line();
    word("material", release(material));
    word("light", release(light));
    word("view", release(view));
    word("device", release(device));
    word("target", release(target));
    end_line();
    word("root", release(root3d));
    end_line();
    end_all();
    put("d3d1xf: exit\r\n");
    ExitProcess(42);
}
