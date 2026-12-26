/*
 * Direct3D 10 のシェーダ・入力の並び・問い合わせを D3D10 の装置で作り、QueryInterface と問い合わせの答えを確かめる。
 */
#include "d3d11.h"

IMPORT DWORD WINAPI D3D10CreateDevice1(void *adapter, DWORD type, void *software, DWORD flags, DWORD level, DWORD sdk, void **out_device);

enum { CREATE_BUFFER10 = 71, CREATE_TEXTURE_1D10, CREATE_TEXTURE_2D10, CREATE_TEXTURE_3D10 };
enum { GET_DEVICE10 = 3, GET_TYPE10 = 7, SET_PRIORITY10, GET_PRIORITY10, MAP10, UNMAP10, DESC10 };

typedef DWORD(WINAPI *CREATE10)(void *device, const DWORD *desc, const INITIAL *data, void **out);
typedef void(WINAPI *OUT1)(void *object, void *out);
typedef void(WINAPI *WORD1)(void *object, DWORD value);
typedef DWORD(WINAPI *PLAIN)(void *object);
typedef DWORD(WINAPI *MAP_BUFFER)(void *object, DWORD type, DWORD flags, void *out);
typedef DWORD(WINAPI *MAP_TEXTURE)(void *object, DWORD sub, DWORD type, DWORD flags, void *out);
typedef void(WINAPI *UNMAP_BUFFER)(void *object);
typedef void(WINAPI *UNMAP_TEXTURE)(void *object, DWORD sub);

static void *device10;

