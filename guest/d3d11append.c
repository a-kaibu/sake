/*
 * Direct3D 11 の計算の段の追記と取り出し (隠れた数え) と CopyStructureCount を確かめるゲスト。
 * シェーダーは d3dcompiler_47 が cs_5_0 でコンパイルした容器をそのまま持つ。
 */
#include "d3d11.h"

/* AppendStructuredBuffer<uint> o (u0): if (id.x & 1) o.Append(id.x * 10) (numthreads(4,1,1)) */
static const DWORD APPEND[] = {
    0x43425844, 0x358379a6, 0xc11dd351, 0x2e946f79, 0x1eae6dc4, 0x00000001, 0x000002b8, 0x00000005,
    0x00000034, 0x00000138, 0x00000148, 0x00000158, 0x0000021c, 0x46454452, 0x000000fc, 0x00000001,
    0x00000060, 0x00000001, 0x0000003c, 0x43530500, 0x00000100, 0x000000d4, 0x31314452, 0x0000003c,
    0x00000018, 0x00000020, 0x00000028, 0x00000024, 0x0000000c, 0x00000000, 0x0000005c, 0x00000009,
    0x00000006, 0x00000001, 0x00000004, 0x00000000, 0x00000001, 0x00000001, 0xabab006f, 0x0000005c,
    0x00000001, 0x00000078, 0x00000004, 0x00000000, 0x00000003, 0x000000a0, 0x00000000, 0x00000004,
    0x00000002, 0x000000b0, 0x00000000, 0xffffffff, 0x00000000, 0xffffffff, 0x00000000, 0x656c4524,
    0x746e656d, 0x6f776400, 0xab006472, 0x00130000, 0x00010001, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x000000a9, 0x7263694d, 0x666f736f, 0x52282074, 0x4c482029,
    0x53204c53, 0x65646168, 0x6f432072, 0x6c69706d, 0x31207265, 0x00312e30, 0x4e475349, 0x00000008,
    0x00000000, 0x00000008, 0x4e47534f, 0x00000008, 0x00000000, 0x00000008, 0x58454853, 0x000000bc,
    0x00050050, 0x0000002f, 0x0100086a, 0x0400009e, 0x0011e000, 0x00000000, 0x00000004, 0x0200005f,
    0x00020012, 0x02000068, 0x00000002, 0x0400009b, 0x00000004, 0x00000001, 0x00000001, 0x06000001,
    0x00100012, 0x00000000, 0x0002000a, 0x00004001, 0x00000001, 0x0304001f, 0x0010000a, 0x00000000,
    0x07000026, 0x0000d000, 0x00100012, 0x00000000, 0x0002000a, 0x00004001, 0x0000000a, 0x050000b2,
    0x00100012, 0x00000001, 0x0011e000, 0x00000000, 0x090000a8, 0x0011e012, 0x00000000, 0x0010000a,
    0x00000001, 0x00004001, 0x00000000, 0x0010000a, 0x00000000, 0x01000015, 0x0100003e, 0x54415453,
    0x00000094, 0x00000007, 0x00000002, 0x00000000, 0x00000001, 0x00000000, 0x00000001, 0x00000001,
    0x00000001, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x00000001,
};

