/*
 * Direct3D 11 のシェーダと入力の並びの縦断シナリオ (体験版 35b2 の Unity が使う呼び出し)。
 *
 * - 翻訳済みのシェーダ (DXBC) を作る答え、参照の数、出力の番地が NULL のとき。
 * - 壊れた DXBC と、段の合わない DXBC の答え。
 * - 入力の並びの答え。
 * - 結び付けたシェーダと並びを *Get* が返す物と、参照の数。
 *
 * DXBC は自作の HLSL (頂点は m * p の和、画素は t.Sample(s, uv) * color) を d3dcompiler_47.dll の vs_4_0・ps_4_0 で翻訳した物。
 */
#include "d3d11.h"

/* 頂点のシェーダ。 */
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
/* 画素のシェーダ。 */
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
/* 定数を返す画素のシェーダ。 */
static const DWORD PLAIN[] = {
    0x43425844, 0x58520009, 0x0e53be8d, 0x815d7959, 0x794e365d, 0x00000001, 0x00000180, 0x00000005, 0x00000034, 0x00000080, 0x00000090, 0x000000c4,
    0x00000104, 0x46454452, 0x00000044, 0x00000000, 0x00000000, 0x00000000, 0x0000001c, 0xffff0400, 0x00000100, 0x0000001c, 0x7263694d, 0x666f736f,
    0x52282074, 0x4c482029, 0x53204c53, 0x65646168, 0x6f432072, 0x6c69706d, 0x31207265, 0x00312e30, 0x4e475349, 0x00000008, 0x00000000, 0x00000008,
    0x4e47534f, 0x0000002c, 0x00000001, 0x00000008, 0x00000020, 0x00000000, 0x00000000, 0x00000003, 0x00000000, 0x0000000f, 0x545f5653, 0x65677261,
    0xabab0074, 0x52444853, 0x00000038, 0x00000040, 0x0000000e, 0x03000065, 0x001020f2, 0x00000000, 0x08000036, 0x001020f2, 0x00000000, 0x00004002,
    0x3f800000, 0x3f000000, 0x3e800000, 0x3f800000, 0x0100003e, 0x54415453, 0x00000074, 0x00000002, 0x00000000, 0x00000000, 0x00000001, 0x00000000,
    0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
};
typedef DWORD(WINAPI *MAKE_SHADER)(void *device, const void *code, DWORD size, void *linkage, void **out);
typedef struct {
    const char *semantic;
    DWORD index, format, slot, offset, class, rate;
} ELEMENT;
typedef DWORD(WINAPI *MAKE_LAYOUT)(void *device, const ELEMENT *elements, DWORD many, const void *code, DWORD size, void **out);
typedef void(WINAPI *SHADER_CALL)(void *context, void *shader, void **classes, DWORD many);
typedef void(WINAPI *SHADER_TAKE)(void *context, void **shader, void **classes, DWORD *many);
typedef void(WINAPI *ONE_CALL)(void *context, void *object);
typedef void(WINAPI *ONE_TAKE)(void *context, void **object);
typedef void(WINAPI *PLAIN_CALL)(void *context);

#define CTX(type, slot) SLOT(type, context, slot)

static DWORD device_before;

static void *shader(const char *name, DWORD slot, const void *code, DWORD size) {
    void *made = (void *)0x11;
    DWORD answer = SLOT(MAKE_SHADER, device, slot)(device, code, size, NULL, &made);
    put(name);
    put_value("hr", answer);
    if (answer != 0) {
        put_value("out", (DWORD)made);
        made = NULL;
    } else {
        put_value("count", count(made));
        put_value("device", count(device) - device_before);
    }
    done();
    return made;
}

static void release(void *object) {
    if (object != NULL) {
        SLOT(COUNT, object, RELEASE)(object);
    }
}

static DWORD copy[256];

static DWORD *twist(const DWORD *code, DWORD words, DWORD at, DWORD value) {
    DWORD i;
    for (i = 0; i < words; i++) {
        copy[i] = code[i];
    }
    copy[at] = value;
    return copy;
}

