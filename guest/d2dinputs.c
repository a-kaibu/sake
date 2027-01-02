/*
 * ID2D1Effect の入力の方法: GetInputCount、GetInput、SetInput、SetInputCount。エフェクトごとの入力の数と、参照の数。
 */
#include "d2ddevice.h"
#include "d2dpaint.h"

static const struct {
    const char *name;
    DWORD id[4];
} kinds[] = {
    {"flood", {0x61C23C20u, 0x4D8EAE69u, 0x0750CF94u, 0xF238F68Du}},
    {"color_matrix", {0x921F03D6u, 0x47DF641Cu, 0xBBB42D85u, 0x11AE5361u}},
    {"composite", {0x48FC9F51u, 0x48F1F6ACu, 0x283B588Bu, 0x6DF746ACu}},
    {"crop", {0xE23F7110u, 0x43240E9Au, 0x2C6A47AFu, 0x5BF3460Cu}},
    {"affine", {0x6AA97485u, 0x4CFC6354u, 0xA7E48C90u, 0x6CC9624Fu}},
    {"arithmetic", {0xFC151437u, 0x4784049Au, 0xC4F14AA2u, 0x8709F2DAu}},
    {"saturation", {0x5CB2D9CFu, 0x459F327Du, 0xC040CEA0u, 0xF76B08B2u}},
    {"opacity", {0x811D79A4u, 0x4454DE28u, 0x46C69480u, 0x4CBDF885u}},
    {"invert", {0xE0C3784Du, 0x4E84CB39u, 0x726BFDB6u, 0x630281F0u}},
    {"grayscale", {0x36DDE0EBu, 0x42E03725u, 0xFB526D83u, 0x44E6AE20u}},
    {"hue", {0x0F4458ECu, 0x491B4B32u, 0x73BD859Eu, 0xB63E4DF4u}},
    {"blend", {0x81C5B77Bu, 0x4CDD13F8u, 0x90C820ADu, 0x5DC67A54u}},
    {"linear", {0xAD47C8FDu, 0x4ACC63EFu, 0x9767519Bu, 0x066C039Cu}},
    {"gamma", {0x409444C4u, 0x41A0C419u, 0xD08CC1B0u, 0x428EA1C0u}},
    {"discrete", {0x90866FCDu, 0x454B488Eu, 0x04E506AFu, 0x6CC3661Bu}},
    {"premultiply", {0x06EAB419u, 0x4018DEEDu, 0x1D3ED280u, 0xB2DE1A47u}},
    {"unpremultiply", {0xFB9AC489u, 0x41EDAD8Du, 0x63BB9999u, 0xF710D147u}},
    {"tile", {0xB0784138u, 0x4BC53B76u, 0xA20F3BB1u, 0x9F6502ADu}},
    {"border", {0x2A2D49C0u, 0x43C74ACFu, 0x4A7C6A8Cu, 0x274D8727u}},
    {"morphology", {0xEAE6C40Du, 0x4C2D626Au, 0x1039CBBFu, 0x02E2AB01u}},
    {"convolve", {0x407F8C08u, 0x43315533u, 0xCC2341A3u, 0x3E847738u}},
    {"scale", {0x9DAF9369u, 0x4D0E3846u, 0x600C4EA4u, 0xD7A53479u}},
    {"atlas", {0x913E2BE4u, 0x4FE2FDCFu, 0x5424F0A5u, 0x08F44FF1u}},
    {"turbulence", {0xCF2BB6AEu, 0x4AD7889Au, 0xFDA229BAu, 0xC99F2C73u}},
};

static const DWORD wanted[6] = {1, 2, 3, 0, 5, 101};

static void *context, *first, *second;

static void *made_effect(const DWORD *id) {
    void *made = NULL;
    SLOT(CALL2, context, CONTEXT_CREATE_EFFECT)(context, (DWORD)id, (DWORD)&made);
    return made;
}

static void input(const char *name, void *effect, DWORD index) {
    void *got = UNTOUCHED;
    SLOT(CALL2, effect, EFFECT_GET_INPUT)(effect, index, (DWORD)&got);
    put(name);
    put(" ");
    put_hex(got == first ? 1u : got == second ? 2u : (DWORD)got);
    if (got != NULL && got != UNTOUCHED) {
        put(" refs=");
        put_hex(SLOT(CALL0, got, D3D9_RELEASE)(got));
    }
    put("\r\n");
}

static void counted(const char *name, void *effect) {
    line(name, SLOT(CALL0, effect, EFFECT_GET_INPUT_COUNT)(effect));
}

/* `many` が偽なら、数は今の数か 0 だけを渡す (Composite の他の数は測った値を docs に置く)。 */
static void inputs(const char *name, const DWORD *id, DWORD many) {
    void *effect = made_effect(id);
    DWORD i;
    put(name);
    put("\r\n");
    counted("  count", effect);
    input("  new.0", effect, 0);
    input("  new.1", effect, 1);
    input("  new.far", effect, 9);
    for (i = 0; i < sizeof wanted / sizeof wanted[0]; i++) {
        if (!many && wanted[i] != 2 && wanted[i] != 0) {
            continue;
        }
        put("  set ");
        put_hex(wanted[i]);
        line("", SLOT(CALL1, effect, EFFECT_SET_INPUT_COUNT)(effect, wanted[i]));
        counted("  now", effect);
    }
    line("  release", SLOT(CALL0, effect, EFFECT_RELEASE)(effect));
}

static void held(const char *name, const DWORD *id) {
    void *effect = made_effect(id);
    put(name);
    put("\r\n");
    SLOT(CALL3, effect, EFFECT_SET_INPUT)(effect, 0, (DWORD)first, 1);
    SLOT(CALL3, effect, EFFECT_SET_INPUT)(effect, 1, (DWORD)second, 1);
    SLOT(CALL3, effect, EFFECT_SET_INPUT)(effect, 7, (DWORD)second, 1);
    line("  first.refs", references(first));
    line("  second.refs", references(second));
    input("  0", effect, 0);
    input("  1", effect, 1);
    input("  7", effect, 7);
    SLOT(CALL3, effect, EFFECT_SET_INPUT)(effect, 0, 0, 1);
    input("  cleared.0", effect, 0);
    line("  first.refs", references(first));
    line("  release", SLOT(CALL0, effect, EFFECT_RELEASE)(effect));
    line("  second.refs", references(second));
}

void entry(void) {
    static const DWORD properties[4] = {BGRA, PREMULTIPLIED, 0, 0};
    static const DWORD pixels[4] = {0xFF000000u, 0xFFFFFFFFu, 0xFFFF0000u, 0xFF00FF00u};
    void *device;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dinputs");
    device = device_new();
    context = context_new(device, 0);
    SLOT(CALL6, context, TARGET_CREATE_BITMAP)(context, 2, 2, (DWORD)pixels, 8, (DWORD)properties, (DWORD)&first);
    SLOT(CALL6, context, TARGET_CREATE_BITMAP)(context, 2, 2, (DWORD)pixels, 8, (DWORD)properties, (DWORD)&second);
    for (i = 0; i < sizeof kinds / sizeof kinds[0]; i++) {
        inputs(kinds[i].name, kinds[i].id, i != 2);
    }
    held("held.composite", kinds[2].id);
    held("held.crop", kinds[3].id);
    SLOT(CALL0, second, D3D9_RELEASE)(second);
    SLOT(CALL0, first, D3D9_RELEASE)(first);
    SLOT(CALL0, context, TARGET_RELEASE)(context);
    SLOT(CALL0, device, D3D9_RELEASE)(device);
    measure_end("d2dinputs");
    ExitProcess(42);
}
