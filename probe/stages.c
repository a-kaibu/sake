#include "d3d11.h"
IMPORT DWORD WINAPI D3DCompile(const void *source, DWORD size, const char *name, const void *defines, const void *include, const char *start, const char *target, DWORD flags, DWORD effect, void **code, void **errors);
IMPORT DWORD WINAPI D3DStripShader(const void *data, DWORD size, DWORD flags, void **blob);
static const char *const NAME[] = {"GEOMETRY", "HULL", "DOMAIN", "COMPUTE", "WRITE", "SAMPLE"};
static const char *const TARGET[] = {"gs_4_0", "hs_5_0", "ds_5_0", "cs_5_0", "cs_5_0", "cs_5_0"};
static const char *const SOURCE[] = {
    "[maxvertexcount(1)]void main(point float4 p[1]:SV_Position,inout PointStream<O> s){}",
    "struct K{float e[3]:SV_TessFactor;float i:SV_InsideTessFactor;};K k(){K r;r.e[0]=r.e[1]=r.e[2]=r.i=1;return r;}[domain(\"tri\")][partitioning(\"integer\")][outputtopology(\"triangle_cw\")][outputcontrolpoints(3)][patchconstantfunc(\"k\")]float4 main(InputPatch<P,3> p,uint i:SV_OutputControlPointID):SV_Position{return p[i].p;}",
    "struct K{float e[3]:SV_TessFactor;float i:SV_InsideTessFactor;};[domain(\"tri\")]float4 main(K k,float3 w:SV_DomainLocation,const OutputPatch<P,3> p):SV_Position{return p[0].p;}",
    "[numthreads(1,1,1)]void main(){}",
    "RWByteAddressBuffer b;[numthreads(1,1,1)]void main(){b.Store(0,1);}",
    "RWStructuredBuffer<uint> b;[numthreads(1,1,1)]void main(){b[b.IncrementCounter()]=1;}",
};
void entry(void) {
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < 6; i++) {
        static char text[2048];
        const char *head = i == 0 ? "struct O{float4 p:SV_Position;};" : "struct P{float4 p:SV_Position;};", *p;
        void *code = NULL, *errors = NULL, *small = NULL;
        DWORD n = 0, answer;
        for (p = head; *p; p++) text[n++] = *p;
        for (p = SOURCE[i]; *p; p++) text[n++] = *p;
        text[n] = 0;
        answer = D3DCompile(text, n, "", NULL, NULL, "main", TARGET[i], 0, 0, &code, &errors);
        put(NAME[i]);
        put_value("hr", answer);
        if (errors != NULL) put((const char *)SLOT(COUNT, errors, 3)(errors));
        if (code != NULL) {
            D3DStripShader((const void *)SLOT(COUNT, code, 3)(code), SLOT(COUNT, code, 4)(code), 7, &small);
            const DWORD *words = (const DWORD *)SLOT(COUNT, small, 3)(small);
            DWORD many = SLOT(COUNT, small, 4)(small) / 4;
            for (k = 0; k < many; k++) { put(k % 8 == 0 ? "\r\n    " : " "); put("0x"); put_hex(words[k]); put(","); }
        }
        put("\r\n");
    }
    ExitProcess(42);
}
