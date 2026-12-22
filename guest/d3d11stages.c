/*
 * Direct3D 11 の形・外殻・領域・計算の段のシェーダ (cs_5_0・hs_5_0・ds_5_0 と gs_4_0)。
 *
 * - 段の違う関数へ渡したときの答えと、作った物の QueryInterface。
 * - 段の口へ結び付けて取り出す答えと参照の数、ClearState の後。
 */
#include "d3d11.h"

/* [maxvertexcount(1)] void main(point float4 p[1] : SV_Position, inout PointStream<O> s) {} */
static const DWORD GEOMETRY[] = {
    0x43425844, 0x2efecabe, 0xc1964a72, 0xb3c0710a, 0xbcc380e4, 0x00000001, 0x000000a4, 0x00000003, 0x0000002c, 0x00000060, 0x00000070, 0x4e475349,
    0x0000002c, 0x00000001, 0x00000008, 0x00000020, 0x00000000, 0x00000001, 0x00000003, 0x00000000, 0x0000000f, 0x505f5653, 0x7469736f, 0x006e6f69,
    0x4e47534f, 0x00000008, 0x00000000, 0x00000008, 0x52444853, 0x0000002c, 0x00020040, 0x0000000b, 0x05000061, 0x002010f2, 0x00000001, 0x00000000,
    0x00000001, 0x0100085d, 0x0200005e, 0x00000001, 0x0100003e,
};

/* 3 点の面を、どの辺も 1 に分ける外殻シェーダ。 */
static const DWORD HULL[] = {
    0x43425844, 0x0e9a8861, 0x39351e76, 0x0e10883f, 0x6054b5a1, 0x00000001, 0x0000020c, 0x00000004, 0x00000030, 0x00000064, 0x00000098, 0x0000012c,
    0x4e475349, 0x0000002c, 0x00000001, 0x00000008, 0x00000020, 0x00000000, 0x00000001, 0x00000003, 0x00000000, 0x00000f0f, 0x505f5653, 0x7469736f,
    0x006e6f69, 0x4e47534f, 0x0000002c, 0x00000001, 0x00000008, 0x00000020, 0x00000000, 0x00000001, 0x00000003, 0x00000000, 0x0000000f, 0x505f5653,
    0x7469736f, 0x006e6f69, 0x47534350, 0x0000008c, 0x00000004, 0x00000008, 0x00000068, 0x00000000, 0x0000000d, 0x00000003, 0x00000000, 0x00000e01,
    0x00000068, 0x00000001, 0x0000000d, 0x00000003, 0x00000001, 0x00000e01, 0x00000068, 0x00000002, 0x0000000d, 0x00000003, 0x00000002, 0x00000e01,
    0x00000076, 0x00000000, 0x0000000e, 0x00000003, 0x00000003, 0x00000e01, 0x545f5653, 0x46737365, 0x6f746361, 0x56530072, 0x736e495f, 0x54656469,
    0x46737365, 0x6f746361, 0xabab0072, 0x58454853, 0x000000d8, 0x00030050, 0x00000036, 0x01000071, 0x01001893, 0x01001894, 0x01001095, 0x01000896,
    0x01001897, 0x0100086a, 0x01000073, 0x02000099, 0x00000003, 0x0200005f, 0x00017000, 0x04000067, 0x00102012, 0x00000000, 0x00000011, 0x04000067,
    0x00102012, 0x00000001, 0x00000012, 0x04000067, 0x00102012, 0x00000002, 0x00000013, 0x02000068, 0x00000001, 0x0400005b, 0x00102012, 0x00000000,
    0x00000003, 0x04000036, 0x00100012, 0x00000000, 0x0001700a, 0x06000036, 0x00902012, 0x0010000a, 0x00000000, 0x00004001, 0x3f800000, 0x0100003e,
    0x01000073, 0x04000067, 0x00102012, 0x00000003, 0x00000014, 0x05000036, 0x00102012, 0x00000003, 0x00004001, 0x3f800000, 0x0100003e,
};

