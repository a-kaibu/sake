/* asfloat で整数のビットを小数にする定数の D3DCompile の答え。式ごとに SHDR の区画の語を書き、命令の並びを比べる。 */
#include "d3dreflect.h"

IMPORT DWORD WINAPI D3DCompile(const void *source, DWORD size, const char *name, const void *defines, const void *include, const char *start, const char *target, DWORD flags, DWORD effect, void **code, void **errors);
#define SOME(list) (sizeof list / sizeof list[0])

#define P "float4 main(float4 p:P):SV_Target{ "

static const char *const SOURCES[] = {
    P "return asfloat(5u); }",
    P "return asfloat(uint4(1, 2, 0x007fffff, 0x00800000)); }",
    P "return asfloat(int4(5, -1, 0x80000000, 0x7f800000)); }",
    P "return asfloat(uint4(0x7fc00001, 0xffc00000, 0x80000001, 0x80000000)); }",
    P "return float4(1e-40, -1e-40, -0.0, 0.0); }",
    P "return asfloat(float4(1e-40, -1e-40, -0.0, 1.5)); }",
    P "const uint k = 5; return asfloat(k); }",
    P "const uint k = 5; return asfloat(k + 1); }",
    P "return float4(asfloat(5u) + 1.0, asfloat(5u) * 1e30, asfloat(5u) + p.x, asfloat(5u) * p.y); }",
    P "float x = asfloat(5u); return float4(x, -x, abs(x), x); }",
    P "return float4(asuint(asfloat(5u)), asint(asfloat(7)), asfloat(asuint(1e-40)), asfloat(asint(-0.0))); }",
    P "return asfloat(uint4(p.x, 5, p.y, 6)); }",
    P "return float4(asfloat(5u) == 0.0, asfloat(5u) > 0.0, min(asfloat(5u), p.x), max(asfloat(5u), 0.0)); }",
    P "return p + asfloat(5u); }",
    P "return p * asfloat(uint4(5, 6, 7, 8)); }",
    P "return asfloat(uint2(p.x, 5)).yyyy; }",
    P "uint2 v = uint2(p.x, 5); return asfloat(v.y); }",
    P "uint2 v = uint2(p.x, 5); return asfloat(v).yyyy; }",
    P "return asfloat(uint2(5, p.x)).x; }",
    P "return asfloat(uint4(p.x, 5, 6, 7)) * p; }",
    P "return asfloat(int4(p.x, 0x80000000, 0x80000001, 5)); }",
    P "return asfloat(uint4(p.x, 5, 6, 7)) + 0.0; }",
    P "float4 x = asfloat(uint4(p.x, 5, 5, 5)); return x.yzwy * 1e30; }",
    P "static const uint2 a = uint2(5, 6); return asfloat(a).xyxy; }",
    P "return float4(asfloat(uint2(p.x, 5)), asfloat(uint2(6, 7))); }",
    P "float4 x = float4(p.x, 1e-40, -0.0, 1); return x; }",
    P "return asfloat(asuint(float4(p.x, 1e-40, -0.0, 1))); }",
    P "uint2 v; v.x = p.x; v.y = 5; return asfloat(v).xyxy; }",
    P "return asfloat(uint4(p.x * 0, 5, 6, 7)); }",
    P "return asfloat(p.x > 0 ? 5u : 6u); }",
    P "return asfloat(p.x > 0 ? 5u : 0x3f800000u); }",
    P "return asfloat(p.x > 0 ? 0x3f800000u : 5u); }",
    P "return asfloat(p > 0 ? uint4(5, 6, 7, 8) : uint4(5, 9, 0x3f800000, 0)); }",
    P "return float4(p.x > 0 ? 5u : 6u, 0, 0, 0); }",
    P "uint k = p.x > 0 ? 5u : 6u; return asfloat(uint4(k, k, p.y, 1)); }",
    P "return asfloat(uint4(p.x - p.x, 5, 6, 7)); }",
    P "return asfloat(uint4(0 * p.x, 5, 6, 7)); }",
    P "return asfloat(uint4(uint(p.x) * 0, 5, 6, 7)); }",
    P "return asfloat(uint4(uint(p.x) & 0, 5, 6, 7)); }",
    P "return asfloat(uint2(p.x * 0, 5)).yyyy; }",
    P "uint v = p.x * 0; return asfloat(uint2(v, 5)).xyxy; }",
    P "return asfloat(uint2(p.x * 0, 5).y); }",
    P "float z = p.x * 0; return asfloat(uint2(z, 5)).xyxy; }",
};

void entry(void) {
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < SOME(SOURCES); i++) {
        void *code = NULL, *errors = NULL;
        hex(i);
        hex(D3DCompile(SOURCES[i], length(SOURCES[i]), "", NULL, NULL, "main", "ps_4_0", 0, 0, &code, &errors));
        say("\r\n");
        if (code != NULL) {
            const DWORD *words = (const DWORD *)CALL0(code, 3);
            DWORD count = (DWORD)CALL0(code, 4) / 4;
            /* 容器の中の SHDR の区画の語。 */
            for (k = 0; k < count; k++) {
                if (words[k] == 0x52444853) {
                    DWORD j, size = words[k + 1] / 4;
                    for (j = 0; j < size; j++) {
                        hex(words[k + 2 + j]);
                    }
                }
            }
            say("\r\n");
            CALL0(code, 2);
        }
        flush();
    }
    flush();
    ExitProcess(42);
}
