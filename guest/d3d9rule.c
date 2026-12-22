/*
 * シェーダーの検査 (Direct3DShaderValidatorCreate9) の規則の縦断シナリオ (d3d9)。vs_2_0 の繰り返しと整数の定数、ps_1_1、ps_2_0 の
 * 算術・標本・レジスタ・命令の数の、決まりに合う列と合わない列を渡す。体験版 4907 の D3DX はエフェクトを組み立てるときに
 * 全ての命令をここへ渡す。
 *
 * 誤りのある命令の報告 (番号・位置・文) と、S_OK でない命令の答えと、End の答えを書く。命令が E_FAIL を返した検査は、End の後も
 * 始め直せないので、列ごとに新しい検査を作る。始め直せないことは最後に一つの検査で確かめる。終わりの語の無い列は End が報告する。
 */
#include "d3d9check.h"
#include "d3d9shaders.h"

/* 終わりの語の無い列。書いていない r1 を読む誤りもある。 */
static const DWORD unended_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
    3, 0x02000001u, 0x800F0000u, 0x80E40001u, /* mov r0, r1 */
    0,
};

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

static void begin(void *validator, const char *name) {
    put(name);
    put("\r\n");
    line(" begin", SLOT(CALL3, validator, VALIDATOR9_BEGIN)(validator, (DWORD)report, (DWORD)&context_word, 1));
}

static void end(void *validator) {
    line(" end", SLOT(CALL0, validator, VALIDATOR9_END)(validator));
}

static void whole(void *validator, const char *name, const DWORD *code) {
    begin(validator, name);
    feed(validator, code, 1);
    end(validator);
}

void entry(void) {
    CREATEVALIDATOR create;
    void *validator;
    DWORD i, k, at;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9rule: start\r\n");
    create = (CREATEVALIDATOR)GetProcAddress(LoadLibraryA("d3d9.dll"), "Direct3DShaderValidatorCreate9");
    for (i = 0; i < SHADER_COUNT; i++) {
        validator = create();
        whole(validator, SHADERS[i].name, SHADERS[i].code);
        SLOT(CALL0, validator, D3D9_RELEASE)(validator);
    }
    for (i = 0; i < LONG_COUNT; i++) {
        validator = create();
        begin(validator, LONG_SHADERS[i].name);
        at = feed(validator, LONG_SHADERS[i].head, 1);
        for (k = 0; k < LONG_SHADERS[i].times; k++) {
            at = feed(validator, LONG_SHADERS[i].body, at);
        }
        feed(validator, LONG_SHADERS[i].tail, at);
        end(validator);
        SLOT(CALL0, validator, D3D9_RELEASE)(validator);
    }
    validator = create();
    whole(validator, "stuck", loop_nested);
    whole(validator, "stuck.again", loop_vs20);
    whole(validator, "stuck.again", loop_vs20);
    SLOT(CALL0, validator, D3D9_RELEASE)(validator);
    validator = create();
    whole(validator, "unended", unended_ps20);
    whole(validator, "unended.again", unended_ps20);
    whole(validator, "unended.after", loop_constant);
    d3d_release("validator.release", validator);
    put("d3d9rule: end\r\n");
    ExitProcess(42);
}