static const DWORD VERTEX[] = {
    0x43425844, 0x10669b8a, 0x71b0d1a6, 0x7478dd1b, 0xd6aeae85, 0x00000001, 0x000003b4, 0x00000005, 0x00000034, 0x00000118, 0x00000188, 0x000001fc,
    0x00000338, 0x46454452, 0x000000dc, 0x00000001, 0x00000040, 0x00000001, 0x0000001c, 0xfffe0400, 0x00000100, 0x000000b4, 0x0000003c, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x00000001, 0xabab0043, 0x0000003c, 0x00000002, 0x00000058, 0x00000050, 0x00000000,
    0x00000000, 0x00000088, 0x00000000, 0x00000040, 0x00000002, 0x0000008c, 0x00000000, 0x0000009c, 0x00000040, 0x00000010, 0x00000002, 0x000000a4,
    0x00000000, 0xabab006d, 0x00030003, 0x00040004, 0x00000000, 0x00000000, 0x746e6974, 0xababab00, 0x00030001, 0x00040001, 0x00000000, 0x00000000,
    0x7263694d, 0x666f736f, 0x52282074, 0x4c482029, 0x53204c53, 0x65646168, 0x6f432072, 0x6c69706d, 0x31207265, 0x00312e30, 0x4e475349, 0x00000068,
    0x00000003, 0x00000008, 0x00000050, 0x00000000, 0x00000000, 0x00000003, 0x00000000, 0x00000707, 0x00000059, 0x00000000, 0x00000000, 0x00000003,
    0x00000001, 0x00000f0f, 0x0000005f, 0x00000000, 0x00000000, 0x00000003, 0x00000002, 0x00000303, 0x49534f50, 0x4e4f4954, 0x4c4f4300, 0x5400524f,
    0x4f435845, 0x0044524f, 0x4e47534f, 0x0000006c, 0x00000003, 0x00000008, 0x00000050, 0x00000000, 0x00000001, 0x00000003, 0x00000000, 0x0000000f,
    0x0000005c, 0x00000000, 0x00000000, 0x00000003, 0x00000001, 0x0000000f, 0x00000062, 0x00000000, 0x00000000, 0x00000003, 0x00000002, 0x00000c03,
    0x505f5653, 0x7469736f, 0x006e6f69, 0x4f4c4f43, 0x45540052, 0x4f4f4358, 0xab004452, 0x52444853, 0x00000134, 0x00010040, 0x0000004d, 0x04000059,
    0x00208e46, 0x00000000, 0x00000005, 0x0300005f, 0x00101072, 0x00000000, 0x0300005f, 0x001010f2, 0x00000001, 0x0300005f, 0x00101032, 0x00000002,
    0x04000067, 0x001020f2, 0x00000000, 0x00000001, 0x03000065, 0x001020f2, 0x00000001, 0x03000065, 0x00102032, 0x00000002, 0x02000068, 0x00000001,
    0x08000038, 0x001000f2, 0x00000000, 0x00101556, 0x00000000, 0x00208e46, 0x00000000, 0x00000001, 0x0a000032, 0x001000f2, 0x00000000, 0x00208e46,
    0x00000000, 0x00000000, 0x00101006, 0x00000000, 0x00100e46, 0x00000000, 0x0a000032, 0x001000f2, 0x00000000, 0x00208e46, 0x00000000, 0x00000002,
    0x00101aa6, 0x00000000, 0x00100e46, 0x00000000, 0x08000000, 0x001020f2, 0x00000000, 0x00100e46, 0x00000000, 0x00208e46, 0x00000000, 0x00000003,
    0x08000038, 0x001020f2, 0x00000001, 0x00101e46, 0x00000001, 0x00208e46, 0x00000000, 0x00000004, 0x05000036, 0x00102032, 0x00000002, 0x00101046,
    0x00000002, 0x0100003e, 0x54415453, 0x00000074, 0x00000007, 0x00000001, 0x00000000, 0x00000006, 0x00000005, 0x00000000, 0x00000000, 0x00000001,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
};
static const DWORD PIXEL[] = {
    0x43425844, 0x71772945, 0x7130fe50, 0x45a5be72, 0xb1e5aa3f, 0x00000001, 0x00000284, 0x00000005, 0x00000034, 0x000000c4, 0x00000138, 0x0000016c,
    0x00000208, 0x46454452, 0x00000088, 0x00000000, 0x00000000, 0x00000002, 0x0000001c, 0xffff0400, 0x00000100, 0x00000060, 0x0000005c, 0x00000003,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x00000001, 0x0000005e, 0x00000002, 0x00000005, 0x00000004, 0xffffffff, 0x00000000,
    0x00000001, 0x0000000d, 0x00740073, 0x7263694d, 0x666f736f, 0x52282074, 0x4c482029, 0x53204c53, 0x65646168, 0x6f432072, 0x6c69706d, 0x31207265,
    0x00312e30, 0x4e475349, 0x0000006c, 0x00000003, 0x00000008, 0x00000050, 0x00000000, 0x00000001, 0x00000003, 0x00000000, 0x0000000f, 0x0000005c,
    0x00000000, 0x00000000, 0x00000003, 0x00000001, 0x00000f0f, 0x00000062, 0x00000000, 0x00000000, 0x00000003, 0x00000002, 0x00000303, 0x505f5653,
    0x7469736f, 0x006e6f69, 0x4f4c4f43, 0x45540052, 0x4f4f4358, 0xab004452, 0x4e47534f, 0x0000002c, 0x00000001, 0x00000008, 0x00000020, 0x00000000,
    0x00000000, 0x00000003, 0x00000000, 0x0000000f, 0x545f5653, 0x65677261, 0xabab0074, 0x52444853, 0x00000094, 0x00000040, 0x00000025, 0x0300005a,
    0x00106000, 0x00000000, 0x04001858, 0x00107000, 0x00000000, 0x00005555, 0x03001062, 0x001010f2, 0x00000001, 0x03001062, 0x00101032, 0x00000002,
    0x03000065, 0x001020f2, 0x00000000, 0x02000068, 0x00000001, 0x09000045, 0x001000f2, 0x00000000, 0x00101046, 0x00000002, 0x00107e46, 0x00000000,
    0x00106000, 0x00000000, 0x07000038, 0x001020f2, 0x00000000, 0x00100e46, 0x00000000, 0x00101e46, 0x00000001, 0x0100003e, 0x54415453, 0x00000074,
    0x00000003, 0x00000001, 0x00000000, 0x00000003, 0x00000001, 0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
};
static const DWORD SOLID_PIXEL[] = {
    0x43425844, 0x58520009, 0x0e53be8d, 0x815d7959, 0x794e365d, 0x00000001, 0x00000180, 0x00000005, 0x00000034, 0x00000080, 0x00000090, 0x000000c4,
    0x00000104, 0x46454452, 0x00000044, 0x00000000, 0x00000000, 0x00000000, 0x0000001c, 0xffff0400, 0x00000100, 0x0000001c, 0x7263694d, 0x666f736f,
    0x52282074, 0x4c482029, 0x53204c53, 0x65646168, 0x6f432072, 0x6c69706d, 0x31207265, 0x00312e30, 0x4e475349, 0x00000008, 0x00000000, 0x00000008,
    0x4e47534f, 0x0000002c, 0x00000001, 0x00000008, 0x00000020, 0x00000000, 0x00000000, 0x00000003, 0x00000000, 0x0000000f, 0x545f5653, 0x65677261,
    0xabab0074, 0x52444853, 0x00000038, 0x00000040, 0x0000000e, 0x03000065, 0x001020f2, 0x00000000, 0x08000036, 0x001020f2, 0x00000000, 0x00004002,
    0x3f800000, 0x3f000000, 0x3e800000, 0x3f800000, 0x0100003e, 0x54415453, 0x00000074, 0x00000002, 0x00000000, 0x00000000, 0x00000001, 0x00000000,
    0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
};
#define D3D10_IID(first) {0x9b7e4c00 + (first), 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}}
static const struct { const char *name; IID iid; } NAMES[] = {
    {"unknown", {0x00000000, 0x0000, 0x0000, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}}},
    {"child10", D3D10_IID(0)},
    {"child11", {0x1841e5c8, 0x16b0, 0x489b, {0xbc, 0xc8, 0x44, 0xcf, 0xb0, 0xd5, 0xde, 0xae}}},
    {"vs10", D3D10_IID(0x0A)},
    {"gs10", {0x6316be88, 0x54cd, 0x4040, {0xab, 0x44, 0x20, 0x46, 0x1b, 0xc8, 0x1f, 0x68}}},
    {"ps10", {0x4968b601, 0x9d00, 0x4cde, {0x83, 0x46, 0x8e, 0x7f, 0x67, 0x58, 0x19, 0xb6}}},
    {"layout10", D3D10_IID(0x0B)},
    {"async10", D3D10_IID(0x0D)},
    {"query10", D3D10_IID(0x0E)},
    {"predicate10", D3D10_IID(0x10)},
    {"counter10", D3D10_IID(0x11)},
    {"vs11", {0x3b301d64, 0xd678, 0x4289, {0x88, 0x97, 0x22, 0xf8, 0x92, 0x8b, 0x72, 0xf3}}},
    {"ps11", {0xea82e40d, 0x51dc, 0x4f33, {0x93, 0xd4, 0xdb, 0x7c, 0x91, 0x25, 0xae, 0x8c}}},
    {"layout11", {0xe4819ddc, 0x4cf0, 0x4025, {0xbd, 0x26, 0x5d, 0xe8, 0x2a, 0x3e, 0x07, 0xb7}}},
    {"async11", {0x4b35d0cd, 0x1e15, 0x4258, {0x9c, 0x98, 0x1b, 0x13, 0x33, 0xf6, 0xdd, 0x3b}}},
    {"query11", {0xd6c00747, 0x87b7, 0x425e, {0xb8, 0x4d, 0x44, 0xd1, 0x08, 0x56, 0x0a, 0xfd}}},
    {"predicate11", {0x9eb576dd, 0x9f77, 0x4d86, {0x81, 0xaa, 0x8b, 0xab, 0x5f, 0xe4, 0x90, 0xe2}}},
};

