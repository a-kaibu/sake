/*
 * Direct3D 11 の計算の段の、構造の並びと生の並びのバッファの読み書きを確かめるゲスト。
 * シェーダーは d3dcompiler_47 が cs_5_0 でコンパイルした容器をそのまま持つ。
 */
#include "d3d11.h"

/* StructuredBuffer<S{a,b}> i, RWStructuredBuffer<S> o: o[id.x].a = i[id.x].b * 2; o[id.x].b = i[id.x].a + id.x (numthreads(4,1,1)) */
static const DWORD PAIRS[] = {
    0x43425844, 0x7fc49b32, 0x899bfbad, 0xf3709ccb, 0xbc8069f7, 0x00000001, 0x0000036c, 0x00000005,
    0x00000034, 0x000001dc, 0x000001ec, 0x000001fc, 0x000002d0, 0x46454452, 0x000001a0, 0x00000002,
    0x00000080, 0x00000002, 0x0000003c, 0x43530500, 0x00000100, 0x00000178, 0x31314452, 0x0000003c,
    0x00000018, 0x00000020, 0x00000028, 0x00000024, 0x0000000c, 0x00000000, 0x0000007c, 0x00000005,
    0x00000006, 0x00000001, 0x00000008, 0x00000000, 0x00000001, 0x00000001, 0x0000007e, 0x00000006,
    0x00000006, 0x00000001, 0x00000008, 0x00000000, 0x00000001, 0x00000001, 0x006f0069, 0x0000007c,
    0x00000001, 0x000000b0, 0x00000008, 0x00000000, 0x00000003, 0x0000007e, 0x00000001, 0x00000150,
    0x00000008, 0x00000000, 0x00000003, 0x000000d8, 0x00000000, 0x00000008, 0x00000002, 0x0000012c,
    0x00000000, 0xffffffff, 0x00000000, 0xffffffff, 0x00000000, 0x656c4524, 0x746e656d, 0x61005300,
    0x6f776400, 0xab006472, 0x00130000, 0x00010001, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x000000e5, 0xabab0062, 0x000000e3, 0x000000ec, 0x00000000, 0x00000110,
    0x000000ec, 0x00000004, 0x00000005, 0x00020001, 0x00020000, 0x00000114, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x000000e1, 0x000000d8, 0x00000000, 0x00000008, 0x00000002, 0x0000012c,
    0x00000000, 0xffffffff, 0x00000000, 0xffffffff, 0x00000000, 0x7263694d, 0x666f736f, 0x52282074,
    0x4c482029, 0x53204c53, 0x65646168, 0x6f432072, 0x6c69706d, 0x31207265, 0x00312e30, 0x4e475349,
    0x00000008, 0x00000000, 0x00000008, 0x4e47534f, 0x00000008, 0x00000000, 0x00000008, 0x58454853,
    0x000000cc, 0x00050050, 0x00000033, 0x0100086a, 0x040000a2, 0x00107000, 0x00000000, 0x00000008,
    0x0400009e, 0x0011e000, 0x00000000, 0x00000008, 0x0200005f, 0x00020012, 0x02000068, 0x00000002,
    0x0400009b, 0x00000004, 0x00000001, 0x00000001, 0x8a0000a7, 0x80004302, 0x00199983, 0x00100032,
    0x00000000, 0x0002000a, 0x00004001, 0x00000000, 0x00107046, 0x00000000, 0x07000029, 0x00100012,
    0x00000001, 0x0010001a, 0x00000000, 0x00004001, 0x00000001, 0x0600001e, 0x00100022, 0x00000001,
    0x0010000a, 0x00000000, 0x0002000a, 0x080000a8, 0x0011e032, 0x00000000, 0x0002000a, 0x00004001,
    0x00000000, 0x00100046, 0x00000001, 0x0100003e, 0x54415453, 0x00000094, 0x00000005, 0x00000002,
    0x00000000, 0x00000001, 0x00000000, 0x00000002, 0x00000000, 0x00000001, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000001,
};

