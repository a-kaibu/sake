/*
 * シェーダーの入れ物 (DXBC) から区画を剥がす D3DStripShader と、区画を置く D3DSetBlobPart を、d3dcompiler_47.dll で
 * 確かめる。
 */
#include "d3dcompiler.h"

static const char ALL[] = "RDEF ISGN ISG1 OSGN OSG5 PCSG SHDR SHEX STAT SFI0 SDBG SPDB Aon9 XNAP PRIV RTS0 ILDN ILDB SMID SDTL PERF CRPT RPLY PRIV2";
static const DWORD PARTS[] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 0x7fff, 0x8000, 0x8001, 0x8002, 0x8003, 0x8004, 0xffffffffu};
#define PART_COUNT (sizeof PARTS / sizeof PARTS[0])

static const char *const HOLDERS[] = {"", "ISGN SHDR", "ISGN PRIV SHDR", "ISGN PRIV1 SHDR PRIV", "PRIV ILDN PRIV2 ILDN3 ISGN"};
static const DWORD LENGTHS[] = {0, 1, 3, 4, 5, 23, 24, 25, 100};

void entry(void) {
    static unsigned char content[128];
    DWORD i, k, size;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    size = build(ALL);
    for (i = 0; i < 64; i++) {
        field("strip ", i);
        about(STRIP, box, size, 0, i);
        call("");
    }
    size = build("ISGN1 PRIV7 SHDR3 STAT2 OSGN5");
    for (i = 0; i < 32; i++) {
        field("strip bit ", i);
        about(STRIP, box, size, 0, 1u << i);
        call("");
    }
    size = build("PRIV SDBG");
    about(STRIP, box, size, 0, 0xffffffffu);
    call("strip all");
    size = build("");
    about(STRIP, box, size, 0, 0);
    call("strip empty");
    for (i = 0; i < sizeof content; i++) {
        content[i] = (unsigned char)(0x61 + i);
    }
    for (k = 0; k < sizeof HOLDERS / sizeof HOLDERS[0]; k++) {
        size = build(HOLDERS[k]);
        for (i = 0; i < sizeof LENGTHS / sizeof LENGTHS[0]; i++) {
            DWORD part;
            for (part = 10; part <= 12; part += 2) {
                text("set <");
                text(HOLDERS[k]);
                field("> part ", part);
                field(" length ", LENGTHS[i]);
                about(SET, box, size, part, 0);
                now.content = content;
                now.content_size = LENGTHS[i];
                call("");
            }
        }
    }
    size = build("ISGN SHDR");
    for (i = 0; i < PART_COUNT; i++) {
        field("set part ", PARTS[i]);
        about(SET, box, size, PARTS[i], 0);
        call("");
    }
    for (i = 0; i < 32; i++) {
        field("set flag ", i);
        about(SET, box, size, 10, 1u << i);
        call("");
    }
    ExitProcess(42);
}
