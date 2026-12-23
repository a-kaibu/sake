/* D3DCompile の測定の共通の部分: ソースの並びを翻訳し、答えを書く。 */
#ifndef SAKE_GUEST_D3DCOMPILE_H
#define SAKE_GUEST_D3DCOMPILE_H

#include "d3dreflect.h"

IMPORT DWORD WINAPI D3DCompile(const void *source, DWORD size, const char *name, const void *defines, const void *include, const char *start, const char *target, DWORD flags, DWORD effect, void **code, void **errors);

#define SOME(list) (sizeof list / sizeof list[0])

/* 翻訳するソースと対象と旗。 */
typedef struct {
    const char *target;
    DWORD flags;
    const char *source;
} Case;

/* 誤りの文 `text` の行の終わりを \n で書く。 */
static void lines(const char *text) {
    char one[2] = {0, 0};
    for (; *text != 0; text++) {
        one[0] = *text;
        say(*text == '\n' ? "\\n" : one);
    }
}

/* `count` 個のソースごとに、番号・答え・容器の大きさと検査和・文を書く。 */
static void compile_all(const Case *cases, DWORD count) {
    DWORD i, k;
    for (i = 0; i < count; i++) {
        void *code = NULL, *errors = NULL;
        hex(i);
        hex(D3DCompile(cases[i].source, length(cases[i].source), "", NULL, NULL, "main", cases[i].target, cases[i].flags, 0, &code, &errors));
        if (code != NULL) {
            const DWORD *words = (const DWORD *)CALL0(code, 3);
            hex(CALL0(code, 4));
            for (k = 1; k < 5; k++) {
                hex(words[k]);
            }
            CALL0(code, 2);
        }
        if (errors != NULL) {
            say(" ");
            lines((const char *)CALL0(errors, 3));
            CALL0(errors, 2);
        }
        say("\r\n");
    }
}

#endif
