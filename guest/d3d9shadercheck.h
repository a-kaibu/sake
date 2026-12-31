/*
 * 命令の列を、シェーダーの検査 (Direct3DShaderValidatorCreate9) と装置の CreateVertexShader・CreatePixelShader に渡す。
 *
 * 列ごとに、作る答えと、新しい検査の誤りの報告 (番号・位置・文)、S_OK でない命令の答え、End の答えを書く。
 * 列は、各命令の語の数とその語の並びを 0 で終える。
 */
static DWORD words[131072];

/* 命令の列 `code` を続けた語にして `at` 番から置き、次の番号を返す。 */
static DWORD flat(const DWORD *code, DWORD at) {
    DWORD i;
    while (*code != 0) {
        for (i = 1; i <= *code; i++) {
            words[at++] = code[i];
        }
        code += 1 + *code;
    }
    return at;
}

static void make(void) {
    void *made = NULL;
    DWORD slot = words[0] >> 16 == 0xFFFEu ? DEVICE9_CREATE_VERTEX_SHADER : DEVICE9_CREATE_PIXEL_SHADER;
    line(" create", SLOT(CALL2, dev, slot)(dev, (DWORD)words, (DWORD)&made));
    if (made != NULL) {
        SLOT(CALL0, made, D3D9_RELEASE)(made);
    }
}

/* 命令の列 `code` を渡し、`at` を進めて返す。S_OK でない答えだけを書く。 */
static DWORD feed(void *validator, const DWORD *code, DWORD at) {
    while (*code != 0) {
        DWORD hr = SLOT(CALL4, validator, VALIDATOR9_INSTRUCTION)(validator, (DWORD)"shader.txt", at, (DWORD)(code + 1), *code);
        if (hr != 0) {
            line(" instruction", hr);
        }
        code += 1 + *code;
        at++;
    }
    return at;
}

static void check(CREATEVALIDATOR create, const DWORD *head, const DWORD *body, DWORD times, const DWORD *tail) {
    void *validator = create();
    DWORD at, k;
    line(" begin", SLOT(CALL3, validator, VALIDATOR9_BEGIN)(validator, (DWORD)report, (DWORD)&context_word, 1));
    at = feed(validator, head, 1);
    for (k = 0; k < times; k++) {
        at = feed(validator, body, at);
    }
    feed(validator, tail, at);
    line(" end", SLOT(CALL0, validator, VALIDATOR9_END)(validator));
    SLOT(CALL0, validator, D3D9_RELEASE)(validator);
}
