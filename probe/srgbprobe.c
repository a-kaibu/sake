#include "d3d11.h"
IMPORT DWORD WINAPI D3DCompile(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD effect, void **code, void **errors);
#define CTX(type, slot) SLOT(type, context, slot)
typedef const void *(WINAPI *PTR)(void *self);
typedef DWORD(WINAPI *MAKE_SHADER)(void *self, const void *code, DWORD size, void *linkage, void **out);
typedef void(WINAPI *SET_SHADER)(void *self, void *shader, void *classes, DWORD many);
typedef void(WINAPI *SET_RES)(void *self, DWORD first, DWORD many, void **views);
typedef void(WINAPI *SET_ONE)(void *self, DWORD value);
typedef void(WINAPI *SET_VIEW)(void *self, DWORD many, const DWORD *view);
typedef void(WINAPI *SET_RTV)(void *self, DWORD many, void **views, void *depth);
typedef void(WINAPI *DRAW)(void *self, DWORD many, DWORD first);
typedef void(WINAPI *COPY_ALL)(void *context, void *to, void *from);
typedef DWORD(WINAPI *MAP)(void *context, void *resource, DWORD sub, DWORD kind, DWORD flags, void *out);
typedef void(WINAPI *UNMAP)(void *context, void *resource, DWORD sub);
typedef void(WINAPI *UPDATE)(void *context, void *to, DWORD sub, const DWORD *box, const void *data, DWORD row, DWORD slice);
static const char VS[] = "float4 main(uint i : SV_VertexID) : SV_Position { return float4(i == 1 ? 3 : -1, i == 2 ? 3 : -1, 0, 1); }";
static const char PS[] = "Texture2D<float4> t : register(t0); float4 main(float4 p : SV_Position) : SV_Target { return t.Load(int3(p.xy, 0)); }";
static void *shader(const char *source, DWORD size, const char *target, DWORD slot) {
    void *code = NULL, *errors = NULL, *made = NULL;
    D3DCompile(source, size, NULL, NULL, NULL, "main", target, 0, 0, &code, &errors);
    SLOT(MAKE_SHADER, device, slot)(device, SLOT(PTR, code, 3)(code), (DWORD)SLOT(PTR, code, 4)(code), NULL, &made);
    return made;
}
static void *plane(DWORD format, DWORD usage, DWORD bind, DWORD cpu) {
    DWORD desc[11] = {256, 1, 1, 1, 0, 1, 0, 0, 0, 0, 0};
    void *made = NULL;
    desc[4] = format; desc[7] = usage; desc[8] = bind; desc[9] = cpu;
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, desc, NULL, &made);
    return made;
}
static void draw(void *srv, void *rtv) {
    static const DWORD PORT[6] = {0, 0, 0x43800000, 0x3F800000, 0, 0x3F800000};
    void *none = NULL;
    CTX(SET_RES, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &none);
    CTX(SET_RTV, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &rtv, NULL);
    CTX(SET_RES, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &srv);
    CTX(SET_VIEW, CONTEXT2_RS_SET_VIEWPORTS)(context, 1, PORT);
    CTX(SET_ONE, CONTEXT2_IA_SET_PRIMITIVE_TOPOLOGY)(context, 4);
    CTX(DRAW, CONTEXT2_DRAW)(context, 3, 0);
}
static const DWORD *map(void *staging) {
    DWORD got[3] = {0, 0, 0};
    CTX(MAP, CONTEXT2_MAP)(context, staging, 0, 1, 0, got);
    return (const DWORD *)got[0];
}
void entry(void) {
    static DWORD codes[256], low[256], high[256], texels[1024];
    void *code, *codeview = NULL, *wide, *widetarget = NULL, *wideback, *src, *srcview = NULL, *back, *codetarget = NULL;
    DWORD i, turn, kind;
    const DWORD *seen;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("srgbprobe: start\r\n");
    open_device();
    code = plane(0x1D, 0, BIND_SRV | BIND_RTV, 0);
    wide = plane(2, 0, BIND_RTV, 0);
    wideback = plane(2, 3, 0, CPU_READ);
    src = plane(2, 0, BIND_SRV, 0);
    back = plane(0x1D, 3, 0, CPU_READ);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, code, NULL, &codeview);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, src, NULL, &srcview);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, wide, NULL, &widetarget);
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, code, NULL, &codetarget);
    CTX(SET_SHADER, CONTEXT2_VS_SET_SHADER)(context, shader(VS, sizeof VS - 1, "vs_4_0", DEVICE3_CREATE_VERTEX_SHADER), NULL, 0);
    CTX(SET_SHADER, CONTEXT2_PS_SET_SHADER)(context, shader(PS, sizeof PS - 1, "ps_4_0", DEVICE3_CREATE_PIXEL_SHADER), NULL, 0);
    for (i = 0; i < 256; i++) codes[i] = i * 0x01010101;
    CTX(UPDATE, CONTEXT2_UPDATE_SUBRESOURCE)(context, code, 0, NULL, codes, 1024, 0);
    draw(codeview, widetarget);
    CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, wideback, wide);
    seen = map(wideback);
    for (kind = 0; kind < 4; kind += 3) {
        put_value("decode", kind);
        for (i = 0; i < 256; i++) put_words(seen + 4 * i + kind, 1);
        done();
    }
    CTX(UNMAP, CONTEXT2_UNMAP)(context, wideback, 0);
    for (kind = 0; kind < 4; kind += 3) {
        for (i = 0; i < 256; i++) { low[i] = 0; high[i] = 0x3F800000; }
        for (turn = 0; turn < 31; turn++) {
            for (i = 0; i < 256; i++) {
                DWORD mid = low[i] + (high[i] - low[i]) / 2, k;
                for (k = 0; k < 4; k++) texels[4 * i + k] = mid;
            }
            CTX(UPDATE, CONTEXT2_UPDATE_SUBRESOURCE)(context, src, 0, NULL, texels, 4096, 0);
            draw(srcview, codetarget);
            CTX(COPY_ALL, CONTEXT2_COPY_RESOURCE)(context, back, code);
            seen = map(back);
            for (i = 1; i < 256; i++) {
                DWORD mid = low[i] + (high[i] - low[i]) / 2, found = seen[i] >> (8 * kind) & 255;
                if (found >= i) high[i] = mid; else low[i] = mid;
            }
            CTX(UNMAP, CONTEXT2_UNMAP)(context, back, 0);
        }
        put_value("encode", kind);
        for (i = 1; i < 256; i++) put_words(high + i, 1);
        done();
    }
    put_value("removed", SLOT(COUNT, device, DEVICE3_GET_DEVICE_REMOVED_REASON)(device));
    ExitProcess(42);
}
