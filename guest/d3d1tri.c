/*
 * IDirect3D の最初の版の実行バッファの三角形の旗: 三辺の旗とストリップの旗を変えて、塗り (3) と線の塗り (2) で描いた画素を書き出す。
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

/* 三角形を一つ、三辺の旗 `flags` と塗り方 `fill` で描く。 */
static void triangle(DWORD fill, DWORD flags) {
    DWORD start;
    lock("lock");
    at = 0;
    placed(2.0f, 2.0f, 0xffff0000u);
    placed(13.0f, 3.0f, 0xff00ff00u);
    placed(3.0f, 13.0f, 0xff0000ffu);
    start = at;
    instruction(8, 8, 2);
    push_dword(9);
    push_dword(2);
    push_dword(8);
    push_dword(fill);
    instruction(9, 16, 1);
    push_dword(2);
    push_dword(0);
    push_dword(3);
    push_dword(0);
    instruction(3, 8, 1);
    push_dword(0 | 1u << 16);
    push_dword(2 | flags << 16);
    instruction(11, 0, 0);
    say("unlock", BUFFER(unlock)(buffer));
    end_line();
    execute_data(3, start, at - start);
}

static void corner(float x, float y) {
    placed(x, y, 0xffff0000u);
    placed(x + 6.0f, y, 0xff00ff00u);
    placed(x, y + 6.0f, 0xff0000ffu);
}

/* 塗り方を命令の間で変える。三つの三角形を、塗り方を `fills` の順に置きながら描く。 */
static void mixed(const char *name, DWORD first, DWORD second, DWORD third) {
    DWORD fills[3];
    DWORD start;
    DWORD i;
    fills[0] = first;
    fills[1] = second;
    fills[2] = third;
    lock("lock");
    at = 0;
    corner(1.0f, 1.0f);
    corner(8.0f, 1.0f);
    corner(1.0f, 8.0f);
    start = at;
    instruction(9, 16, 1);
    push_dword(2);
    push_dword(0);
    push_dword(9);
    push_dword(0);
    for (i = 0; i < 3; i++) {
        if (fills[i] != 0) {
            instruction(8, 8, 1);
            push_dword(8);
            push_dword(fills[i]);
        }
        instruction(3, 8, 1);
        push_dword((i * 3) | (i * 3 + 1) << 16);
        push_dword((i * 3 + 2) | 0x700u << 16);
    }
    instruction(11, 0, 0);
    say("unlock", BUFFER(unlock)(buffer));
    end_line();
    execute_data(9, start, at - start);
    put(name);
    end_line();
    run("first", 1);
    run("again", 1);
}

static void buffers(void) {
    static const DWORD FLAGS[12] = {0, 0x100, 0x200, 0x400, 0x300, 0x500, 0x600, 3, 0x1e, 0x1f, 0x71e, 0xf800};
    DWORD desc[5] = {20, 1, 0, 1024, 0};
    DWORD i;
    DWORD fill;
    say("create", DEV(create_execute_buffer)(device, desc, &buffer, NULL));
    end_line();
    for (fill = 2; fill <= 3; fill++) {
        for (i = 0; i < 12; i++) {
            word("fill", fill);
            word("flags", FLAGS[i]);
            end_line();
            triangle(fill, FLAGS[i]);
            run("run", 1);
        }
    }
    /* 塗り方が前の実行と同じ時と変わる時の、旗 0。 */
    {
        static const DWORD ORDER[8][2] = {{3, 0x700}, {3, 0}, {3, 0}, {2, 0x700}, {2, 0}, {2, 0}, {3, 0}, {3, 0}};
        for (i = 0; i < 8; i++) {
            word("fill", ORDER[i][0]);
            word("flags", ORDER[i][1]);
            end_line();
            triangle(ORDER[i][0], ORDER[i][1]);
            run("order", 1);
        }
    }
    mixed("solid wire solid", 3, 2, 3);
    mixed("wire solid wire", 2, 3, 2);
    mixed("kept solid wire", 0, 3, 2);
    say("release", (HRESULT)release(buffer));
    end_line();
}

static void viewport(void);
static void open_device(void);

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
    put("d3d1tri: start\r\n");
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
    word("root", release(root3d));
    end_line();
    end_all();
    put("d3d1tri: exit\r\n");
    ExitProcess(42);
}