/* ByteAddressBuffer i, RWByteAddressBuffer o: o.Store2(id.x * 8, i.Load2(id.x * 8).yx + 1) */
static const DWORD BYTES[] = {
    0x43425844, 0x7e38f48f, 0x25bbc9ef, 0x8e7868b9, 0x3bc9dcb6, 0x00000001, 0x00000270, 0x00000005,
    0x00000034, 0x000000e4, 0x000000f4, 0x00000104, 0x000001d4, 0x46454452, 0x000000a8, 0x00000000,
    0x00000000, 0x00000002, 0x0000003c, 0x43530500, 0x00000100, 0x00000080, 0x31314452, 0x0000003c,
    0x00000018, 0x00000020, 0x00000028, 0x00000024, 0x0000000c, 0x00000000, 0x0000007c, 0x00000007,
    0x00000006, 0x00000001, 0x00000000, 0x00000000, 0x00000001, 0x00000001, 0x0000007e, 0x00000008,
    0x00000006, 0x00000001, 0x00000000, 0x00000000, 0x00000001, 0x00000001, 0x006f0069, 0x7263694d,
    0x666f736f, 0x52282074, 0x4c482029, 0x53204c53, 0x65646168, 0x6f432072, 0x6c69706d, 0x31207265,
    0x00312e30, 0x4e475349, 0x00000008, 0x00000000, 0x00000008, 0x4e47534f, 0x00000008, 0x00000000,
    0x00000008, 0x58454853, 0x000000c8, 0x00050050, 0x00000032, 0x0100086a, 0x030000a1, 0x00107000,
    0x00000000, 0x0300009d, 0x0011e000, 0x00000000, 0x0200005f, 0x00020012, 0x02000068, 0x00000001,
    0x0400009b, 0x00000004, 0x00000001, 0x00000001, 0x06000029, 0x00100012, 0x00000000, 0x0002000a,
    0x00004001, 0x00000003, 0x890000a5, 0x800002c2, 0x00199983, 0x00100062, 0x00000000, 0x0010000a,
    0x00000000, 0x00107106, 0x00000000, 0x0a00001e, 0x00100062, 0x00000000, 0x001009a6, 0x00000000,
    0x00004002, 0x00000000, 0x00000001, 0x00000001, 0x00000000, 0x070000a6, 0x0011e032, 0x00000000,
    0x0010000a, 0x00000000, 0x00100596, 0x00000000, 0x0100003e, 0x54415453, 0x00000094, 0x00000005,
    0x00000001, 0x00000000, 0x00000001, 0x00000000, 0x00000002, 0x00000000, 0x00000001, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000001,
};

/* Buffer<uint> i, RWStructuredBuffer<uint> o (u0), RWByteAddressBuffer r (u1): o[id.x] = i[id.x] + o[id.x]; r.Store(id.x * 4, o[id.x]) */
static const DWORD MIXED[] = {
    0x43425844, 0x16e39bb0, 0x838f9f45, 0x1e5d47c0, 0xea826e8c, 0x00000001, 0x00000354, 0x00000005,
    0x00000034, 0x0000017c, 0x0000018c, 0x0000019c, 0x000002b8, 0x46454452, 0x00000140, 0x00000001,
    0x000000a4, 0x00000003, 0x0000003c, 0x43530500, 0x00000100, 0x00000118, 0x31314452, 0x0000003c,
    0x00000018, 0x00000020, 0x00000028, 0x00000024, 0x0000000c, 0x00000000, 0x0000009c, 0x00000002,
    0x00000004, 0x00000001, 0xffffffff, 0x00000000, 0x00000001, 0x00000001, 0x0000009e, 0x00000006,
    0x00000006, 0x00000001, 0x00000004, 0x00000000, 0x00000001, 0x00000001, 0x000000a0, 0x00000008,
    0x00000006, 0x00000001, 0x00000000, 0x00000001, 0x00000001, 0x00000001, 0x006f0069, 0xabab0072,
    0x0000009e, 0x00000001, 0x000000bc, 0x00000004, 0x00000000, 0x00000003, 0x000000e4, 0x00000000,
    0x00000004, 0x00000002, 0x000000f4, 0x00000000, 0xffffffff, 0x00000000, 0xffffffff, 0x00000000,
    0x656c4524, 0x746e656d, 0x6f776400, 0xab006472, 0x00130000, 0x00010001, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x000000ed, 0x7263694d, 0x666f736f, 0x52282074,
    0x4c482029, 0x53204c53, 0x65646168, 0x6f432072, 0x6c69706d, 0x31207265, 0x00312e30, 0x4e475349,
    0x00000008, 0x00000000, 0x00000008, 0x4e47534f, 0x00000008, 0x00000000, 0x00000008, 0x58454853,
    0x00000114, 0x00050050, 0x00000045, 0x0100086a, 0x04000858, 0x00107000, 0x00000000, 0x00004444,
    0x0400009e, 0x0011e000, 0x00000000, 0x00000004, 0x0300009d, 0x0011e000, 0x00000001, 0x0200005f,
    0x00020012, 0x02000068, 0x00000001, 0x0400009b, 0x00000004, 0x00000001, 0x00000001, 0x8a0000a7,
    0x80002302, 0x00199983, 0x00100012, 0x00000000, 0x0002000a, 0x00004001, 0x00000000, 0x0011e006,
    0x00000000, 0x8800002d, 0x80000042, 0x00111103, 0x00100022, 0x00000000, 0x00020006, 0x00107e16,
    0x00000000, 0x0700001e, 0x00100012, 0x00000000, 0x0010000a, 0x00000000, 0x0010001a, 0x00000000,
    0x080000a8, 0x0011e012, 0x00000000, 0x0002000a, 0x00004001, 0x00000000, 0x0010000a, 0x00000000,
    0x06000029, 0x00100022, 0x00000000, 0x0002000a, 0x00004001, 0x00000002, 0x070000a6, 0x0011e012,
    0x00000001, 0x0010001a, 0x00000000, 0x0010000a, 0x00000000, 0x0100003e, 0x54415453, 0x00000094,
    0x00000007, 0x00000001, 0x00000000, 0x00000001, 0x00000000, 0x00000002, 0x00000000, 0x00000001,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000002,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000002,
};

