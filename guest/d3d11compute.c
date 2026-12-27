/*
 * Direct3D 11 の計算の段の Dispatch・DispatchIndirect と、型のある書く口 (RWBuffer<uint>) への書き込みを確かめるゲスト。
 * シェーダーは d3dcompiler_47 が cs_5_0 でコンパイルした容器をそのまま持つ。
 */
#include "d3d11.h"

/* [numthreads(4,1,1)] o[id.x] = id.x * 3 + 1 */
static const DWORD TRIPLE[] = {
    0x43425844, 0xac90e83a, 0x933acde4, 0x98db5d41, 0xa70decfe, 0x00000001, 0x00000200, 0x00000005,
    0x00000034, 0x000000c4, 0x000000d4, 0x000000e4, 0x00000164, 0x46454452, 0x00000088, 0x00000000,
    0x00000000, 0x00000001, 0x0000003c, 0x43530500, 0x00000100, 0x0000005e, 0x31314452, 0x0000003c,
    0x00000018, 0x00000020, 0x00000028, 0x00000024, 0x0000000c, 0x00000000, 0x0000005c, 0x00000004,
    0x00000004, 0x00000001, 0xffffffff, 0x00000000, 0x00000001, 0x00000001, 0x694d006f, 0x736f7263,
    0x2074666f, 0x20295228, 0x4c534c48, 0x61685320, 0x20726564, 0x706d6f43, 0x72656c69, 0x2e303120,
    0xabab0031, 0x4e475349, 0x00000008, 0x00000000, 0x00000008, 0x4e47534f, 0x00000008, 0x00000000,
    0x00000008, 0x58454853, 0x00000078, 0x00050050, 0x0000001e, 0x0100086a, 0x0400089c, 0x0011e000,
    0x00000000, 0x00004444, 0x0200005f, 0x00020012, 0x02000068, 0x00000001, 0x0400009b, 0x00000004,
    0x00000001, 0x00000001, 0x08000023, 0x00100012, 0x00000000, 0x0002000a, 0x00004001, 0x00000003,
    0x00004001, 0x00000001, 0x060000a4, 0x0011e0f2, 0x00000000, 0x00020006, 0x00100006, 0x00000000,
    0x0100003e, 0x54415453, 0x00000094, 0x00000003, 0x00000001, 0x00000000, 0x00000001, 0x00000000,
    0x00000001, 0x00000000, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001,
};

/* [numthreads(2,2,1)] o[id.x + id.y * 8] = g.x * 1000 + g.y * 100 + t.x * 10 + t.y + i * 10000 + id.z */
static const DWORD PLACES[] = {
    0x43425844, 0xd3af37c3, 0xe4587424, 0x01713138, 0x65ad6d8a, 0x00000001, 0x000002e0, 0x00000005,
    0x00000034, 0x000000c4, 0x000000d4, 0x000000e4, 0x00000244, 0x46454452, 0x00000088, 0x00000000,
    0x00000000, 0x00000001, 0x0000003c, 0x43530500, 0x00000100, 0x0000005e, 0x31314452, 0x0000003c,
    0x00000018, 0x00000020, 0x00000028, 0x00000024, 0x0000000c, 0x00000000, 0x0000005c, 0x00000004,
    0x00000004, 0x00000001, 0xffffffff, 0x00000000, 0x00000001, 0x00000001, 0x694d006f, 0x736f7263,
    0x2074666f, 0x20295228, 0x4c534c48, 0x61685320, 0x20726564, 0x706d6f43, 0x72656c69, 0x2e303120,
    0xabab0031, 0x4e475349, 0x00000008, 0x00000000, 0x00000008, 0x4e47534f, 0x00000008, 0x00000000,
    0x00000008, 0x58454853, 0x00000158, 0x00050050, 0x00000056, 0x0100086a, 0x0400089c, 0x0011e000,
    0x00000000, 0x00004444, 0x0200005f, 0x00024000, 0x0200005f, 0x00021032, 0x0200005f, 0x00022032,
    0x0200005f, 0x00020072, 0x02000068, 0x00000001, 0x0400009b, 0x00000002, 0x00000002, 0x00000001,
    0x0a000026, 0x0000d000, 0x00100032, 0x00000000, 0x00021046, 0x00004002, 0x000003e8, 0x00000064,
    0x00000000, 0x00000000, 0x0700001e, 0x00100012, 0x00000000, 0x0010001a, 0x00000000, 0x0010000a,
    0x00000000, 0x08000023, 0x00100012, 0x00000000, 0x0002200a, 0x00004001, 0x0000000a, 0x0010000a,
    0x00000000, 0x0600001e, 0x00100012, 0x00000000, 0x0010000a, 0x00000000, 0x0002201a, 0x08000023,
    0x00100012, 0x00000000, 0x0002400a, 0x00004001, 0x00002710, 0x0010000a, 0x00000000, 0x0600001e,
    0x00100012, 0x00000000, 0x0010000a, 0x00000000, 0x0002002a, 0x06000029, 0x00100022, 0x00000000,
    0x0002001a, 0x00004001, 0x00000003, 0x0600001e, 0x00100022, 0x00000000, 0x0010001a, 0x00000000,
    0x0002000a, 0x070000a4, 0x0011e0f2, 0x00000000, 0x00100556, 0x00000000, 0x00100006, 0x00000000,
    0x0100003e, 0x54415453, 0x00000094, 0x0000000a, 0x00000001, 0x00000000, 0x00000004, 0x00000000,
    0x00000008, 0x00000000, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001,
};