static void shaders(void) {
    static const char *const NAMES[] = {"vertex", "geometry", "", "pixel", "hull", "domain", "compute"};
    static const DWORD SLOTS[] = {DEVICE3_CREATE_VERTEX_SHADER, DEVICE3_CREATE_GEOMETRY_SHADER, 0, DEVICE3_CREATE_PIXEL_SHADER, DEVICE3_CREATE_HULL_SHADER, DEVICE3_CREATE_DOMAIN_SHADER, DEVICE3_CREATE_COMPUTE_SHADER};
    DWORD i;
    for (i = 0; i < 7; i++) {
        if (SLOTS[i] != 0) {
            put("vs.as.");
            release(shader(NAMES[i], SLOTS[i], VERTEX, sizeof VERTEX));
            put("ps.as.");
            release(shader(NAMES[i], SLOTS[i], PIXEL, sizeof PIXEL));
        }
    }
    release(shader("plain", DEVICE3_CREATE_PIXEL_SHADER, PLAIN, sizeof PLAIN));
    release(shader("longer", DEVICE3_CREATE_PIXEL_SHADER, twist(PLAIN, sizeof PLAIN / 4, 200, 0), sizeof PLAIN + 16));
    release(shader("shorter", DEVICE3_CREATE_PIXEL_SHADER, PLAIN, sizeof PLAIN - 4));
    release(shader("size0", DEVICE3_CREATE_PIXEL_SHADER, PLAIN, 0));
    release(shader("size4", DEVICE3_CREATE_PIXEL_SHADER, PLAIN, 4));
    release(shader("magic", DEVICE3_CREATE_PIXEL_SHADER, twist(PLAIN, sizeof PLAIN / 4, 0, 0x12345678), sizeof PLAIN));
    release(shader("checksum", DEVICE3_CREATE_PIXEL_SHADER, twist(PLAIN, sizeof PLAIN / 4, 1, 0), sizeof PLAIN));
    release(shader("body", DEVICE3_CREATE_PIXEL_SHADER, twist(PLAIN, sizeof PLAIN / 4, 60, 0x3E800000), sizeof PLAIN));
    release(shader("null", DEVICE3_CREATE_PIXEL_SHADER, NULL, 0));
    put("nullout");
    put_value("good", SLOT(MAKE_SHADER, device, DEVICE3_CREATE_PIXEL_SHADER)(device, PLAIN, sizeof PLAIN, NULL, NULL));
    put_value("bad", SLOT(MAKE_SHADER, device, DEVICE3_CREATE_PIXEL_SHADER)(device, VERTEX, sizeof VERTEX, NULL, NULL));
    done();
}

static void *layout(const char *name, const ELEMENT *elements, DWORD many, const void *code, DWORD size) {
    void *made = (void *)0x11;
    DWORD answer = SLOT(MAKE_LAYOUT, device, DEVICE3_CREATE_INPUT_LAYOUT)(device, elements, many, code, size, &made);
    put("layout.");
    put(name);
    put_value("hr", answer);
    if (answer != 0) {
        put_value("out", (DWORD)made);
        made = NULL;
    } else {
        put_value("count", count(made));
    }
    done();
    return made;
}

static ELEMENT elements[4];

/* `elements` をよい並びに戻す。 */
static void good(void) {
    static const ELEMENT GOOD[] = {{"POSITION", 0, 6, 0, 0, 0, 0}, {"COLOR", 0, 0x1C, 0, 12, 0, 0}, {"TEXCOORD", 0, 0x10, 0, 0xFFFFFFFF, 0, 0}, {"NORMAL", 0, 6, 1, 0, 0, 0}};
    DWORD i;
    for (i = 0; i < 4; i++) {
        elements[i] = GOOD[i];
    }
}

IMPORT DWORD WINAPI D3DGetBlobPart(const void *data, DWORD size, DWORD part, DWORD flags, void **blob);
typedef void *(WINAPI *POINTER)(void *self);
enum { BLOB_GET_BUFFER_POINTER = 3, BLOB_GET_BUFFER_SIZE };

