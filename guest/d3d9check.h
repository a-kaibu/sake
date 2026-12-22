/* Direct3D 9 のシェーダーの検査 (Direct3DShaderValidatorCreate9) に命令の列を渡し、報告を書くゲストの共通部。
 * 命令の列は版の語と命令で、それぞれ長さとその語。長さ 0 で終わる。 */
#ifndef SAKE_GUEST_D3D9CHECK_H
#define SAKE_GUEST_D3D9CHECK_H

#include "out.h"
#include "d3d9.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);

IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef void *(WINAPI *CREATEVALIDATOR)(void);

static DWORD context_word;

static DWORD WINAPI report(const char *file, int at, DWORD flags, DWORD id, const char *message, void *context) {
    put("  report file=");
    put(file == NULL ? "(null)" : file);
    put(" line=");
    put_hex((DWORD)at);
    put(" flags=");
    put_hex(flags);
    put(" id=");
    put_hex(id);
    put(" context=");
    put_hex((DWORD)(context == &context_word));
    put(" ");
    put(message == NULL ? "(null)" : message);
    put("\r\n");
    return 0;
}

static inline void run(const char *name, void *validator, const DWORD *shader, DWORD flags) {
    DWORD at = 1;
    put(name);
    put("\r\n");
    line(" begin", SLOT(CALL3, validator, VALIDATOR9_BEGIN)(validator, (DWORD)report, (DWORD)&context_word, flags));
    while (*shader != 0) {
        line(" instruction", SLOT(CALL4, validator, VALIDATOR9_INSTRUCTION)(validator, (DWORD)"shader.txt", at, (DWORD)(shader + 1), *shader));
        shader += 1 + *shader;
        at++;
    }
    line(" end", SLOT(CALL0, validator, VALIDATOR9_END)(validator));
}

#endif
