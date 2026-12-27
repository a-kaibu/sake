/*
 * IDirect3DDevice の Pick と GetPickRecords: 矩形の位置、重なった三角形、裏向き、線と点、記録のオフセットと深度。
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
} EXECUTE_VTBL;

typedef HRESULT(WINAPI *PICK)(void *, void *, void *, DWORD, void *);
typedef HRESULT(WINAPI *RECORDS)(void *, DWORD *, void *);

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

static void placed(float x, float y, float z) {
    push_float(x);
    push_float(y);
    push_float(z);
    push_float(1.0f);
    push_dword(0xffffffffu);
    push_dword(0);
    push_float(0.0f);
    push_float(0.0f);
}

/* what が 20 からの場面の三角形 (時計回り)。 */
static const float SHAPES[7][9] = {
    {3.00f, 0.00f, 0.10f, 9.00f, 14.00f, 0.70f, 1.00f, 12.00f, 0.30f},
    {8.00f, 1.00f, 0.20f, 13.00f, 13.00f, 0.90f, 2.00f, 7.00f, 0.40f},
    {2.00f, 0.00f, 0.15f, 6.00f, 12.00f, 0.55f, 0.00f, 12.00f, 0.85f},
    {1.75f, 2.90f, 0.90f, 14.50f, 3.10f, 0.20f, 7.25f, 13.99f, 0.50f},
    {2.00f, 3.20f, 0.20f, 12.00f, 3.80f, 0.40f, 6.00f, 9.00f, 0.60f},
    {0.00f, 0.00f, 0.00f, 15.00f, 5.00f, 1.00f, 5.00f, 15.00f, 0.50f},
    {11.60f, 1.00f, 0.30f, 12.40f, 15.00f, 0.60f, 0.30f, 9.50f, 0.80f},
};

/* 頂点 0-2 は大きな三角形、3-5 はそれに重なる手前の三角形。命令は `what` で変える。 */
static void build(DWORD what) {
    DWORD desc[5] = {20, 0, 0, 0, 0};
    DWORD given[12] = {48, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0};
    DWORD start;
    BUFFER(lock)(buffer, desc);
    data = (BYTE *)desc[4];
    at = 0;
    if (what >= 20) {
        const float *shape = SHAPES[what - 20];
        placed(shape[0], shape[1], shape[2]);
        placed(shape[3], shape[4], shape[5]);
        placed(shape[6], shape[7], shape[8]);
    } else if (what == 9) {
        placed(2.5f, 1.25f, 0.1f);
        placed(13.75f, 4.5f, 0.9f);
        placed(4.25f, 12.5f, 0.35f);
    } else {
        placed(2.0f, 2.0f, 0.25f);
        placed(14.0f, 2.0f, 0.5f);
        placed(2.0f, 14.0f, 0.75f);
    }
    placed(1.0f, 1.0f, 0.125f);
    placed(9.0f, 1.0f, 0.125f);
    placed(1.0f, 9.0f, 0.125f);
    start = at;
    instruction(9, 16, 1);
    push_dword(2);
    push_dword(what == 11 ? 3 | 3u << 16 : 0);
    push_dword(what == 11 ? 3 : 6);
    push_dword(0);
    if (what != 11) {
        instruction(8, 8, 1);
        push_dword(what == 10 ? 8 : 22);
        push_dword(what == 3 || what == 6 || what == 8 || what == 10 ? 2 : what == 7 ? 3 : 1);
    }
    if (what == 1) {
        instruction(3, 8, 2);
        push_dword(0 | 1u << 16);
        push_dword(2 | 0x700u << 16);
        push_dword(3 | 4u << 16);
        push_dword(5 | 0x700u << 16);
    } else if (what == 11) {
        instruction(3, 8, 1);
        push_dword(3 | 4u << 16);
        push_dword(5 | 0x700u << 16);
    } else if (what == 2) {
        instruction(3, 8, 1);
        push_dword(3 | 4u << 16);
        push_dword(5 | 0x700u << 16);
        instruction(3, 8, 1);
        push_dword(0 | 1u << 16);
        push_dword(2 | 0x700u << 16);
    } else if (what == 3 || what == 4 || what == 8) {
        /* 向きが逆の三角形。3 と 8 は CULLMODE = CW、4 は NONE。6 と 7 は順の向きで CW と CCW。 */
        instruction(3, 8, 1);
        push_dword(0 | 2u << 16);
        push_dword(1 | 0x700u << 16);
    } else if (what == 5) {
        instruction(2, 4, 1);
        push_dword(0 | 1u << 16);
        instruction(1, 4, 1);
        push_dword(3 | 0u << 16);
    } else {
        instruction(3, 8, 1);
        push_dword(0 | 1u << 16);
        push_dword(2 | 0x700u << 16);
    }
    instruction(11, 0, 0);
    BUFFER(unlock)(buffer);
    given[3] = start;
    given[4] = at - start;
    BUFFER(set_execute_data)(buffer, given);
    word("start", start);
}