enum { CREATE_LAYOUT10 = 78, CREATE_VS10, CREATE_GS10, CREATE_PS10 = 82, CREATE_QUERY10 = 87, CREATE_PREDICATE10, CREATE_COUNTER10 };
enum { Q_BEGIN = 7, Q_END, Q_DATA, Q_SIZE, QUERY_DESC10 };
enum { CREATE_LAYOUT11 = 11, CREATE_VS11, CREATE_PS11 = 15, CREATE_QUERY11 = 24, CREATE_PREDICATE11 };

typedef DWORD(WINAPI *SHADER10)(void *device, const void *code, DWORD len, void **out);
typedef DWORD(WINAPI *SHADER11)(void *device, const void *code, DWORD len, void *linkage, void **out);
typedef DWORD(WINAPI *LAYOUT)(void *device, const void *elements, DWORD many, const void *code, DWORD len, void **out);
typedef DWORD(WINAPI *MAKE_OBJECT)(void *device, const DWORD *desc, void **out);
typedef void(WINAPI *STEP)(void *query);
typedef DWORD(WINAPI *DATA)(void *query, void *out, DWORD len, DWORD flags);
typedef DWORD(WINAPI *SIZE)(void *query);

typedef struct {
    const char *name;
    DWORD index, format, slot, offset, class, step;
} ELEMENT;
static const ELEMENT ELEMENTS[] = {
    {"POSITION", 0, 6, 0, 0, 0, 0},
    {"COLOR", 0, 2, 0, 12, 0, 0},
    {"TEXCOORD", 0, 16, 0, 28, 0, 0},
};