/* ConsumeStructuredBuffer<uint> i (u0), RWStructuredBuffer<uint> o (u1): o[id.x] = i.Consume() */
static const DWORD CONSUME[] = {
    0x43425844, 0x31904d1c, 0x981e0cb0, 0xada8d064, 0x4e5bbb73, 0x00000001, 0x0000030c, 0x00000005,
    0x00000034, 0x00000198, 0x000001a8, 0x000001b8, 0x00000270, 0x46454452, 0x0000015c, 0x00000002,
    0x00000080, 0x00000002, 0x0000003c, 0x43530500, 0x00000100, 0x00000134, 0x31314452, 0x0000003c,
    0x00000018, 0x00000020, 0x00000028, 0x00000024, 0x0000000c, 0x00000000, 0x0000007c, 0x0000000a,
    0x00000006, 0x00000001, 0x00000004, 0x00000000, 0x00000001, 0x00000001, 0x0000007e, 0x00000006,
    0x00000006, 0x00000001, 0x00000004, 0x00000001, 0x00000001, 0x00000001, 0x006f0069, 0x0000007c,
    0x00000001, 0x000000b0, 0x00000004, 0x00000000, 0x00000003, 0x0000007e, 0x00000001, 0x0000010c,
    0x00000004, 0x00000000, 0x00000003, 0x000000d8, 0x00000000, 0x00000004, 0x00000002, 0x000000e8,
    0x00000000, 0xffffffff, 0x00000000, 0xffffffff, 0x00000000, 0x656c4524, 0x746e656d, 0x6f776400,
    0xab006472, 0x00130000, 0x00010001, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x000000e1, 0x000000d8, 0x00000000, 0x00000004, 0x00000002, 0x000000e8, 0x00000000,
    0xffffffff, 0x00000000, 0xffffffff, 0x00000000, 0x7263694d, 0x666f736f, 0x52282074, 0x4c482029,
    0x53204c53, 0x65646168, 0x6f432072, 0x6c69706d, 0x31207265, 0x00312e30, 0x4e475349, 0x00000008,
    0x00000000, 0x00000008, 0x4e47534f, 0x00000008, 0x00000000, 0x00000008, 0x58454853, 0x000000b0,
    0x00050050, 0x0000002c, 0x0100086a, 0x0400009e, 0x0011e000, 0x00000000, 0x00000004, 0x0400009e,
    0x0011e000, 0x00000001, 0x00000004, 0x0200005f, 0x00020012, 0x02000068, 0x00000001, 0x0400009b,
    0x00000004, 0x00000001, 0x00000001, 0x050000b3, 0x00100012, 0x00000000, 0x0011e000, 0x00000000,
    0x8b0000a7, 0x80002302, 0x00199983, 0x00100012, 0x00000000, 0x0010000a, 0x00000000, 0x00004001,
    0x00000000, 0x0011e006, 0x00000000, 0x080000a8, 0x0011e012, 0x00000001, 0x0002000a, 0x00004001,
    0x00000000, 0x0010000a, 0x00000000, 0x0100003e, 0x54415453, 0x00000094, 0x00000004, 0x00000001,
    0x00000000, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000001, 0x00000001,
};

typedef DWORD(WINAPI *MAKE_SHADER)(void *device, const void *code, DWORD size, void *linkage, void **out);
typedef void(WINAPI *SET_SHADER)(void *context, void *shader, void **instances, DWORD many);
typedef void(WINAPI *SET_VIEWS)(void *context, DWORD start, DWORD many, void **views, const DWORD *initial);
typedef void(WINAPI *DISPATCH)(void *context, DWORD across, DWORD down, DWORD deep);
typedef void(WINAPI *COPY_ALL)(void *context, void *into, void *from);
typedef void(WINAPI *COPY_COUNT)(void *context, void *into, DWORD offset, void *view);
typedef DWORD(WINAPI *MAP_CALL)(void *context, void *resource, DWORD part, DWORD type, DWORD flags, MAPPED *mapped);
typedef void(WINAPI *UNMAP_CALL)(void *context, void *resource, DWORD part);
typedef DWORD(WINAPI *MAKE_DEFERRED)(void *device, DWORD flags, void **out);
typedef DWORD(WINAPI *FINISH)(void *context, DWORD restore, void **list);
typedef void(WINAPI *EXECUTE)(void *context, void *list, DWORD restore);

enum { WORDS = 16, STRUCTURED = 0x40, APPENDING = 2, COUNTING = 4 };

static void *held(void) {
    static const DWORD DESC[6] = {WORDS * 4, USAGE_DEFAULT, BIND_UAV, 0, STRUCTURED, 4};
    static DWORD words[WORDS];
    INITIAL initial = {words, 0, 0};
    void *made = NULL;
    fill(words, sizeof words, 0xCC);
    line("buffer", SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, DESC, &initial, &made));
    return made;
}

/* 数えを受け取る、構造の並びでないバッファ。 */
static void *plain_held(void) {
    static const DWORD DESC[6] = {WORDS * 4, USAGE_DEFAULT, BIND_SRV, 0, 0, 0};
    static DWORD words[WORDS];
    INITIAL initial = {words, 0, 0};
    void *made = NULL;
    fill(words, sizeof words, 0xCC);
    line("plain-buffer", SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, DESC, &initial, &made));
    return made;
}

static void *view(void *buffer, DWORD flags) {
    DWORD desc[5] = {0, 1, 0, WORDS, flags};
    void *made = NULL;
    line("uav", SLOT(MAKE_VIEW, device, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW)(device, buffer, desc, &made));
    return made;
}

static void look(const char *name, void *buffer) {
    static const DWORD READ[6] = {WORDS * 4, USAGE_STAGING, 0, CPU_READ, 0, 0};
    void *staging = NULL;
    MAPPED mapped = {NULL, 0, 0};
    DWORD i;
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, READ, NULL, &staging);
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