static void rows(void) {
    int x;
    int y;
    for (y = 0; y < SIDE; y++) {
        word("row", (DWORD)y);
        for (x = 0; x < SIDE; x++) {
            int rect[4] = {x, y, x, y};
            DWORD count = 0;
            DWORD got[24];
            ((PICK)SLOT(device, 12))(device, buffer, view, 0, rect);
            ((RECORDS)SLOT(device, 13))(device, &count, NULL);
            put(" ");
            if (count == 1) {
                ((RECORDS)SLOT(device, 13))(device, &count, got);
                put_hex(got[2]);
            } else {
                put("-");
            }
        }
        end_line();
    }
}

static void unchanged(void) {
    BYTE *pixels = open_pixels(target);
    DWORD x;
    DWORD y;
    DWORD painted = 0;
    for (y = 0; y < SIDE; y++) {
        for (x = 0; x < SIDE; x++) {
            painted += load(pixels + y * got[4] + x * 4, 4) != 0;
        }
    }
    close_pixels(target);
    word("painted", painted);
    end_line();
}

static void data_line(void) {
    DWORD result[12] = {48};
    DWORD i;
    say("data", ((HRESULT(WINAPI *)(void *, void *))SLOT(buffer, 7))(buffer, result));
    for (i = 0; i < 12; i++) {
        put(" ");
        put_hex(result[i]);
    }
    end_line();
}

static void records(void) {
    DWORD count = 99;
    DWORD got[24];
    DWORD i;
    say("count", ((RECORDS)SLOT(device, 13))(device, &count, NULL));
    word("n", count);
    for (i = 0; i < 24; i++) {
        got[i] = 0xcdcdcdcdu;
    }
    if (count != 0 && count < 8) {
        say("records", ((RECORDS)SLOT(device, 13))(device, &count, got));
        word("n", count);
        for (i = 0; i < count * 3; i++) {
            put(" ");
            put_hex(got[i]);
        }
    }
    end_line();
}

static void pick(int x1, int y1, int x2, int y2) {
    int rect[4] = {x1, y1, x2, y2};
    word("x", (DWORD)x1);
    word("y", (DWORD)y1);
    word("x2", (DWORD)x2);
    word("y2", (DWORD)y2);
    say("pick", ((PICK)SLOT(device, 12))(device, buffer, view, 0, rect));
    records();
}