/* 面の初めの点を返す領域シェーダ。 */
static const DWORD DOMAIN[] = {
    0x43425844, 0x744bee14, 0xe67ec9a7, 0xbd48a4b6, 0x813e12fe, 0x00000001, 0x00000184, 0x00000004, 0x00000030, 0x00000064, 0x000000f8, 0x0000012c,
    0x4e475349, 0x0000002c, 0x00000001, 0x00000008, 0x00000020, 0x00000000, 0x00000001, 0x00000003, 0x00000000, 0x00000f0f, 0x505f5653, 0x7469736f,
    0x006e6f69, 0x47534350, 0x0000008c, 0x00000004, 0x00000008, 0x00000068, 0x00000000, 0x0000000d, 0x00000003, 0x00000000, 0x00000001, 0x00000068,
    0x00000001, 0x0000000d, 0x00000003, 0x00000001, 0x00000001, 0x00000068, 0x00000002, 0x0000000d, 0x00000003, 0x00000002, 0x00000001, 0x00000076,
    0x00000000, 0x0000000e, 0x00000003, 0x00000003, 0x00000001, 0x545f5653, 0x46737365, 0x6f746361, 0x56530072, 0x736e495f, 0x54656469, 0x46737365,
    0x6f746361, 0xabab0072, 0x4e47534f, 0x0000002c, 0x00000001, 0x00000008, 0x00000020, 0x00000000, 0x00000001, 0x00000003, 0x00000000, 0x0000000f,
    0x505f5653, 0x7469736f, 0x006e6f69, 0x58454853, 0x00000050, 0x00040050, 0x00000014, 0x01001893, 0x01001095, 0x0100086a, 0x0400005f, 0x002190f2,
    0x00000003, 0x00000000, 0x04000067, 0x001020f2, 0x00000000, 0x00000001, 0x06000036, 0x001020f2, 0x00000000, 0x00219e46, 0x00000000, 0x00000000,
    0x0100003e,
};

/* [numthreads(1, 1, 1)] void main() {} */
static const DWORD COMPUTE[] = {
    0x43425844, 0x1acc3ad0, 0x71c7b057, 0xc72c4306, 0xf432cb57, 0x00000001, 0x00000074, 0x00000003, 0x0000002c, 0x0000003c, 0x0000004c, 0x4e475349,
    0x00000008, 0x00000000, 0x00000008, 0x4e47534f, 0x00000008, 0x00000000, 0x00000008, 0x58454853, 0x00000020, 0x00050050, 0x00000008, 0x0100086a,
    0x0400009b, 0x00000001, 0x00000001, 0x00000001, 0x0100003e,
};

typedef DWORD(WINAPI *MAKE_SHADER)(void *device, const void *code, DWORD size, void *linkage, void **out);
typedef void(WINAPI *SHADER_CALL)(void *context, void *shader, void **classes, DWORD many);
typedef void(WINAPI *SHADER_TAKE)(void *context, void **shader, void **classes, DWORD *many);
typedef void(WINAPI *PLAIN_CALL)(void *context);

#define CTX(type, slot) SLOT(type, context, slot)

static const struct {
    const char *name;
    DWORD make, set, get, size;
    const DWORD *code;
} STAGES[] = {
    {"vertex", DEVICE3_CREATE_VERTEX_SHADER, CONTEXT2_VS_SET_SHADER, CONTEXT2_VS_GET_SHADER, 0, NULL},
    {"pixel", DEVICE3_CREATE_PIXEL_SHADER, CONTEXT2_PS_SET_SHADER, CONTEXT2_PS_GET_SHADER, 0, NULL},
    {"geometry", DEVICE3_CREATE_GEOMETRY_SHADER, CONTEXT2_GS_SET_SHADER, CONTEXT2_GS_GET_SHADER, sizeof GEOMETRY, GEOMETRY},
    {"hull", DEVICE3_CREATE_HULL_SHADER, CONTEXT2_HS_SET_SHADER, CONTEXT2_HS_GET_SHADER, sizeof HULL, HULL},
    {"domain", DEVICE3_CREATE_DOMAIN_SHADER, CONTEXT2_DS_SET_SHADER, CONTEXT2_DS_GET_SHADER, sizeof DOMAIN, DOMAIN},
    {"compute", DEVICE3_CREATE_COMPUTE_SHADER, CONTEXT2_CS_SET_SHADER, CONTEXT2_CS_GET_SHADER, sizeof COMPUTE, COMPUTE},
};
enum { STAGE_COUNT = sizeof STAGES / sizeof STAGES[0] };

static const struct {
    const char *name;
    IID iid;
} NAMES[] = {
    {"unknown", {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}}},
    {"child", {0x1841e5c8, 0x16b0, 0x489b, {0xbc, 0xc8, 0x44, 0xcf, 0xb0, 0xd5, 0xde, 0xae}}},
    {"vertex", {0x3b301d64, 0xd678, 0x4289, {0x88, 0x97, 0x22, 0xf8, 0x92, 0x8b, 0x72, 0xf3}}},
    {"pixel", {0xea82e40d, 0x51dc, 0x4f33, {0x93, 0xd4, 0xdb, 0x7c, 0x91, 0x25, 0xae, 0x8c}}},
    {"geometry", {0x38325b96, 0xeffb, 0x4022, {0xba, 0x02, 0x2e, 0x79, 0x5b, 0x70, 0x27, 0x5c}}},
    {"hull", {0x8e5c6061, 0x628a, 0x4c8e, {0x82, 0x64, 0xbb, 0xe4, 0x5c, 0xb3, 0xd5, 0xdd}}},
    {"domain", {0xf582c508, 0x0f36, 0x490c, {0x99, 0x77, 0x31, 0xee, 0xce, 0x26, 0x8c, 0xfa}}},
    {"compute", {0x4f5b196e, 0xc2bd, 0x495e, {0xbd, 0x01, 0x1f, 0xde, 0xd3, 0x8e, 0x49, 0x69}}},
    {"geometry10", {0x6316be88, 0x54cd, 0x4040, {0xab, 0x44, 0x20, 0x46, 0x1b, 0xc8, 0x1f, 0x68}}},
    {"vertex10", {0x9b7e4c0a, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}}},
    {"child10", {0x9b7e4c00, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}}},
    {"multithread", {0x9b7e4e00, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}}},
};

