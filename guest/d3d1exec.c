/*
 * IDirect3D の最初の版のビューポートと実行バッファ: 記述の答え、SetExecuteData の往復、画面の座標の頂点 (PROCESSVERTICES の COPY) と
 * 三角形・線・点の描画、実行の後の状態。番地は値で書かない。
 */
#include "ddpix.h"
#include "d3dim.h"

int _fltused = 0;

static const GUID SOFT_RGB = {0xa4665c60u, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const struct form COLOR = IS_RGB32;

#define SIDE 16
#define DEV(method) ON(DEVICE1, device, method)
#define VIEW(method) ON(VIEWPORT1, view, method)
#define BUFFER(method) ON(EXECUTE, buffer, method)

typedef struct {
    UNKNOWN(void);
    METHOD(initialize, void *self, void *, void *);
    METHOD(lock, void *self, void *);
    METHOD(unlock, void *self);
    METHOD(set_execute_data, void *self, void *);
    METHOD(get_execute_data, void *self, void *);
    METHOD(validate, void *self, void *, void *, void *, DWORD);
    METHOD(optimize, void *self, DWORD);
} EXECUTE_VTBL;

static void *root3d;
static void *target;
static void *device;
static void *view;
static void *buffer;
static BYTE *data;
static DWORD at;

static void say(const char *name, HRESULT hr) {
    put("  ");
    put(name);
    word("hr", (DWORD)hr);
}

static void end_line(void) {
    put("\r\n");
}

static void words_of(const DWORD *from, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        put(" ");
        put_hex(from[i]);
    }
}

static void wipe(void) {
    BYTE *pixels = open_pixels(target);
    DWORD x;
    DWORD y;
    for (y = 0; y < SIDE; y++) {
        for (x = 0; x < SIDE; x++) {
            store(pixels + y * got[4] + x * 4, 4, 0x102030u);
        }
    }
    close_pixels(target);
}

static void dump(void) {
    BYTE *pixels = open_pixels(target);
    DWORD x;
    DWORD y;
    for (y = 0; y < SIDE; y++) {
        DWORD some = 0;
        for (x = 0; x < SIDE; x++) {
            some |= load(pixels + y * got[4] + x * 4, 4) != 0x102030u;
        }
        if (!some) {
            continue;
        }
        put("    row");
        word("y", y);
        for (x = 0; x < SIDE; x++) {
            DWORD value = load(pixels + y * got[4] + x * 4, 4);
            put(" ");
            digits(value >> 16 & 0xff);
            digits(value >> 8 & 0xff);
            digits(value & 0xff);
        }
        end_line();
    }
    close_pixels(target);
}

static void push_dword(DWORD value) {
    *(DWORD *)(void *)(data + at) = value;
    at += 4;
}

static void push_float(float value) {
    push_dword(*(DWORD *)(void *)&value);
}

static void instruction(DWORD opcode, DWORD size, DWORD count) {
    push_dword(opcode | size << 8 | count << 16);
}

/* 画面の座標の頂点 (D3DTLVERTEX)。 */
static void placed(float x, float y, DWORD color) {
    push_float(x);
    push_float(y);
    push_float(0.5f);
    push_float(1.0f);
    push_dword(color);
    push_dword(0);
    push_float(0.0f);
    push_float(0.0f);
}

static void lock(const char *name) {
    DWORD desc[5] = {20, 0, 0, 0, 0};
    HRESULT hr = BUFFER(lock)(buffer, desc);
    say(name, hr);
    word("size", desc[0]);
    word("flags", desc[1]);
    word("caps", desc[2]);
    word("bytes", desc[3]);
    word("data", desc[4] != 0);
    end_line();
    data = (BYTE *)desc[4];
}

static void execute_data(DWORD vertices, DWORD start, DWORD length) {
    DWORD given[12] = {48, 0, vertices, start, length, 0, 0, 0, 0, 0, 0, 0};
    DWORD back[12] = {48, 0x5a5a5a5a, 0x5a5a5a5a, 0x5a5a5a5a, 0x5a5a5a5a, 0x5a5a5a5a, 0x5a5a5a5a, 0x5a5a5a5a, 0x5a5a5a5a, 0x5a5a5a5a, 0x5a5a5a5a, 0x5a5a5a5a};
    say("set data", BUFFER(set_execute_data)(buffer, given));
    end_line();
    say("get data", BUFFER(get_execute_data)(buffer, back));
    words_of(back, 12);
    end_line();
}

