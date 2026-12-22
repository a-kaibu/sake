/* D3DPreprocess の測定の共通の部分: ソースを前処理し、答えの文と誤りの文を書く。 */
#ifndef SAKE_GUEST_D3DPRE_H
#define SAKE_GUEST_D3DPRE_H

#include "d3dinc.h"

IMPORT DWORD WINAPI D3DPreprocess(const void *source, DWORD size, const char *name, const void *defines, const void *include, void **code, void **errors);

/* ソースを前処理し、答え・最後のエラー・取り込みの数・答えの文・誤りの文を書く。`outs` の 1 は答えの文、2 は誤りの文の出力先を渡す。 */
static void preprocess(const char *source, DWORD size, const char *name, const void *defines, const void *include, DWORD outs) {
    void *code = KEPT, *errors = KEPT;
    DWORD result, error;
    opens = closes = 0;
    SetLastError(0x1234);
    result = D3DPreprocess(source, size, name, defines, include, outs & 1 ? &code : NULL, outs & 2 ? &errors : NULL);
    error = GetLastError();
    hex(result);
    hex(error);
    if (opens != 0) {
        say(" files");
        hex(opens);
        hex(closes);
    }
    reveal("\r\n  ", code);
    reveal("\r\n  ", errors);
    say("\r\n");
}

#endif