/* どの段の関数が、どの段のコードを受けるか。 */
static void making(void) {
    DWORD i, k;
    for (i = 2; i < STAGE_COUNT; i++) {
        put("make.");
        put(STAGES[i].name);
        for (k = 0; k < STAGE_COUNT; k++) {
            void *made = (void *)0x11;
            DWORD answer = SLOT(MAKE_SHADER, device, STAGES[k].make)(device, STAGES[i].code, STAGES[i].size, NULL, &made);
            put_value(STAGES[k].name, answer);
            if (answer == 0) {
                SLOT(COUNT, made, RELEASE)(made);
            } else if (made != NULL) {
                put(" kept");
            }
        }
        put_value("only", SLOT(MAKE_SHADER, device, STAGES[i].make)(device, STAGES[i].code, STAGES[i].size, NULL, NULL));
        done();
    }
}

static void queries(const char *name, void *object) {
    DWORD i;
    put("query.");
    put(name);
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        void *got = (void *)0x11;
        DWORD answer = SLOT(QUERY, object, QUERY_INTERFACE)(object, &NAMES[i].iid, &got);
        if (answer == 0) {
            put(" ");
            put(NAMES[i].name);
            put(got == object ? "=" : "~");
            SLOT(COUNT, got, RELEASE)(got);
        } else if (answer != 0x80004002 || got != NULL) {
            put_value(NAMES[i].name, answer);
        }
    }
    done();
}

/* 結び付けて取り出し、ClearState で外す。 */
static void bind(DWORD stage) {
    void *made = NULL, *got = (void *)0x11, *classes[1] = {(void *)0x22}, *owner = NULL;
    DWORD many = 1;
    SLOT(MAKE_SHADER, device, STAGES[stage].make)(device, STAGES[stage].code, STAGES[stage].size, NULL, &made);
    queries(STAGES[stage].name, made);
    put("bind.");
    put(STAGES[stage].name);
    SLOT(TAKE, made, CHILD_DEVICE)(made, &owner);
    put_value("owner", owner == device);
    SLOT(COUNT, owner, RELEASE)(owner);
    CTX(SHADER_TAKE, STAGES[stage].get)(context, &got, NULL, NULL);
    put_value("none", got == NULL);
    CTX(SHADER_CALL, STAGES[stage].set)(context, made, NULL, 0);
    put_value("count", count(made));
    CTX(SHADER_TAKE, STAGES[stage].get)(context, &got, classes, &many);
    put_value("same", got == made);
    put_value("many", many);
    put_value("class", (DWORD)classes[0]);
    put_value("release", SLOT(COUNT, got, RELEASE)(got));
    put_value("last", SLOT(COUNT, made, RELEASE)(made));
    CTX(SHADER_TAKE, STAGES[stage].get)(context, &got, NULL, NULL);
    put_value("kept", got == made);
    CTX(SHADER_CALL, STAGES[stage].set)(context, NULL, NULL, 0);
    put_value("unbound", count(got));
    CTX(SHADER_TAKE, STAGES[stage].get)(context, &owner, NULL, NULL);
    put_value("null", owner == NULL);
    CTX(SHADER_CALL, STAGES[stage].set)(context, got, NULL, 0);
    put_value("again", SLOT(COUNT, got, RELEASE)(got));
    CTX(PLAIN_CALL, CONTEXT2_CLEAR_STATE)(context);
    CTX(SHADER_TAKE, STAGES[stage].get)(context, &got, NULL, NULL);
    put_value("cleared", got == NULL);
    put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
    done();
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11stages: start\r\n");
    open_device();
    making();
    for (i = 2; i < STAGE_COUNT; i++) {
        bind(i);
    }
    put_value("context.release", SLOT(COUNT, context, RELEASE)(context));
    put_value("device.release", SLOT(COUNT, device, RELEASE)(device));
    put("\r\nd3d11stages: end\r\n");
    ExitProcess(42);
}