/* [numthreads(40,1,1)] if (id.x < 30) o[id.x] = id.x + k (書く口は u1、k は b0) */
static const DWORD ADDED[] = {
    0x43425844, 0xe33f1f58, 0x826cd4f4, 0x56e10236, 0x3c8d3929, 0x00000001, 0x000002c0, 0x00000005,
    0x00000034, 0x00000150, 0x00000160, 0x00000170, 0x00000224, 0x46454452, 0x00000114, 0x00000001,
    0x00000080, 0x00000002, 0x0000003c, 0x43530500, 0x00000100, 0x000000ec, 0x31314452, 0x0000003c,
    0x00000018, 0x00000020, 0x00000028, 0x00000024, 0x0000000c, 0x00000000, 0x0000007c, 0x00000004,
    0x00000004, 0x00000001, 0xffffffff, 0x00000001, 0x00000001, 0x00000001, 0x0000007e, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x0063006f, 0x0000007e,
    0x00000001, 0x00000098, 0x00000010, 0x00000000, 0x00000000, 0x000000c0, 0x00000000, 0x00000004,
    0x00000002, 0x000000c8, 0x00000000, 0xffffffff, 0x00000000, 0xffffffff, 0x00000000, 0x7764006b,
    0x0064726f, 0x00130000, 0x00010001, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x000000c2, 0x7263694d, 0x666f736f, 0x52282074, 0x4c482029, 0x53204c53, 0x65646168,
    0x6f432072, 0x6c69706d, 0x31207265, 0x00312e30, 0x4e475349, 0x00000008, 0x00000000, 0x00000008,
    0x4e47534f, 0x00000008, 0x00000000, 0x00000008, 0x58454853, 0x000000ac, 0x00050050, 0x0000002b,
    0x0100086a, 0x04000059, 0x00208e46, 0x00000000, 0x00000001, 0x0400089c, 0x0011e000, 0x00000001,
    0x00004444, 0x0200005f, 0x00020012, 0x02000068, 0x00000001, 0x0400009b, 0x00000028, 0x00000001,
    0x00000001, 0x0600004f, 0x00100012, 0x00000000, 0x0002000a, 0x00004001, 0x0000001e, 0x0304001f,
    0x0010000a, 0x00000000, 0x0700001e, 0x00100012, 0x00000000, 0x0002000a, 0x0020800a, 0x00000000,
    0x00000000, 0x060000a4, 0x0011e0f2, 0x00000001, 0x00020006, 0x00100006, 0x00000000, 0x01000015,
    0x0100003e, 0x54415453, 0x00000094, 0x00000006, 0x00000001, 0x00000000, 0x00000001, 0x00000000,
    0x00000001, 0x00000001, 0x00000001, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001,
};

