/*
 * 画素の段で読むバッファ (型のある・構造の・生の) と、その大きさの問い (bufinfo)。装置は「Microsoft Basic Render Driver」。
*/
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);

static const char SOURCE[] =
    "struct PAIR { float2 first; uint second; };\n"
    "Buffer<float4> t : register(t0); Buffer<uint4> u : register(t1); StructuredBuffer<PAIR> r : register(t2); ByteAddressBuffer b : register(t3); Buffer<int4> s : register(t4);\n"
    "struct IN { float4 p : SV_Position; float4 a : TEXCOORD0; };\n"
    "int at(IN i) { return int(i.p.x) + int(i.p.y) * 8 - 3; }\n"
    "float4 typed_(IN i) : SV_Target { return t.Load(at(i)); }\n"
    "float4 swizzled_(IN i) : SV_Target { return t[at(i)].wzyx; }\n"
    "float4 whole_(IN i) : SV_Target { return asfloat(u.Load(at(i))); }\n"
    "float4 signed_(IN i) : SV_Target { return asfloat(s.Load(at(i))); }\n"
    "float4 pair_(IN i) : SV_Target { PAIR p = r[at(i)]; return asfloat(uint4(asuint(p.first), p.second, asuint(p.first.y))); }\n"
    "float4 raw_(IN i) : SV_Target { return asfloat(b.Load4(at(i) * 4)); }\n"
    "float4 byte_(IN i) : SV_Target { return asfloat(uint4(b.Load(at(i) * 4 + 4), b.Load2(at(i) * 8), 7)); }\n"
    "float4 count_(IN i) : SV_Target { uint a, c, d, e, f; t.GetDimensions(a); u.GetDimensions(c); r.GetDimensions(d, e); b.GetDimensions(f); return asfloat(uint4(a + c * 256, d, e, f)); }\n"
    "float4 signedcount_(IN i) : SV_Target { uint a; s.GetDimensions(a); return asfloat(uint4(a, a * 2, 0, 1)); }\n";

static const char *const PIXELS[] = {"typed_", "swizzled_", "whole_", "signed_", "pair_", "raw_", "byte_", "count_", "signedcount_"};
static COMPILE compile;

static const void *build(const char *entry, DWORD *size) {
    void *code = NULL, *errors = NULL;
    must(entry, compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, "ps_5_0", 0, 0, &code, &errors));
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

void entry(void) {
    HANDLE library;
    DWORD at, size, word;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    library = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(library, "D3DCompile");
    for (at = 0; at < MANY(PIXELS); at++) {
        const DWORD *code = build(PIXELS[at], &size);
        line(PIXELS[at], size);
        for (word = 0; word < size / 4; word++) {
            put_value("w", code[word]);
        }
        done();
    }
    ExitProcess(42);
}