IMPORT void WINAPI Sleep(DWORD milliseconds);

static void queried(void *made) {
    DWORD i;
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        void *got = (void *)0x11;
        DWORD answer = SLOT(QUERY, made, QUERY_INTERFACE)(made, &NAMES[i].iid, &got);
        put(" ");
        put(NAMES[i].name);
        put_value("hr", answer);
        if (answer == 0) {
            put_value("same", got == made);
            SLOT(COUNT, got, RELEASE)(got);
        }
    }
}

static void belongs(void *made, void *expected) {
    void *owner = (void *)0x11;
    SLOT(OUT1, made, GET_DEVICE10)(made, &owner);
    put_value("owner", owner == expected ? 1u : (DWORD)owner);
    if (owner == expected) {
        put_value("devicecount", SLOT(COUNT, owner, RELEASE)(owner));
    }
}

/* 作った物の答えを書いて返す。 */
static void reported(const char *name, DWORD answer, void *made, int names) {
    put(name);
    put_value("hr", answer);
    put_value("error", GetLastError());
    if (answer != 0) {
        put_value("out", (DWORD)made);
        done();
        return;
    }
    belongs(made, device10);
    if (names) {
        queried(made);
    }
    put_value("release", SLOT(COUNT, made, RELEASE)(made));
    done();
}

static void shader(const char *name, DWORD slot, const void *code, DWORD len, int names) {
    void *made = (void *)0x11;
    DWORD answer;
    SetLastError(1234u);
    answer = SLOT(SHADER10, device10, slot)(device10, code, len, &made);
    reported(name, answer, made, names);
}

static void layout(const char *name, const ELEMENT *elements, DWORD many, const void *code, DWORD len, int names) {
    void *made = (void *)0x11;
    DWORD answer;
    SetLastError(1234u);
    answer = SLOT(LAYOUT, device10, CREATE_LAYOUT10)(device10, elements, many, code, len, &made);
    reported(name, answer, made, names);
}

typedef void(WINAPI *CONTEXT_STEP)(void *context, void *query);
typedef DWORD(WINAPI *CONTEXT_DATA)(void *context, void *query, void *out, DWORD len, DWORD flags);

