#include "d3dcompile.h"
static unsigned char SEEN[0x10000];
void entry(void) {
    static const char T[] = "float4 main(float4 c : COLOR) : SV_Target { return c; }\n";
    DWORD i, b, bad = 0, odd = 0, sum = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < 0x10000; i++) {
        void *code = NULL, *errors = NULL;
        DWORD r = D3DCompile(T, sizeof T - 1, NULL, NULL, NULL, "main", "ps_4_0", 0, i, &code, &errors);
        if (code != NULL) {
            DWORD own = ((const DWORD *)CALL0(code, 3))[1];
            if (i == 0) sum = own;
            SEEN[i] = own == sum ? 0 : 2;
            CALL0(code, 2);
        } else SEEN[i] = r == 0x80004005 ? 1 : 3;
        if (errors != NULL) CALL0(errors, 2);
    }
    for (i = 0; i < 0x10000; i++) {
        int least = SEEN[i] != 0;
        if (SEEN[i]) bad++;
        for (b = 0; b < 16; b++) {
            if ((i >> b & 1) && SEEN[i & ~(1u << b)]) least = 0;
            if (SEEN[i] && !SEEN[i | 1u << b]) odd++;
        }
        if (least) { hex(i); hex(SEEN[i]); say("\r\n"); flush(); }
    }
    say("bad"); hex(bad); hex(odd); say("\r\n");
    flush();
    ExitProcess(42);
}