typedef DWORD(WINAPI *MAKE_SHADER)(void *device, const void *code, DWORD size, void *linkage, void **out);
typedef void(WINAPI *SET_SHADER)(void *context, void *shader, void **instances, DWORD many);
typedef void(WINAPI *SET_VIEWS)(void *context, DWORD start, DWORD many, void **views, const DWORD *initial);
typedef void(WINAPI *SET_RESOURCES)(void *context, DWORD start, DWORD many, void **views);
typedef void(WINAPI *DISPATCH)(void *context, DWORD across, DWORD down, DWORD deep);
typedef void(WINAPI *COPY_ALL)(void *context, void *into, void *from);
typedef DWORD(WINAPI *MAP_CALL)(void *context, void *resource, DWORD part, DWORD type, DWORD flags, MAPPED *mapped);
typedef void(WINAPI *UNMAP_CALL)(void *context, void *resource, DWORD part);

enum { WORDS = 24, STRUCTURED = 0x40, ALLOW_RAW = 0x20, TYPELESS = 0x27, UINT32 = 0x2A, BUFFER_EX = 11 };

/* 中身が `seed + 3 * i` の WORDS 語のバッファ。 */
static void *held(DWORD seed, DWORD bind, DWORD misc, DWORD stride) {
    DWORD desc[6] = {WORDS * 4, USAGE_DEFAULT, bind, 0, misc, stride};
    static DWORD words[WORDS];
    INITIAL initial = {words, 0, 0};
    void *made = NULL;
    DWORD i;
    for (i = 0; i < WORDS; i++) {
        words[i] = seed + 3 * i;
    }
    line("buffer", SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, desc, &initial, &made));
    return made;
}

static void *reading(void *buffer, const DWORD *desc) {
    void *made = NULL;
    line("srv", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, buffer, desc, &made));
    return made;
}

static void *writing(void *buffer, const DWORD *desc) {
    void *made = NULL;
    line("uav", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW)(device, buffer, desc, &made));
    return made;
}

static void look(const char *name, void *buffer) {
    static const DWORD READ[6] = {WORDS * 4, USAGE_STAGING, 0, CPU_READ, 0, 0};
    void *staging = NULL;
    MAPPED mapped = {NULL, 0, 0};
    DWORD i;
    line("staging", SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, READ, NULL, &staging));
    SLOT(COPY_ALL, context, CONTEXT2_COPY_RESOURCE)(context, staging, buffer);
    put(name);
    put_value("map", SLOT(MAP_CALL, context, CONTEXT2_MAP)(context, staging, 0, 1, 0, &mapped));
    put("\r\n");
    for (i = 0; i < WORDS; i += 8) {
        put_words((const DWORD *)mapped.data + i, 8);
        put("\r\n");
    }
    SLOT(UNMAP_CALL, context, CONTEXT2_UNMAP)(context, staging, 0);
    SLOT(COUNT, staging, RELEASE)(staging);
}