static void shaders(void) {
    void *made = (void *)0x11, *again = (void *)0x11;
    shader("vs", CREATE_VS10, VERTEX, sizeof VERTEX, 1);
    shader("ps", CREATE_PS10, PIXEL, sizeof PIXEL, 1);
    shader("gsbad", CREATE_GS10, VERTEX, sizeof VERTEX, 0);
    shader("vsbad", CREATE_VS10, PIXEL, sizeof PIXEL, 0);
    shader("psshort", CREATE_PS10, PIXEL, 16, 0);
    shader("psempty", CREATE_PS10, PIXEL, 0, 0);
    shader("psnull", CREATE_PS10, NULL, sizeof PIXEL, 0);
    put_value("vsnullout", SLOT(SHADER10, device10, CREATE_VS10)(device10, VERTEX, sizeof VERTEX, NULL));
    put_value("psbadnullout", SLOT(SHADER10, device10, CREATE_PS10)(device10, VERTEX, sizeof VERTEX, NULL));
    done();
    SLOT(SHADER10, device10, CREATE_PS10)(device10, SOLID_PIXEL, sizeof SOLID_PIXEL, &made);
    SLOT(SHADER10, device10, CREATE_PS10)(device10, SOLID_PIXEL, sizeof SOLID_PIXEL, &again);
    put_value("plainshared", made == again);
    put_value("count", SLOT(COUNT, again, RELEASE)(again));
    if (made != again) {
        SLOT(COUNT, made, RELEASE)(made);
    }
    done();
    layout("layout", ELEMENTS, 3, VERTEX, sizeof VERTEX, 1);
    layout("layoutshort", ELEMENTS, 2, VERTEX, sizeof VERTEX, 0);
    layout("layoutnone", ELEMENTS, 0, VERTEX, sizeof VERTEX, 0);
    layout("layoutps", ELEMENTS, 3, PIXEL, sizeof PIXEL, 0);
    put_value("layoutnullout", SLOT(LAYOUT, device10, CREATE_LAYOUT10)(device10, ELEMENTS, 3, VERTEX, sizeof VERTEX, NULL));
    done();
}

/* 答えが出るまで尋ねる。 */
static DWORD drawn(void *query, DWORD *words, DWORD len) {
    DWORD answer, tries;
    for (tries = 0; tries < 100000; tries++) {
        answer = SLOT(DATA, query, Q_DATA)(query, words, len, 0);
        if (answer != 1) {
            break;
        }
        Sleep(1);
    }
    return answer;
}

static void asked(DWORD kind, DWORD misc, DWORD slot) {
    void *made = (void *)0x11;
    DWORD desc[2], got[4], words[24], size, answer;
    desc[0] = kind;
    desc[1] = misc;
    SetLastError(1234u);
    answer = SLOT(MAKE_OBJECT, device10, slot)(device10, desc, &made);
    put(slot == CREATE_QUERY10 ? "query" : "predicate");
    put_value("kind", kind);
    put_value("misc", misc);
    put_value("hr", answer);
    put_value("error", GetLastError());
    if (answer != 0) {
        put_value("out", (DWORD)made);
        done();
        return;
    }
    size = SLOT(SIZE, made, Q_SIZE)(made);
    put_value("size", size);
    fill(got, sizeof got, 0xCC);
    SLOT(OUT1, made, QUERY_DESC10)(made, got);
    put_words(got, 3);
    belongs(made, device10);
    if (misc == 0 && (kind == 0 || kind == 5)) {
        queried(made);
    }
    done();
    fill(words, sizeof words, 0xCC);
    put_value("unbegun", SLOT(DATA, made, Q_DATA)(made, words, size, 0));
    SLOT(STEP, made, Q_BEGIN)(made);
    put_value("open", SLOT(DATA, made, Q_DATA)(made, words, size, 0));
    SLOT(STEP, made, Q_END)(made);
    fill(words, sizeof words, 0xCC);
    answer = drawn(made, words, size);
    put_value("data", answer);
    if (answer != 0) {
        /* 失敗した時に出力先へ書かれる中身は定まらない。 */
    } else if (kind == 2) {
        put_value("nonzero", (words[0] | words[1]) != 0);
    } else if (kind == 3) {
        put_value("frequency", (words[0] | words[1]) != 0);
        put_value("disjoint", words[2]);
    } else {
        put_words(words, size / 4 + 1);
    }
    put_value("nodata", SLOT(DATA, made, Q_DATA)(made, NULL, 0, 0));
    fill(words, sizeof words, 0xCC);
    put_value("nosize", SLOT(DATA, made, Q_DATA)(made, words, 0, 0));
    put_words(words, 2);
    put_value("wrong", SLOT(DATA, made, Q_DATA)(made, words, size + 4, 0));
    put_value("flush", SLOT(DATA, made, Q_DATA)(made, NULL, size, 1));
    put_value("flags", SLOT(DATA, made, Q_DATA)(made, NULL, size, 2));
    put_value("release", SLOT(COUNT, made, RELEASE)(made));
    done();
}