typedef DWORD(WINAPI *MAKE_SHADER)(void *device, const void *code, DWORD size, void *linkage, void **out);
typedef void(WINAPI *SET_SHADER)(void *context, void *shader, void **instances, DWORD many);
typedef void(WINAPI *SET_VIEWS)(void *context, DWORD start, DWORD many, void **views, const DWORD *initial);
typedef void(WINAPI *SET_BUFFERS)(void *context, DWORD start, DWORD many, void **buffers);
typedef void(WINAPI *DISPATCH)(void *context, DWORD across, DWORD down, DWORD deep);
typedef void(WINAPI *DISPATCH_FROM)(void *context, void *arguments, DWORD offset);
typedef void(WINAPI *UPDATE)(void *context, void *resource, DWORD part, const void *box, const void *data, DWORD row, DWORD depth);
typedef void(WINAPI *COPY_ALL)(void *context, void *into, void *from);
typedef DWORD(WINAPI *MAP_CALL)(void *context, void *resource, DWORD part, DWORD type, DWORD flags, MAPPED *mapped);
typedef void(WINAPI *UNMAP_CALL)(void *context, void *resource, DWORD part);
typedef DWORD(WINAPI *MAKE_DEFERRED)(void *device, DWORD flags, void **out);
typedef DWORD(WINAPI *FINISH)(void *context, DWORD restore, void **list);
typedef void(WINAPI *EXECUTE)(void *context, void *list, DWORD restore);
typedef void(WINAPI *GET_SHADER)(void *context, void **shader, void **instances, DWORD *many);

enum { ELEMENTS = 64 };

typedef struct {
    void *buffer, *staging, *view;
} TARGET;

/* 0xCC で埋めた ELEMENTS 個の uint のバッファと、`first` から `many` 個を見せる書く口を作る。 */
static TARGET target(DWORD first, DWORD many) {
    static const DWORD HELD[6] = {ELEMENTS * 4, USAGE_DEFAULT, BIND_UAV, 0, 0, 0}, READ[6] = {ELEMENTS * 4, USAGE_STAGING, 0, CPU_READ, 0, 0};
    static DWORD filled[ELEMENTS];
    INITIAL initial = {filled, 0, 0};
    DWORD desc[5] = {0x2A, 1, first, many, 0};
    TARGET made = {NULL, NULL, NULL};
    fill(filled, sizeof filled, 0xCC);
    line("buffer", SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, HELD, &initial, &made.buffer));
    line("staging", SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, READ, NULL, &made.staging));
    line("view", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW)(device, made.buffer, desc, &made.view));
    return made;
}

/* バッファの中身を 8 語ずつ書く。 */
static void look(const char *name, const TARGET *of) {
    MAPPED mapped = {NULL, 0, 0};
    DWORD i;
    SLOT(COPY_ALL, context, CONTEXT2_COPY_RESOURCE)(context, of->staging, of->buffer);
    put(name);
    put_value("map", SLOT(MAP_CALL, context, CONTEXT2_MAP)(context, of->staging, 0, 1, 0, &mapped));
    put("\r\n");
    for (i = 0; i < ELEMENTS; i += 8) {
        put_words((const DWORD *)mapped.data + i, 8);
        put("\r\n");
    }
    SLOT(UNMAP_CALL, context, CONTEXT2_UNMAP)(context, of->staging, 0);
}

static void *shader(const char *name, const DWORD *code, DWORD size) {
    void *made = NULL;
    line(name, SLOT(MAKE_SHADER, device, DEVICE3_CREATE_COMPUTE_SHADER)(device, code, size, NULL, &made));
    return made;
}

static void use(void *on, void *program) { SLOT(SET_SHADER, on, CONTEXT2_CS_SET_SHADER)(on, program, NULL, 0); }

static void bind(void *on, DWORD slot, void *view) { SLOT(SET_VIEWS, on, CONTEXT2_CS_SET_UNORDERED_ACCESS_VIEWS)(on, slot, 1, &view, NULL); }

static void dispatch(void *on, DWORD across, DWORD down, DWORD deep) { SLOT(DISPATCH, on, CONTEXT2_DISPATCH)(on, across, down, deep); }