/* 命令の区画を剥がして入力の署名だけにした入れ物 (D3DGetBlobPart の D3D_BLOB_INPUT_SIGNATURE_BLOB) で並びを作る。 */
static void signature_layouts(const char *name, const DWORD *code, DWORD size) {
    void *blob = NULL;
    put_value("part.hr", D3DGetBlobPart(code, size, 0, 0, &blob));
    done();
    DWORD length = SLOT(COUNT, blob, BLOB_GET_BUFFER_SIZE)(blob);
    const void *bytes = SLOT(POINTER, blob, BLOB_GET_BUFFER_POINTER)(blob);
    put_value("part.size", length);
    done();
    release(layout(name, elements, 3, bytes, length));
    release(layout(name, elements, 2, bytes, length));
    SLOT(COUNT, blob, RELEASE)(blob);
}

static void signatures(void) {
    signature_layouts("signature", VERTEX, sizeof VERTEX);
    signature_layouts("signature-pixel", PIXEL, sizeof PIXEL);
}

static void layouts(void) {
    good();
    release(layout("good", elements, 3, VERTEX, sizeof VERTEX));
    release(layout("extra", elements, 4, VERTEX, sizeof VERTEX));
    release(layout("missing", elements, 2, VERTEX, sizeof VERTEX));
    release(layout("none", elements, 0, VERTEX, sizeof VERTEX));
    release(layout("pixel", elements, 3, PIXEL, sizeof PIXEL));
    signatures();
    release(layout("damaged", elements, 3, twist(VERTEX, sizeof VERTEX / 4, 1, 0), sizeof VERTEX));
    elements[0].semantic = "position";
    release(layout("lowercase", elements, 3, VERTEX, sizeof VERTEX));
    good();
    elements[1].index = 1;
    release(layout("index", elements, 3, VERTEX, sizeof VERTEX));
    good();
    elements[1].format = 0x1B;
    release(layout("typeless", elements, 3, VERTEX, sizeof VERTEX));
    elements[1].format = 0x1E;
    release(layout("integer", elements, 3, VERTEX, sizeof VERTEX));
    elements[1].format = 0x47;
    release(layout("blocks", elements, 3, VERTEX, sizeof VERTEX));
    elements[1].format = 0;
    release(layout("format0", elements, 3, VERTEX, sizeof VERTEX));
    good();
    elements[1].offset = 14;
    release(layout("offset14", elements, 3, VERTEX, sizeof VERTEX));
    elements[1].offset = 4;
    release(layout("overlap", elements, 3, VERTEX, sizeof VERTEX));
    elements[1].offset = 2045;
    release(layout("offset2045", elements, 3, VERTEX, sizeof VERTEX));
    elements[1].offset = 4096;
    release(layout("offset4096", elements, 3, VERTEX, sizeof VERTEX));
    good();
    elements[1].slot = 31;
    release(layout("slot31", elements, 3, VERTEX, sizeof VERTEX));
    elements[1].slot = 32;
    release(layout("slot32", elements, 3, VERTEX, sizeof VERTEX));
    good();
    elements[1].rate = 1;
    release(layout("rate", elements, 3, VERTEX, sizeof VERTEX));
    elements[1].class = 1;
    release(layout("mixed", elements, 3, VERTEX, sizeof VERTEX));
    elements[1].slot = 1;
    release(layout("instance", elements, 3, VERTEX, sizeof VERTEX));
    elements[1].class = 2;
    release(layout("class2", elements, 3, VERTEX, sizeof VERTEX));
    good();
    put("layout.nullout");
    put_value("good", SLOT(MAKE_LAYOUT, device, DEVICE3_CREATE_INPUT_LAYOUT)(device, elements, 3, VERTEX, sizeof VERTEX, NULL));
    put_value("bad", SLOT(MAKE_LAYOUT, device, DEVICE3_CREATE_INPUT_LAYOUT)(device, elements, 2, VERTEX, sizeof VERTEX, NULL));
    done();
}

