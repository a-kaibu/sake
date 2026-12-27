/* D3DCompile: 全ての要素が書かれた数の並びを、変わる番号で書き換える HLSL の、容器の大きさと検査和。 */
#include "d3dcompile.h"

static const Case CASES[] = {
    {"ps_4_0", 0x0, "int n; float4 main(float4 a:A):SV_Target{ float x[2]={1,2}; x[n]=a.x; return x[0]+x[1]; }"},
    {"ps_4_0", 0x0, "int n; float4 main(float4 a:A):SV_Target{ float x[4]; x[0]=0; x[1]=0; x[2]=0; x[3]=0; x[n]=a.x; return float4(x[0],x[1],x[2],x[3]); }"},
    {"ps_4_0", 0x0, "int n; float4 main(float4 a:A):SV_Target{ float x[4]={1,2,3,4}; x[n]+=a.x; return x[n]; }"},
    {"ps_4_0", 0x0, "int n; float4 main(float4 a:A):SV_Target{ float4 x[2]; x[0]=0; x[1]=1; x[n].y=a.x; return x[0]+x[1]; }"},
    {"ps_4_0", 0x0, "int n; float4 main(float4 a:A):SV_Target{ float2 x[2]={0,0,0,0}; x[n].y=a.y; return float4(x[0],x[1]); }"},
    {"ps_5_0", 0x0, "int n; float4 main(float4 a:A):SV_Target{ float x[2]={1,2}; x[n]=a.x; return x[0]+x[1]; }"},
    {"ps_5_0", 0x0, "int n; float4 main(float4 a:A):SV_Target{ float x[4]; x[0]=0; x[1]=0; x[2]=0; x[3]=0; x[n]=a.x; return float4(x[0],x[1],x[2],x[3]); }"},
    {"ps_5_0", 0x0, "int n; float4 main(float4 a:A):SV_Target{ float x[4]={1,2,3,4}; x[n]+=a.x; return x[n]; }"},
    {"ps_5_0", 0x0, "int n; float4 main(float4 a:A):SV_Target{ float4 x[2]; x[0]=0; x[1]=1; x[n].y=a.x; return x[0]+x[1]; }"},
    {"ps_5_0", 0x0, "int n; float4 main(float4 a:A):SV_Target{ float2 x[2]={0,0,0,0}; x[n].y=a.y; return float4(x[0],x[1]); }"},
};

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    compile_all(CASES, SOME(CASES));
    flush();
    ExitProcess(42);
}