void entry(void) {
    static const DWORD CONSTANT[6] = {16, USAGE_DEFAULT, BIND_CB, 0, 0, 0};
    static const DWORD HUNDRED[4] = {100, 2, 3, 4};
    INITIAL initial = {HUNDRED, 0, 0};
    TARGET whole, part, places, added, later, unbound;
    void *triple, *arranged, *adding, *changed = NULL, *constant = NULL, *deferred = NULL, *list = NULL, *bound = (void *)0x11;
    DWORD many = 0, level = 0;
    static const DWORD levels[] = {0xB000};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11compute: start\r\n");
    /* 遅延コンテキストを作るので、SINGLETHREADED を付けない WARP の装置を使う。 */
    line("device", D3D11CreateDevice(NULL, 5, NULL, 0, levels, 1, 7, &device, &level, &context));
    triple = shader("triple", TRIPLE, sizeof TRIPLE);
    arranged = shader("places", PLACES, sizeof PLACES);
    adding = shader("added", ADDED, sizeof ADDED);

    whole = target(0, ELEMENTS);
    bind(context, 0, whole.view);
    dispatch(context, 3, 1, 1);
    look("no-shader", &whole);
    use(context, triple);
    dispatch(context, 0, 1, 1);
    dispatch(context, 1, 0, 1);
    dispatch(context, 1, 1, 0);
    look("no-groups", &whole);
    dispatch(context, 3, 1, 1);
    look("triple", &whole);
    /* 組の数が z と y にも広がると、同じ要素を書き直すだけになる。 */
    dispatch(context, 5, 2, 2);
    look("repeated", &whole);

    part = target(2, 6);
    bind(context, 0, part.view);
    dispatch(context, 3, 1, 1);
    look("part", &part);

    unbound = target(0, ELEMENTS);
    bind(context, 0, NULL);
    dispatch(context, 3, 1, 1);
    look("unbound", &unbound);

    places = target(0, ELEMENTS);
    bind(context, 0, places.view);
    use(context, arranged);
    dispatch(context, 4, 4, 1);
    look("places", &places);
    dispatch(context, 2, 1, 3);
    look("deep", &places);

    added = target(0, ELEMENTS);
    line("constant", SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, CONSTANT, &initial, &constant));
    SLOT(SET_BUFFERS, context, CONTEXT2_CS_SET_CONSTANT_BUFFERS)(context, 0, 1, &constant);
    bind(context, 0, NULL);
    bind(context, 1, added.view);
    use(context, adding);
    dispatch(context, 1, 1, 1);
    look("added", &added);

    /* 間接の Dispatch: 引数の位置の 3 語が組の数。 */
    {
        static const DWORD ARGUMENTS[6] = {32, USAGE_DEFAULT, 0, 0, 0x10, 0};
        static const DWORD WORDS[8] = {9, 3, 1, 1, 0, 5, 5, 0};
        INITIAL counts = {WORDS, 0, 0};
        void *from = NULL;
        TARGET indirect = target(0, ELEMENTS);
        line("arguments", SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, ARGUMENTS, &counts, &from));
        bind(context, 1, NULL);
        bind(context, 0, indirect.view);
        use(context, triple);
        SLOT(DISPATCH_FROM, context, CONTEXT2_DISPATCH_INDIRECT)(context, from, 4);
        look("indirect", &indirect);
        SLOT(DISPATCH_FROM, context, CONTEXT2_DISPATCH_INDIRECT)(context, from, 16);
        look("indirect-none", &indirect);
        bind(context, 0, NULL);
        bind(context, 1, added.view);
        use(context, adding);
    }

    later = target(0, ELEMENTS);
    line("deferred", SLOT(MAKE_DEFERRED, device, DEVICE3_CREATE_DEFERRED_CONTEXT)(device, 0, &deferred));
    use(deferred, triple);
    bind(deferred, 0, later.view);
    dispatch(deferred, 2, 1, 1);
    /* 引数のバッファは実行する時の中身が読まれる。 */
    {
        static const DWORD ARGUMENTS[6] = {12, USAGE_DEFAULT, 0, 0, 0x10, 0};
        static const DWORD BEFORE[3] = {0, 0, 0}, AFTER[3] = {4, 1, 1};
        INITIAL counts = {BEFORE, 0, 0};
        line("arguments", SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, ARGUMENTS, &counts, &changed));
        SLOT(DISPATCH_FROM, deferred, CONTEXT2_DISPATCH_INDIRECT)(deferred, changed, 0);
        SLOT(UPDATE, context, CONTEXT2_UPDATE_SUBRESOURCE)(context, changed, 0, NULL, AFTER, 0, 0);
    }
    look("recorded", &later);
    line("finish", SLOT(FINISH, deferred, CONTEXT2_FINISH_COMMAND_LIST)(deferred, 0, &list));
    SLOT(EXECUTE, context, CONTEXT2_EXECUTE_COMMAND_LIST)(context, list, 1);
    look("executed", &later);
    SLOT(GET_SHADER, context, CONTEXT2_CS_GET_SHADER)(context, &bound, NULL, &many);
    put("restored");
    put_value("same", bound == adding);
    done();
    put("d3d11compute: end\r\n");
    ExitProcess(42);
}
