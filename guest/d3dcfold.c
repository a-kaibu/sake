/* D3DCompile が定数をまとめる形の答え。式ごとに容器の全ての語を書くので、命令の並びをそのまま比べる。 */
#include "d3dreflect.h"

IMPORT DWORD WINAPI D3DCompile(const void *source, DWORD size, const char *name, const void *defines, const void *include, const char *start, const char *target, DWORD flags, DWORD effect, void **code, void **errors);
#define SOME(list) (sizeof list / sizeof list[0])

#define P "float4 main(float4 p:P, float4 q:Q):SV_Target{ return "

static const char *const SOURCES[] = {
    P "(p-0.5)/6.0-1.25; }",
    P "(p-0.5)*0.7-1.05; }",
    P "(p+1.0)*3.0; }",
    P "(p-0.5)*0.1; }",
    P "p*3.0+1.0-2.0; }",
    P "(p*3.0+1.0)*0.1; }",
    P "(p+0.3)*q; }",
    P "(p+0.3)*q.x+1.0; }",
    P "p/6.0+0.1; }",
    P "(p+0.1)+0.2; }",
    P "(p*0.1)*0.3; }",
    P "(p-0.5)/q; }",
    P "0.7*(p-0.5)-1.05; }",
    P "(p.x-0.5)/6.0-1.25; }",
    P "float4((p.x-0.5)/6.0-1.25, (p.y-0.5)*0.7-1.05, 0, 1); }",
    P "(0.5-p)*0.7+1.0; }",
    P "(p+q+0.5)*0.7; }",
    P "float4((p.xy-0.5)*float2(0.1,0.7)-float2(1.0,2.0), 0, 1); }",
    P "(p-0.5)*float4(0.1,0.7,0.3,0.9)-1.0; }",
    P "(p-float4(0.5,0.25,0.125,1.0))*0.7-1.05; }",
    P "(p-0.5)*0.7-float4(1.0,2.0,3.0,4.0); }",
    P "float4((p.x-0.5)*0.7-1.05, (p.y-0.5)*0.7-1.05, 0, 1); }",
    P "float4((p.x-0.5)*0.7-1.05, (p.y-0.25)*0.7-1.05, 0, 1); }",
    P "float4((p.x-0.5)*0.7, (p.y-0.5)*0.1, 0, 1); }",
    P "float4(p.x*0.7+1.0, p.y*0.1+2.0, 0, 1); }",
    P "float4((p.x-0.5)*0.7-1.0, p.y*0.1-2.0, 0, 1); }",
    P "float4((p.x+0.5)*0.7, (p.y+0.5)*0.7, 0, 1); }",
    P "float4((p.x+0.5)*0.7+q.x, (p.y+0.5)*0.1+q.y, 0, 1); }",
    P "float4((p.x-0.5)*0.7-1.0, (p.y-0.5)*0.1-2.0, p.z, p.w); }",
    P "(p+0.5)*float4(0.1,0.7,0.3,0.9); }",
    P "(p*0.5+0.25)*float4(0.1,0.7,0.3,0.9)+1.0; }",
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