static void queries(void) {
    DWORD kind, desc[2] = {0, 0};
    void *made = (void *)0x11;
    for (kind = 0; kind <= 8; kind++) {
        asked(kind, 0, CREATE_QUERY10);
    }
    asked(5, 1, CREATE_QUERY10);
    asked(0, 1, CREATE_QUERY10);
    asked(0, 2, CREATE_QUERY10);
    for (kind = 0; kind <= 7; kind++) {
        asked(kind, 0, CREATE_PREDICATE10);
    }
    asked(5, 1, CREATE_PREDICATE10);
    asked(7, 1, CREATE_PREDICATE10);
    put_value("querynullout", SLOT(MAKE_OBJECT, device10, CREATE_QUERY10)(device10, desc, NULL));
    desc[0] = 5;
    put_value("predicatenullout", SLOT(MAKE_OBJECT, device10, CREATE_PREDICATE10)(device10, desc, NULL));
    done();
    for (kind = 0; kind < 3; kind++) {
        desc[0] = kind == 2 ? 0x40000000 : kind;
        desc[1] = 0;
        made = (void *)0x11;
        put_value("counter", SLOT(MAKE_OBJECT, device10, CREATE_COUNTER10)(device10, desc, &made));
        put_value("out", (DWORD)made);
        done();
    }
}

IMPORT DWORD WINAPI D3DCompile(const void *source, DWORD size, const char *name, const void *defines, const void *include, const char *start, const char *target, DWORD flags, DWORD effect, void **code, void **errors);

typedef void *(WINAPI *BUFFER_POINTER)(void *blob);
typedef DWORD(WINAPI *BUFFER_SIZE)(void *blob);

/* 版の違うシェーダを D3D10 の装置で作る。 */
static void models(void) {
    static const char SOURCE_VS[] = "float4 main():SV_Position{return float4(0,0,0,1);}";
    static const struct { const char *target; DWORD slot; } CASES[] = {
        {"vs_4_0", CREATE_VS10}, {"vs_4_1", CREATE_VS10}, {"vs_5_0", CREATE_VS10},
    };
    DWORD level, i;
    for (level = 0; level < 2; level++) {
        DWORD answer;
        if (level == 1) {
            SLOT(COUNT, device10, RELEASE)(device10);
            answer = D3D10CreateDevice1(NULL, 5, NULL, 0, 0xA000, 32, &device10);
            put_value("create100", answer);
            done();
        }
        for (i = 0; i < sizeof CASES / sizeof CASES[0]; i++) {
            void *blob = NULL, *errors = NULL;
            answer = D3DCompile(SOURCE_VS, sizeof SOURCE_VS - 1, NULL, NULL, NULL, "main", CASES[i].target, 0, 0, &blob, &errors);
            put(CASES[i].target);
            put_value("compiled", answer);
            if (answer == 0) {
                void *made = (void *)0x11;
                const void *code = SLOT(BUFFER_POINTER, blob, 3)(blob);
                DWORD len = SLOT(BUFFER_SIZE, blob, 4)(blob);
                answer = SLOT(SHADER10, device10, CASES[i].slot)(device10, code, len, &made);
                put_value("hr", answer);
                if (answer == 0) {
                    SLOT(COUNT, made, RELEASE)(made);
                } else {
                    put_value("out", (DWORD)made);
                }
                SLOT(COUNT, blob, RELEASE)(blob);
            }
            done();
        }
    }
}

static void counters(void) {
    DWORD desc[2], i;
    for (i = 0; i <= 24; i++) {
        void *made = (void *)0x11;
        desc[0] = i < 22 ? i : i == 22 ? 0x3FFFFFFF : i == 23 ? 0x40000000 : 0x40000001;
        desc[1] = 0;
        put_value("counter", desc[0]);
        put_value("hr", SLOT(MAKE_OBJECT, device10, CREATE_COUNTER10)(device10, desc, &made));
        put_value("out", (DWORD)made);
        done();
    }
    desc[0] = 0;
    desc[1] = 1;
    put_value("countermisc", SLOT(MAKE_OBJECT, device10, CREATE_COUNTER10)(device10, desc, NULL));
    put_value("counternodesc", SLOT(MAKE_OBJECT, device10, CREATE_COUNTER10)(device10, NULL, NULL));
    done();
}