static void bind(void *on, DWORD slot, void *bound, const DWORD *initial) { SLOT(SET_VIEWS, on, CONTEXT2_CS_SET_UNORDERED_ACCESS_VIEWS)(on, slot, 1, &bound, initial); }

static void use(void *on, void *program) { SLOT(SET_SHADER, on, CONTEXT2_CS_SET_SHADER)(on, program, NULL, 0); }

static void dispatch(void *on) { SLOT(DISPATCH, on, CONTEXT2_DISPATCH)(on, 1, 1, 1); }

static void counted(void *on, void *into, DWORD offset, void *of) { SLOT(COPY_COUNT, on, CONTEXT2_COPY_STRUCTURE_COUNT)(on, into, offset, of); }

void entry(void) {
    static const DWORD levels[] = {0xB000};
    static const DWORD ZERO = 0, KEEP = 0xFFFFFFFF, TEN = 10, TWO = 2, SEVEN = 7;
    void *appending, *consuming, *list_buffer, *counts, *taken, *appended, *plain, *counter, *taken_view, *deferred = NULL, *list = NULL;
    DWORD level = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11append: start\r\n");
    /* 遅延コンテキストを作るので、SINGLETHREADED を付けない WARP の装置を使う。 */
    line("device", D3D11CreateDevice(NULL, 5, NULL, 0, levels, 1, 7, &device, &level, &context));
    line("append", SLOT(MAKE_SHADER, device, DEVICE3_CREATE_COMPUTE_SHADER)(device, APPEND, sizeof APPEND, NULL, &appending));
    line("consume", SLOT(MAKE_SHADER, device, DEVICE3_CREATE_COMPUTE_SHADER)(device, CONSUME, sizeof CONSUME, NULL, &consuming));
    list_buffer = held();
    counts = plain_held();
    taken = held();
    appended = view(list_buffer, APPENDING);
    taken_view = view(taken, 0);

    counted(context, counts, 0, appended);
    look("new", counts);
    /* 構造の並びのバッファへは何も写らない。 */
    counted(context, list_buffer, 0, appended);
    look("into-structured", list_buffer);
    use(context, appending);
    bind(context, 0, appended, &ZERO);
    dispatch(context);
    counted(context, counts, 4, appended);
    bind(context, 0, appended, &KEEP);
    dispatch(context);
    counted(context, counts, 8, appended);
    bind(context, 0, appended, NULL);
    dispatch(context);
    counted(context, counts, 12, appended);
    look("list", list_buffer);
    bind(context, 0, appended, &TEN);
    dispatch(context);
    counted(context, counts, 16, appended);
    look("list-ten", list_buffer);
    look("counts", counts);

    use(context, consuming);
    bind(context, 1, taken_view, NULL);
    bind(context, 0, appended, &SEVEN);
    dispatch(context);
    counted(context, counts, 20, appended);
    look("taken", taken);
    /* 追記も数えも無い見え方と、4 の倍数でない位置と、外の位置。 */
    plain = view(held(), 0);
    put("plain\r\n");
    counted(context, counts, 24, plain);
    put("unaligned\r\n");
    counted(context, counts, 26, appended);
    put("past\r\n");
    counted(context, counts, WORDS * 4, appended);
    put("straddling\r\n");
    counted(context, counts, WORDS * 4 - 4, appended);
    look("odd", counts);

    counter = view(held(), COUNTING);
    use(context, appending);
    bind(context, 1, NULL, NULL);
    bind(context, 0, counter, &TWO);
    dispatch(context);
    counted(context, counts, 28, counter);
    counted(context, counts, 32, appended);
    look("both", counts);

    line("deferred", SLOT(MAKE_DEFERRED, device, DEVICE3_CREATE_DEFERRED_CONTEXT)(device, 0, &deferred));
    use(deferred, appending);
    bind(deferred, 0, counter, &ZERO);
    dispatch(deferred);
    counted(deferred, counts, 36, counter);
    counted(context, counts, 40, counter);
    look("recorded", counts);
    line("finish", SLOT(FINISH, deferred, CONTEXT2_FINISH_COMMAND_LIST)(deferred, 0, &list));
    SLOT(EXECUTE, context, CONTEXT2_EXECUTE_COMMAND_LIST)(context, list, 0);
    counted(context, counts, 44, counter);
    look("executed", counts);
    put("d3d11append: end\r\n");
    ExitProcess(42);
}