static void run(const char *name, DWORD flags) {
    DWORD back[12] = {48, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
    wipe();
    say("begin", DEV(begin_scene)(device));
    end_line();
    say(name, DEV(execute)(device, buffer, view, flags));
    end_line();
    say("end", DEV(end_scene)(device));
    end_line();
    BUFFER(get_execute_data)(buffer, back);
    put("    after");
    words_of(back, 12);
    end_line();
    dump();
}

/* 三角形・線・点を一つずつ含む実行バッファ。 */
static void shapes(DWORD opcode, DWORD shade) {
    DWORD start;
    lock("lock");
    at = 0;
    placed(2.0f, 2.0f, 0xffff0000u);
    placed(13.0f, 3.0f, 0xff00ff00u);
    placed(3.0f, 13.0f, 0xff0000ffu);
    start = at;
    instruction(8, 8, 2);
    push_dword(9);
    push_dword(shade);
    push_dword(26);
    push_dword(0);
    instruction(9, 16, 1);
    push_dword(2);
    push_dword(0);
    push_dword(3);
    push_dword(0);
    if (opcode == 3) {
        instruction(3, 8, 1);
        push_dword(0 | 1u << 16);
        push_dword(2 | 0x700u << 16);
    } else if (opcode == 2) {
        instruction(2, 4, 2);
        push_dword(0 | 1u << 16);
        push_dword(1 | 2u << 16);
    } else {
        instruction(1, 4, 1);
        push_dword(3 | 0u << 16);
    }
    instruction(11, 0, 0);
    say("unlock", BUFFER(unlock)(buffer));
    end_line();
    execute_data(3, start, at - start);
}

static void buffers(void) {
    DWORD desc[5] = {20, 1, 0, 1024, 0};
    DWORD opcode;
    say("create", DEV(create_execute_buffer)(device, desc, &buffer, NULL));
    word("refs", refs(buffer));
    end_line();
    lock("lock");
    lock("lock twice");
    say("unlock", BUFFER(unlock)(buffer));
    end_line();
    say("unlock twice", BUFFER(unlock)(buffer));
    end_line();
    for (opcode = 1; opcode <= 3; opcode++) {
        shapes(opcode, 2);
        run("clipped", 1);
    }
    shapes(3, 1);
    run("unclipped", 2);
    say("release", (HRESULT)release(buffer));
    end_line();
}

static void viewport(void);
static void open_device(void);

/* 新しい装置の実行の後の範囲: 端数の座標、描かない頂点、バッファと装置のどちらが範囲を覚えるか、SetExecuteData の範囲。 */
static void fill(float x0, float y0, float x1, float y1, float x2, float y2, DWORD left) {
    DWORD given[12] = {48, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0};
    DWORD start;
    lock("lock");
    at = 0;
    placed(x0, y0, 0xffff0000u);
    placed(x1, y1, 0xff00ff00u);
    placed(x2, y2, 0xff0000ffu);
    start = at;
    instruction(9, 16, 1);
    push_dword(2);
    push_dword(0);
    push_dword(3);
    push_dword(0);
    instruction(1, 4, 1);
    push_dword(1 | 0u << 16);
    instruction(11, 0, 0);
    say("unlock", BUFFER(unlock)(buffer));
    end_line();
    given[3] = start;
    given[4] = at - start;
    if (left != 0) {
        given[8] = left;
        given[9] = left;
        given[10] = 15;
        given[11] = 15;
    }
    say("set data", BUFFER(set_execute_data)(buffer, given));
    end_line();
}

static void extents(void) {
    DWORD desc[5] = {20, 1, 0, 1024, 0};
    open_device();
    viewport();
    say("create", DEV(create_execute_buffer)(device, desc, &buffer, NULL));
    end_line();
    fill(3.25f, 3.75f, 9.5f, 5.25f, 5.0f, 11.5f, 0);
    run("fraction", 1);
    release(buffer);
    say("create", DEV(create_execute_buffer)(device, desc, &buffer, NULL));
    end_line();
    fill(6.0f, 6.0f, 7.0f, 6.0f, 6.0f, 7.0f, 0);
    run("another buffer", 1);
    fill(6.0f, 6.0f, 7.0f, 6.0f, 6.0f, 7.0f, 1);
    run("given extent", 1);
    release(buffer);
    say("delete", DEV(delete_viewport)(device, view));
    end_line();
    release(view);
    release(device);
    release(target);
}

static void viewport(void) {
    DWORD box[11] = {44, 0, 0, SIDE, SIDE, 0x41000000u, 0x41000000u, 0x3f800000u, 0x3f800000u, 0, 0x3f800000u};
    say("viewport", (*(const DIRECT3DVTBL *const *)root3d)->create_viewport(root3d, &view, NULL));
    word("refs", refs(view));
    end_line();
    say("add", DEV(add_viewport)(device, view));
    end_line();
    say("set", VIEW(set_viewport)(view, box));
    end_line();
}

static void open_device(void) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, SIDE, SIDE, 0, {PLAIN | SYSTEM | 0x2000, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    HRESULT hr;
    DWORD i;
    for (i = 0; i < 7; i++) {
        wanted.format[i] = COLOR.format[i];
    }
    hr = make(3, &wanted, &target);
    if (hr == 0) {
        hr = ((CALL3)SLOT(target, 0))(target, &SOFT_RGB, &device);
    }
    say("open", hr);
    end_line();
    if (hr != 0) {
        ExitProcess(1);
    }
}

void entry(void) {
    HRESULT hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d1exec: start\r\n");
    open_all(OLD);
    hr = ((CALL3)SLOT(dd[3], 0))(dd[3], &D3DS[0].iid, &root3d);
    say("root", hr);
    end_line();
    open_device();
    viewport();
    buffers();
    say("delete", DEV(delete_viewport)(device, view));
    end_line();
    word("view", release(view));
    word("device", release(device));
    word("target", release(target));
    end_line();
    extents();
    word("root", release(root3d));
    end_line();
    end_all();
    put("d3d1exec: exit\r\n");
    ExitProcess(42);
}