static void queries(const char *name, void *object) {
    static const struct {
        const char *name;
        IID iid;
    } NAMES[] = {
        {"unknown", {0x00000000, 0x0000, 0x0000, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}}},
        {"child", {0x1841e5c8, 0x16b0, 0x489b, {0xbc, 0xc8, 0x44, 0xcf, 0xb0, 0xd5, 0xde, 0xae}}},
        {"vertex", {0x3b301d64, 0xd678, 0x4289, {0x88, 0x97, 0x22, 0xf8, 0x92, 0x8b, 0x72, 0xf3}}},
        {"pixel", {0xea82e40d, 0x51dc, 0x4f33, {0x93, 0xd4, 0xdb, 0x7c, 0x91, 0x25, 0xae, 0x8c}}},
        {"layout", {0xe4819ddc, 0x4cf0, 0x4025, {0xbd, 0x26, 0x5d, 0xe8, 0x2a, 0x3e, 0x07, 0xb7}}},
        {"dxgi.object", {0xaec22fb8, 0x76f3, 0x4639, {0x9b, 0xe0, 0x28, 0xeb, 0x43, 0xa6, 0x7a, 0x2e}}},
    };
    DWORD i;
    put(name);
    put(" queries");
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        void *got = (void *)0x11;
        DWORD answer = SLOT(QUERY, object, QUERY_INTERFACE)(object, &NAMES[i].iid, &got);
        put(" ");
        put(NAMES[i].name);
        if (answer == 0) {
            put(got == object ? "=" : "~");
            put_hex(SLOT(COUNT, got, RELEASE)(got));
        } else {
            put_value("hr", answer);
            put_value("out", (DWORD)got);
        }
    }
    done();
}

/* 結び付けて、返る物と数を書く。 */
static void bind(const char *name, DWORD set, DWORD get, void *object) {
    void *got = (void *)0x11, *classes[1] = {(void *)0x22};
    DWORD many = 1;
    CTX(SHADER_CALL, set)(context, object, NULL, 0);
    put(name);
    put_value("count", count(object));
    CTX(SHADER_TAKE, get)(context, &got, classes, &many);
    put_value("same", got == object);
    put_value("many", many);
    put_value("class", (DWORD)classes[0]);
    put_value("release", SLOT(COUNT, got, RELEASE)(got));
    CTX(SHADER_TAKE, get)(context, &got, NULL, NULL);
    put_value("release", SLOT(COUNT, got, RELEASE)(got));
    put_value("last", SLOT(COUNT, object, RELEASE)(object));
    CTX(SHADER_TAKE, get)(context, &got, NULL, NULL);
    put_value("kept", got == object);
    CTX(SHADER_CALL, set)(context, NULL, NULL, 0);
    put_value("unbound", count(object));
    CTX(SHADER_TAKE, get)(context, &object, NULL, NULL);
    put_value("null", object == NULL);
    SLOT(COUNT, got, RELEASE)(got);
    done();
}

static void binding(void) {
    void *made, *got = (void *)0x11;
    good();
    made = shader("bound.vertex", DEVICE3_CREATE_VERTEX_SHADER, VERTEX, sizeof VERTEX);
    queries("vertex", made);
    bind("vertex", CONTEXT2_VS_SET_SHADER, CONTEXT2_VS_GET_SHADER, made);
    made = shader("bound.pixel", DEVICE3_CREATE_PIXEL_SHADER, PIXEL, sizeof PIXEL);
    queries("pixel", made);
    bind("pixel", CONTEXT2_PS_SET_SHADER, CONTEXT2_PS_GET_SHADER, made);
    made = layout("bound", elements, 3, VERTEX, sizeof VERTEX);
    queries("layout", made);
    CTX(ONE_CALL, CONTEXT2_IA_SET_INPUT_LAYOUT)(context, made);
    CTX(ONE_TAKE, CONTEXT2_IA_GET_INPUT_LAYOUT)(context, &got);
    put("layout");
    put_value("same", got == made);
    put_value("release", SLOT(COUNT, got, RELEASE)(got));
    put_value("last", SLOT(COUNT, made, RELEASE)(made));
    CTX(PLAIN_CALL, CONTEXT2_CLEAR_STATE)(context);
    CTX(ONE_TAKE, CONTEXT2_IA_GET_INPUT_LAYOUT)(context, &got);
    put_value("cleared", got == NULL);
    done();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11shader: start\r\n");
    open_device();
    device_before = count(device);
    SetLastError(1234u);
    shaders();
    line("error.shaders", GetLastError());
    layouts();
    line("error.layouts", GetLastError());
    binding();
    line("error.binding", GetLastError());
    put("d3d11shader: end\r\n");
    ExitProcess(42);
}