void entry(void) {
    static const int POINTS[14][2] = {{3, 3}, {0, 0}, {2, 2}, {1, 1}, {13, 2}, {14, 2}, {2, 13}, {2, 14}, {7, 8}, {8, 8}, {9, 8}, {12, 3}, {5, 5}, {-1, -1}};
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, SIDE, SIDE, 0, {PLAIN | SYSTEM | 0x2000, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    DWORD box[11] = {44, 0, 0, SIDE, SIDE, 0x41000000u, 0x41000000u, 0x3f800000u, 0x3f800000u, 0, 0x3f800000u};
    DWORD desc[5] = {20, 1, 0, 1024, 0};
    DWORD i;
    DWORD what;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d1pick: start\r\n");
    open_all(OLD);
    say("root", ((CALL3)SLOT(dd[3], 0))(dd[3], &D3DS[0].iid, &root3d));
    for (i = 0; i < 7; i++) {
        wanted.format[i] = COLOR.format[i];
    }
    say("target", make(3, &wanted, &target));
    say("device", ((CALL3)SLOT(target, 0))(target, &SOFT_RGB, &device));
    say("viewport", (*(const DIRECT3DVTBL *const *)root3d)->create_viewport(root3d, &view, NULL));
    say("add", DEV(add_viewport)(device, view));
    say("set", VIEW(set_viewport)(view, box));
    say("create", DEV(create_execute_buffer)(device, desc, &buffer, NULL));
    end_line();
    records();
    build(0);
    end_line();
    for (i = 0; i < 14; i++) {
        pick(POINTS[i][0], POINTS[i][1], POINTS[i][0], POINTS[i][1]);
    }
    pick(0, 0, 3, 3);
    pick(3, 3, 0, 0);
    pick(0, 0, 16, 16);
    pick(15, 15, 3, 3);
    unchanged();
    rows();
    for (what = 1; what <= 8; what++) {
        word("what", what);
        build(what);
        end_line();
        pick(3, 3, 3, 3);
        pick(12, 3, 12, 3);
        pick(8, 2, 8, 2);
        pick(1, 4, 1, 4);
        pick(1, 1, 1, 1);
    }
    build(9);
    end_line();
    rows();
    for (what = 20; what < 27; what++) {
        word("what", what);
        build(what);
        end_line();
        rows();
    }
    build(0);
    pick(3, 3, 3, 3);
    {
        DWORD count = 0;
        DWORD got[6] = {0, 0, 0, 0, 0, 0};
        say("given zero", ((RECORDS)SLOT(device, 13))(device, &count, got));
        word("n", count);
        word("first", got[1]);
        end_line();
    }
    build(1);
    say("pick", ((PICK)SLOT(device, 12))(device, buffer, view, 0, (int[4]){3, 3, 3, 3}));
    {
        DWORD count = 1;
        DWORD got[6] = {0xcdcdcdcdu, 0xcdcdcdcdu, 0xcdcdcdcdu, 0xcdcdcdcdu, 0xcdcdcdcdu, 0xcdcdcdcdu};
        say("given one", ((RECORDS)SLOT(device, 13))(device, &count, got));
        word("n", count);
        word("second", got[1]);
        word("fifth", got[4]);
        end_line();
        data_line();
        count = 5;
        say("given five", ((RECORDS)SLOT(device, 13))(device, &count, got));
        word("n", count);
        word("first", got[0]);
        word("second", got[1]);
        word("fifth", got[4]);
        end_line();
    }
    build(10);
    pick(3, 3, 3, 3);
    pick(5, 5, 5, 5);
    build(11);
    say("begin", DEV(begin_scene)(device));
    say("execute", DEV(execute)(device, buffer, view, 1));
    say("end", DEV(end_scene)(device));
    unchanged();
    data_line();
    box[1] = 1;
    box[2] = 1;
    box[3] = 14;
    box[4] = 14;
    say("moved", VIEW(set_viewport)(view, box));
    end_line();
    build(11);
    pick(0, 0, 0, 0);
    pick(1, 1, 1, 1);
    pick(3, 3, 3, 3);
    pick(8, 1, 8, 1);
    pick(9, 1, 9, 1);
    box[1] = 0;
    box[2] = 0;
    box[3] = SIDE;
    box[4] = SIDE;
    say("back", VIEW(set_viewport)(view, box));
    end_line();
    build(0);
    say("begin", DEV(begin_scene)(device));
    end_line();
    pick(3, 3, 3, 3);
    say("execute", DEV(execute)(device, buffer, view, 1));
    records();
    say("end", DEV(end_scene)(device));
    end_line();
    records();
    word("buffer", release(buffer));
    say("delete", DEV(delete_viewport)(device, view));
    word("view", release(view));
    word("device", release(device));
    word("target", release(target));
    word("root", release(root3d));
    end_line();
    end_all();
    put("d3d1pick: exit\r\n");
    ExitProcess(42);
}