/* 条件の手がかりの旗のある隠れの条件の、D3D11 の文脈の GetData。 */
static void hinted(void) {
    static const DWORD HINT[2] = {5, 1};
    void *made = NULL;
    DWORD words[2], answer;
    answer = SLOT(MAKE_OBJECT, device, CREATE_PREDICATE11)(device, HINT, &made);
    put_value("hinted", answer);
    if (answer == 0) {
        SLOT(CONTEXT_STEP, context, 27)(context, made);
        SLOT(CONTEXT_STEP, context, 28)(context, made);
        put_value("data", SLOT(CONTEXT_DATA, context, 29)(context, made, words, 4, 0));
        put_value("nodata", SLOT(CONTEXT_DATA, context, 29)(context, made, NULL, 0, 0));
        SLOT(COUNT, made, RELEASE)(made);
    }
    done();
}

/* D3D11 の文脈で答えが出るまで尋ねる。 */
static DWORD answered(void *query, DWORD *words) {
    DWORD answer, tries;
    for (tries = 0; tries < 100000; tries++) {
        answer = SLOT(CONTEXT_DATA, context, 29)(context, query, words, 4, 0);
        if (answer != 1) {
            break;
        }
        Sleep(1);
    }
    return answer;
}

static void from11(void) {
    static const DWORD EVENT[2] = {0, 0}, OCCLUSION[2] = {5, 0};
    void *made[5] = {NULL, NULL, NULL, NULL, NULL};
    static const char *const LABELS[5] = {"vs11made", "ps11made", "layout11made", "query11made", "predicate11made"};
    DWORD i;
    open_device();
    SLOT(SHADER11, device, CREATE_VS11)(device, VERTEX, sizeof VERTEX, NULL, &made[0]);
    SLOT(SHADER11, device, CREATE_PS11)(device, PIXEL, sizeof PIXEL, NULL, &made[1]);
    SLOT(LAYOUT, device, CREATE_LAYOUT11)(device, ELEMENTS, 3, VERTEX, sizeof VERTEX, &made[2]);
    SLOT(MAKE_OBJECT, device, CREATE_QUERY11)(device, EVENT, &made[3]);
    SLOT(MAKE_OBJECT, device, CREATE_PREDICATE11)(device, OCCLUSION, &made[4]);
    for (i = 0; i < 5; i++) {
        put(LABELS[i]);
        put_value("made", made[i] != NULL);
        if (made[i] != NULL) {
            void *face = NULL;
            queried(made[i]);
            if (SLOT(QUERY, made[i], QUERY_INTERFACE)(made[i], &NAMES[1].iid, &face) == 0) {
                {
                    void *owner = (void *)0x11;
                    SLOT(OUT1, face, GET_DEVICE10)(face, &owner);
                    put_value("owner", (DWORD)owner);
                }
                if (i >= 3) {
                    put_value("size", SLOT(SIZE, face, Q_SIZE)(face));
                }
                SLOT(COUNT, face, RELEASE)(face);
            }
            if (i >= 3) {
                DWORD words[4];
                SLOT(CONTEXT_STEP, context, 27)(context, made[i]);
                SLOT(CONTEXT_STEP, context, 28)(context, made[i]);
                put_value("data", answered(made[i], words));
                put_value("nullsized", SLOT(CONTEXT_DATA, context, 29)(context, made[i], NULL, 4, 0));
                fill(words, sizeof words, 0xCC);
                put_value("nosize", SLOT(CONTEXT_DATA, context, 29)(context, made[i], words, 0, 0));
                put_words(words, 2);
            }
            SLOT(COUNT, made[i], RELEASE)(made[i]);
        }
        done();
    }
}

void entry(void) {
    DWORD answer;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d10objects: start\r\n");
    answer = D3D10CreateDevice1(NULL, 5, NULL, 0, 0xA100, 32, &device10);
    put_value("create", answer);
    done();
    shaders();
    queries();
    from11();
    hinted();
    counters();
    models();
    put("d3d10objects: end\r\n");
    ExitProcess(42);
}
