/*
 * 分岐の命令の列を、シェーダーの検査 (Direct3DShaderValidatorCreate9) と装置の CreateVertexShader・CreatePixelShader に渡す。
 *
 * 列ごとに、作る答えと、新しい検査の誤りの報告 (番号・位置・文)、S_OK でない命令の答え、End の答えを書く。
 */
#include "d3d9target.h"
#include "d3d9check.h"
#include "d3d9flowshaders.h"

static DWORD words[4096];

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

void entry(void) {
    CREATEVALIDATOR create;
    static const DWORD none[] = {0};
    DWORD i, k, at;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9flow: start\r\n");
    open_device(64, 48);
    create = (CREATEVALIDATOR)GetProcAddress(LoadLibraryA("d3d9.dll"), "Direct3DShaderValidatorCreate9");
    for (i = 0; i < SHADER_COUNT; i++) {
        put(SHADERS[i].name);
        put("\r\n");
        flat(SHADERS[i].code, 0);
        make();
        check(create, SHADERS[i].code, none, 0, none);
    }
    for (i = 0; i < LONG_COUNT; i++) {
        put(LONG_SHADERS[i].name);
        put("\r\n");
        at = flat(fill_head, 0);
        for (k = 0; k < 256; k++) {
            at = flat(fill_body, at);
        }
        flat(LONG_SHADERS[i].code, at);
        make();
        check(create, fill_head, fill_body, 256, LONG_SHADERS[i].code);
    }
    put("d3d9flow: end\r\n");
    ExitProcess(42);
}
