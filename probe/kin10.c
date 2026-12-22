#include "d3d11.h"
static const struct { const char *name; IID iid; } N[] = {
#define F(n, a) {n, {a, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}}}
 F("child",0x9b7e4c00),F("resource",0x9b7e4c01),F("buffer",0x9b7e4c02),F("tex1",0x9b7e4c03),F("tex2",0x9b7e4c04),F("tex3",0x9b7e4c05),F("c06",0x9b7e4c06),F("srv",0x9b7e4c07),F("rtv",0x9b7e4c08),F("dsv",0x9b7e4c09),F("vs",0x9b7e4c0a),F("layout",0x9b7e4c0b),F("sampler",0x9b7e4c0c),F("async",0x9b7e4c0d),F("query",0x9b7e4c0e),F("device",0x9b7e4c0f),F("predicate",0x9b7e4c10),F("counter",0x9b7e4c11),F("srv1",0x9b7e4c87),F("device1",0x9b7e4c8f),F("multithread",0x9b7e4e00),
 {"dss",{0x2b4b1cc8,0xa4ad,0x41f8,{0x83,0x22,0xca,0x86,0xfc,0x3e,0xc6,0x75}}},{"blend",{0xedad8d19,0x8a35,0x4d6d,{0x85,0x66,0x2e,0xa2,0x76,0xcd,0xe1,0x61}}},{"blend1",{0xedad8d99,0x8a35,0x4d6d,{0x85,0x66,0x2e,0xa2,0x76,0xcd,0xe1,0x61}}},{"raster",{0xa2a07292,0x89af,0x4345,{0xbe,0x2e,0xc5,0x3d,0x9f,0xbb,0x6e,0x9f}}},{"view",{0xc902b03f,0x60a7,0x49ba,{0x99,0x36,0x2a,0x3a,0xb3,0x7a,0x7e,0x33}}},{"ps",{0x4968b601,0x9d00,0x4cde,{0x83,0x46,0x8e,0x7f,0x67,0x58,0x19,0xb6}}},{"gs",{0x6316be88,0x54cd,0x4040,{0xab,0x44,0x20,0x46,0x1b,0xc8,0x1f,0x68}}},
};
static void show(const char *who, void *o) {
    static void *g[40]; DWORD i, k; for (i = 0; i < 40; i++) { ((void *volatile *)g)[i] = NULL; }
    put(who);
    if (o == NULL) { put(" none\r\n"); return; }
    for (i = 0; i < sizeof N / sizeof N[0]; i++) {
        if (SLOT(QUERY, o, QUERY_INTERFACE)(o, &N[i].iid, &g[i]) == 0) {
            put(" "); put(N[i].name); put(g[i] == o ? "=" : "~");
            for (k = 0; k < i; k++) if (g[k] == g[i]) { put(N[k].name); break; }
            SLOT(COUNT, g[i], RELEASE)(g[i]);
        }
    }
    put("\r\n");
}
void entry(void) {
    static const DWORD T2[11] = {16,16,1,1,28,1,0,0,BIND_SRV|BIND_RTV|BIND_UAV,0,0}, D2[11] = {16,16,1,1,40,1,0,0,BIND_DSV,0,0}, T3[9] = {8,8,8,1,28,0,BIND_SRV,0,0}, T1[8] = {16,1,1,28,0,BIND_SRV,0,0}, B[6] = {64,0,BIND_VB,0,0,0};
    static const DWORD S[13] = {0x15,3,3,3,0,1,1,0,0,0,0,0,0x7F7FFFFF}, Q[2] = {0,0}, P[2] = {5,0}, RS[10] = {3,3}, DS[14] = {0,0,1,0,0,1,1,1,1,1,1,1,1,1};
    static DWORD BL[66]; DWORD i; void *a = NULL, *d = NULL, *v = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE); open_device();
    show("device", device); show("context", context);
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, T2, NULL, &a); show("tex2", a);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, a, NULL, &v); show("srv", v); v = NULL;
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, a, NULL, &v); show("rtv", v); v = NULL;
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW)(device, a, NULL, &v); show("uav", v); v = NULL;
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, D2, NULL, &d);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_DEPTH_STENCIL_VIEW)(device, d, NULL, &v); show("dsv", v); v = NULL;
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_3D)(device, T3, NULL, &v); show("tex3", v); v = NULL;
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_1D)(device, T1, NULL, &v); show("tex1", v); v = NULL;
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, B, NULL, &v); show("buffer", v); v = NULL;
    SLOT(MAKE, device, DEVICE3_CREATE_SAMPLER_STATE)(device, S, &v); show("sampler", v); v = NULL;
    SLOT(MAKE, device, DEVICE3_CREATE_QUERY)(device, Q, &v); show("query", v); v = NULL;
    SLOT(MAKE, device, DEVICE3_CREATE_PREDICATE)(device, P, &v); show("predicate", v); v = NULL;
    SLOT(MAKE, device, DEVICE3_CREATE_RASTERIZER_STATE)(device, RS, &v); show("raster", v); v = NULL;
    SLOT(MAKE, device, DEVICE3_CREATE_DEPTH_STENCIL_STATE)(device, DS, &v); show("dss", v); v = NULL;
    for (i = 0; i < 8; i++) { BL[2+i*8+1]=2; BL[2+i*8+2]=1; BL[2+i*8+3]=1; BL[2+i*8+4]=2; BL[2+i*8+5]=1; BL[2+i*8+6]=1; BL[2+i*8+7]=15; }
    SLOT(MAKE, device, DEVICE3_CREATE_BLEND_STATE)(device, BL, &v); show("blend", v); v = NULL;
    ExitProcess(42);
}