static void *shader(const char *name, const DWORD *code, DWORD size) {
    void *made = NULL;
    line(name, SLOT(MAKE_SHADER, device, DEVICE3_CREATE_COMPUTE_SHADER)(device, code, size, NULL, &made));
    return made;
}

static void run(void *program, void *read, void *first, void *second, DWORD groups) {
    void *written[2] = {first, second};
    SLOT(SET_SHADER, context, CONTEXT2_CS_SET_SHADER)(context, program, NULL, 0);
    SLOT(SET_RESOURCES, context, CONTEXT2_CS_SET_SHADER_RESOURCES)(context, 0, 1, &read);
    SLOT(SET_VIEWS, context, CONTEXT2_CS_SET_UNORDERED_ACCESS_VIEWS)(context, 0, 2, written, NULL);
    SLOT(DISPATCH, context, CONTEXT2_DISPATCH)(context, groups, 1, 1);
}

void entry(void) {
    void *pairs, *bytes, *mixed, *from, *to, *also, *read, *first, *second;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11structured: start\r\n");
    open_device();
    pairs = shader("pairs", PAIRS, sizeof PAIRS);
    bytes = shader("bytes", BYTES, sizeof BYTES);
    mixed = shader("mixed", MIXED, sizeof MIXED);

    from = held(100, BIND_SRV, STRUCTURED, 8);
    to = held(1000, BIND_UAV, STRUCTURED, 8);
    run(pairs, reading(from, NULL), writing(to, NULL), NULL, 2);
    look("pairs", to);
    {
        /* 見せる範囲の外を読むと 0、外への書き込みは捨てる。 */
        static const DWORD SHORT[6] = {0, 1, 2, 3, 0, 0}, PART[5] = {0, 1, 4, 5, 0};
        to = held(1000, BIND_UAV, STRUCTURED, 8);
        run(pairs, reading(from, SHORT), writing(to, PART), NULL, 2);
        look("pairs-part", to);
        to = held(1000, BIND_UAV, STRUCTURED, 8);
        run(pairs, NULL, writing(to, NULL), NULL, 1);
        look("pairs-unread", to);
    }

    from = held(200, BIND_SRV, ALLOW_RAW, 0);
    to = held(2000, BIND_UAV, ALLOW_RAW, 0);
    {
        static const DWORD ALL_READ[6] = {TYPELESS, BUFFER_EX, 0, WORDS, 1, 0}, ALL_WRITTEN[5] = {TYPELESS, 1, 0, WORDS, 1};
        static const DWORD SOME_READ[6] = {TYPELESS, BUFFER_EX, 4, 5, 1, 0}, SOME_WRITTEN[5] = {TYPELESS, 1, 8, 7, 1};
        run(bytes, reading(from, ALL_READ), writing(to, ALL_WRITTEN), NULL, 2);
        look("bytes", to);
        to = held(2000, BIND_UAV, ALLOW_RAW, 0);
        run(bytes, reading(from, SOME_READ), writing(to, SOME_WRITTEN), NULL, 2);
        look("bytes-part", to);
    }

    from = held(300, BIND_SRV, 0, 0);
    to = held(3000, BIND_UAV, STRUCTURED, 4);
    also = held(4000, BIND_UAV, ALLOW_RAW, 0);
    {
        static const DWORD TYPED[6] = {UINT32, 1, 1, 6, 0, 0}, RAW_WRITTEN[5] = {TYPELESS, 1, 0, WORDS, 1};
        read = reading(from, TYPED);
        first = writing(to, NULL);
        second = writing(also, RAW_WRITTEN);
        run(mixed, read, first, second, 2);
        look("mixed", to);
        look("mixed-bytes", also);
        run(mixed, read, first, NULL, 1);
        look("mixed-again", to);
        look("mixed-kept", also);
    }
    put("d3d11structured: end\r\n");
    ExitProcess(42);
}
