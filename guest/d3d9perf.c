/*
 * Direct3D 9 の計測の印と検査の窓口の縦断シナリオ (d3d9 の D3DPERF_*・DebugSetMute・Direct3DShaderValidatorCreate9)。体験版 4907 は
 * D3DX の静的ライブラリからこれらを GetProcAddress で引いて呼び、組み立てたシェーダーの語を検査のオブジェクトに一命令ずつ渡す。
 *
 * D3DPERF_* の答え、検査の答えと callback に来た番号・位置・文を書く。
 */
#include "out.h"
#include "d3d9.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);

IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef int(WINAPI *BEGINEVENT)(DWORD color, const WORD *name);
typedef int(WINAPI *ENDEVENT)(void);
typedef void(WINAPI *SETMARKER)(DWORD color, const WORD *name);
typedef void(WINAPI *SETOPTIONS)(DWORD options);
typedef DWORD(WINAPI *GETSTATUS)(void);
typedef void *(WINAPI *CREATEVALIDATOR)(void);

static const WORD label[] = {'a', 'b', 0};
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

/* 版と命令の列。命令は長さとその語で、長さ 0 で終わる。 */
static const DWORD good_vs[] = {
    1, 0xFFFE0200u,
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u,
    4, 0x03000009u, 0xC0010000u, 0x90E40000u, 0xA0E40000u,
    3, 0x02000001u, 0xC0020000u, 0x90000000u,
    3, 0x02000001u, 0xC00C0000u, 0x90440000u,
    1, 0x0000FFFFu, 0,
};
static const DWORD good_ps[] = {
    1, 0xFFFF0200u,
    3, 0x0200001Fu, 0x80000000u, 0xB0030000u,
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u,
    4, 0x03000042u, 0x800F0000u, 0xB0E40000u, 0xA0E40800u,
    3, 0x02000001u, 0x800F0800u, 0x80E40000u,
    1, 0x0000FFFFu, 0,
};
/* 定数の番号が範囲の外、書いていない一時レジスタを読む、命令が版に無い、oPos を全ては書かない。 */
static const DWORD range_ps[] = {
    1, 0xFFFF0200u,
    3, 0x02000001u, 0x800F0800u, 0xA0E40020u,
    1, 0x0000FFFFu, 0,
};
static const DWORD unread_ps[] = {
    1, 0xFFFF0200u,
    3, 0x02000001u, 0x800F0800u, 0x80E40003u,
    1, 0x0000FFFFu, 0,
};
static const DWORD opcode_ps[] = {
    1, 0xFFFF0200u,
    3, 0x0200005Fu, 0x800F0800u, 0xA0E40000u,
    1, 0x0000FFFFu, 0,
};
static const DWORD partial_vs[] = {
    1, 0xFFFE0200u,
    3, 0x02000001u, 0xC0010000u, 0xA0000000u,
    1, 0x0000FFFFu, 0,
};
static const DWORD empty_ps[] = {1, 0xFFFF0200u, 1, 0x0000FFFFu, 0};
static const DWORD version_ps[] = {1, 0xFFFF0900u, 1, 0x0000FFFFu, 0};
static const DWORD comment_ps[] = {
    1, 0xFFFF0200u,
    3, 0x0002FFFEu, 0x42415443u, 0x00000000u,
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u,
    1, 0x0000FFFFu, 0,
};

/* 使う命令・レジスタ・相対の番地を全て含む vs_1_1 と vs_2_0。 */
static const DWORD wide_vs11[] = {
    1, 0xFFFE0101u,
    6, 0x00000051u, 0xA00F0071u, 0x3F800000u, 0x3F000000u, 0x00000000u, 0xBF800000u,
    3, 0x0000001Fu, 0x80000000u, 0x900F0000u,
    3, 0x0000001Fu, 0x80000001u, 0x900F0001u,
    3, 0x0000001Fu, 0x80000002u, 0x900F0002u,
    3, 0x0000001Fu, 0x80000003u, 0x900F0003u,
    3, 0x0000001Fu, 0x80000005u, 0x900F0004u,
    4, 0x00000005u, 0x80080000u, 0x90AA0001u, 0xA0000071u,
    3, 0x00000001u, 0xB0010000u, 0x80FF0000u,
    4, 0x00000009u, 0x80010000u, 0x90E40000u, 0xA0E42000u,
    4, 0x00000009u, 0x80020000u, 0x90E40000u, 0xA0E42001u,
    4, 0x00000009u, 0x80040000u, 0x90E40000u, 0xA0E42002u,
    4, 0x00000008u, 0x80010001u, 0x90E40003u, 0xA0E42000u,
    4, 0x00000008u, 0x80020001u, 0x90E40003u, 0xA0E42001u,
    4, 0x00000008u, 0x80040001u, 0x90E40003u, 0xA0E42002u,
    4, 0x00000008u, 0x80080001u, 0x80E40001u, 0x80E40001u,
    3, 0x00000007u, 0x80080001u, 0x80FF0001u,
    4, 0x00000005u, 0x80070001u, 0x80E40001u, 0x80FF0001u,
    5, 0x00000004u, 0x80070002u, 0x80C90001u, 0x80D20000u, 0x81E40001u,
    4, 0x00000002u, 0x80070002u, 0x81E40002u, 0xA0E40070u,
    4, 0x00000008u, 0x80010003u, 0x80E40002u, 0x80E40002u,
    3, 0x00000006u, 0x80080003u, 0x80000003u,
    4, 0x0000000Au, 0x80020003u, 0x80000003u, 0xA0000071u,
    4, 0x0000000Bu, 0x80040003u, 0x81550003u, 0x80000003u,
    4, 0x0000000Cu, 0x80030004u, 0xA0E40071u, 0x80FF0003u,
    3, 0x0000000Fu, 0x80040004u, 0x80FF0003u,
    3, 0x0000000Eu, 0x80080004u, 0x80AA0004u,
    5, 0x00000004u, 0x800C0006u, 0x80000004u, 0x81FF0003u, 0x80FF0004u,
    3, 0x00000001u, 0xC00F0000u, 0x90E40000u,
    3, 0x00000001u, 0xC0010001u, 0x80000003u,
    3, 0x00000001u, 0xC0010002u, 0x80FF0003u,
    4, 0x00000005u, 0xD00F0000u, 0x80FF0003u, 0xA0E40070u,
    3, 0x00000001u, 0xD00F0001u, 0x90E40002u,
    3, 0x00000001u, 0xE0030000u, 0x90E40004u,
    3, 0x00000001u, 0xE00C0000u, 0x80E40006u,
    5, 0x00000004u, 0xE0010007u, 0x80FF0003u, 0x80000002u, 0xA0550071u,
    1, 0x0000FFFFu, 0,
};
static const DWORD wide_vs20[] = {
    1, 0xFFFE0200u,
    6, 0x05000051u, 0xA00F0071u, 0x3F800000u, 0x3F000000u, 0x00000000u, 0xBF800000u,
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u,
    3, 0x0200001Fu, 0x80000001u, 0x900F0001u,
    3, 0x0200001Fu, 0x80000002u, 0x900F0002u,
    3, 0x0200001Fu, 0x80000003u, 0x900F0003u,
    3, 0x0200001Fu, 0x80000005u, 0x900F0004u,
    4, 0x03000005u, 0x80080000u, 0x90AA0001u, 0xA0000071u,
    3, 0x0200002Eu, 0xB0010000u, 0x80FF0000u,
    5, 0x04000009u, 0x80010000u, 0x90E40000u, 0xA0E42000u, 0xB0000000u,
    5, 0x04000009u, 0x80020000u, 0x90E40000u, 0xA0E42001u, 0xB0000000u,
    5, 0x04000009u, 0x80040000u, 0x90E40000u, 0xA0E42002u, 0xB0000000u,
    5, 0x04000008u, 0x80010001u, 0x90E40003u, 0xA0E42000u, 0xB0000000u,
    5, 0x04000008u, 0x80020001u, 0x90E40003u, 0xA0E42001u, 0xB0000000u,
    5, 0x04000008u, 0x80040001u, 0x90E40003u, 0xA0E42002u, 0xB0000000u,
    4, 0x03000008u, 0x80080001u, 0x80E40001u, 0x80E40001u,
    3, 0x02000007u, 0x80080001u, 0x80FF0001u,
    4, 0x03000005u, 0x80070001u, 0x80E40001u, 0x80FF0001u,
    5, 0x04000004u, 0x80070002u, 0x80C90001u, 0x80D20000u, 0x81E40001u,
    4, 0x03000002u, 0x80070002u, 0x81E40002u, 0xA0E40070u,
    4, 0x03000008u, 0x80010003u, 0x80E40002u, 0x80E40002u,
    3, 0x02000006u, 0x80080003u, 0x80000003u,
    4, 0x0300000Au, 0x80020003u, 0x80000003u, 0xA0000071u,
    4, 0x0300000Bu, 0x80040003u, 0x81550003u, 0x80000003u,
    4, 0x0300000Cu, 0x80030004u, 0xA0E40071u, 0x80FF0003u,
    3, 0x0200000Fu, 0x80040004u, 0x80FF0003u,
    3, 0x0200000Eu, 0x80080004u, 0x80AA0004u,
    3, 0x02000024u, 0x80070005u, 0x80E40002u,
    4, 0x03000020u, 0x80080005u, 0x80FF0003u, 0xA0000071u,
    5, 0x04000004u, 0x800C0006u, 0x80000004u, 0x81FF0003u, 0x80FF0004u,
    3, 0x02000001u, 0xC00F0000u, 0x90E40000u,
    3, 0x02000001u, 0xC0010001u, 0x80000003u,
    3, 0x02000001u, 0xC0010002u, 0x80FF0003u,
    4, 0x03000005u, 0xD00F0000u, 0x80FF0003u, 0xA0E40070u,
    3, 0x02000001u, 0xD00F0001u, 0x90E40002u,
    3, 0x02000001u, 0xE0030000u, 0x90E40004u,
    3, 0x02000001u, 0xE00C0000u, 0x80E40006u,
    5, 0x04000004u, 0xE0010007u, 0x80FF0003u, 0x80000002u, 0xA0550071u,
    1, 0x0000FFFFu, 0,
};
/* a0 の一つの成分と全ての成分を使う vs_2_0。 */
static const DWORD indexed_vs20[] = {
    1, 0xFFFE0200u,
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u,
    3, 0x0200002Eu, 0xB0080000u, 0x90FF0000u,
    5, 0x04000009u, 0x80010000u, 0x90E40000u, 0xA0E42000u, 0xB0FF0000u,
    3, 0x0200002Eu, 0xB0030000u, 0x90E40000u,
    5, 0x04000009u, 0x80020000u, 0x90E40000u, 0xA0E42001u, 0xB0000000u,
    5, 0x04000009u, 0x800C0000u, 0x90E40000u, 0xA0E42002u, 0xB0550000u,
    3, 0x0200002Eu, 0xB00F0000u, 0x90E40000u,
    5, 0x04000002u, 0xC00F0000u, 0x80E40000u, 0xA0E42003u, 0xB0AA0000u,
    1, 0x0000FFFFu, 0,
};
/* 書いていない a0 の成分を使う vs_2_0。 */
static const DWORD unwritten_a0_vs20[] = {
    1, 0xFFFE0200u,
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u,
    3, 0x0200002Eu, 0xB0010000u, 0x90000000u,
    4, 0x03000001u, 0xC00F0000u, 0xA0E42000u, 0xB0FF0000u,
    1, 0x0000FFFFu, 0,
};
/* 最も大きい定数の番号。 */
static const DWORD last_constant_vs[] = {
    1, 0xFFFE0101u,
    3, 0x0000001Fu, 0x80000000u, 0x900F0000u,
    4, 0x00000002u, 0xC00F0000u, 0x90E40000u, 0xA0E400FFu,
    3, 0x00000001u, 0xC00F0001u, 0x90E40000u,
    3, 0x00000001u, 0xC00F0002u, 0x90E40000u,
    1, 0x0000FFFFu, 0,
};

static HANDLE d3d9;

/* 関数を引き、最後のエラーを印にする。 */
static void *find(const char *name) {
    void *found = GetProcAddress(d3d9, name);
    SetLastError(1234);
    return found;
}

/* 答えとその後の最後のエラー。 */
static void answer(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void run(const char *name, void *validator, const DWORD *shader, DWORD flags) {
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

void entry(void) {
    static const char *names[] = {
        "Direct3DCreate9", "Direct3DCreate9Ex", "Direct3DShaderValidatorCreate9", "DebugSetMute", "DebugSetLevel", "PSGPError",
        "PSGPSampleTexture", "D3DPERF_BeginEvent", "D3DPERF_EndEvent", "D3DPERF_GetStatus", "D3DPERF_QueryRepeatFrame",
        "D3DPERF_SetMarker", "D3DPERF_SetOptions", "D3DPERF_SetRegion",
    };
    void *validator;
    void *second;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9perf: start\r\n");
    d3d9 = LoadLibraryA("d3d9.dll");
    line("d3d9", (DWORD)(d3d9 != NULL));
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        SetLastError(1234);
        put(names[i]);
        put(" ");
        put_hex((DWORD)(GetProcAddress(d3d9, names[i]) != NULL));
        put(" ");
        put_hex(GetLastError());
        put("\r\n");
    }
    answer("end.first", (DWORD)((ENDEVENT)find("D3DPERF_EndEvent"))());
    answer("begin", (DWORD)((BEGINEVENT)find("D3DPERF_BeginEvent"))(0xFF00FF00u, label));
    answer("begin", (DWORD)((BEGINEVENT)find("D3DPERF_BeginEvent"))(0xFF00FF00u, label));
    answer("end", (DWORD)((ENDEVENT)find("D3DPERF_EndEvent"))());
    answer("end", (DWORD)((ENDEVENT)find("D3DPERF_EndEvent"))());
    answer("end", (DWORD)((ENDEVENT)find("D3DPERF_EndEvent"))());
    ((SETMARKER)find("D3DPERF_SetMarker"))(0, label);
    answer("marker", 0);
    ((SETMARKER)find("D3DPERF_SetRegion"))(0, label);
    answer("region", 0);
    answer("repeat", (DWORD)((ENDEVENT)find("D3DPERF_QueryRepeatFrame"))());
    answer("status", ((GETSTATUS)find("D3DPERF_GetStatus"))());
    ((SETOPTIONS)find("D3DPERF_SetOptions"))(1);
    answer("options", 0);
    answer("status", ((GETSTATUS)find("D3DPERF_GetStatus"))());
    ((SETOPTIONS)find("D3DPERF_SetOptions"))(0);
    answer("options", 0);
    ((void(WINAPI *)(void))find("DebugSetMute"))();
    answer("mute", 0);
    validator = ((CREATEVALIDATOR)GetProcAddress(d3d9, "Direct3DShaderValidatorCreate9"))();
    line("validator", validator != NULL);
    if (validator == NULL) {
        ExitProcess(1);
    }
    second = ((CREATEVALIDATOR)GetProcAddress(d3d9, "Direct3DShaderValidatorCreate9"))();
    line("validator.same", validator == second);
    line("addref", SLOT(CALL0, validator, VALIDATOR9_ADD_REF)(validator));
    d3d_release("release", validator);
    line("instruction.early", SLOT(CALL4, second, VALIDATOR9_INSTRUCTION)(second, 0, 0, (DWORD)(good_ps + 1), 1));
    line("end.early", SLOT(CALL0, second, VALIDATOR9_END)(second));
    run("early", second, good_ps, 1);
    d3d_release("validator.release", second);
    run("good_vs", validator, good_vs, 1);
    run("good_ps", validator, good_ps, 1);
    run("good_ps.0", validator, good_ps, 0);
    run("range_ps", validator, range_ps, 1);
    run("unread_ps", validator, unread_ps, 1);
    run("opcode_ps", validator, opcode_ps, 1);
    run("partial_vs", validator, partial_vs, 1);
    run("empty_ps", validator, empty_ps, 1);
    run("version_ps", validator, version_ps, 1);
    run("comment_ps", validator, comment_ps, 1);
    run("again", validator, good_vs, 1);
    d3d_release("validator.release", validator);
    validator = ((CREATEVALIDATOR)GetProcAddress(d3d9, "Direct3DShaderValidatorCreate9"))();
    run("wide_vs11", validator, wide_vs11, 1);
    run("wide_vs20", validator, wide_vs20, 1);
    run("indexed_vs20", validator, indexed_vs20, 1);
    run("unwritten_a0_vs20", validator, unwritten_a0_vs20, 1);
    run("last_constant_vs", validator, last_constant_vs, 1);
    run("comment_ps", validator, comment_ps, 1);
    run("version_ps", validator, version_ps, 1);
    line("begin.aborted", SLOT(CALL3, validator, VALIDATOR9_BEGIN)(validator, (DWORD)report, (DWORD)&context_word, 1));
    line("begin.aborted", SLOT(CALL3, validator, VALIDATOR9_BEGIN)(validator, (DWORD)report, (DWORD)&context_word, 1));
    d3d_release("validator.release", validator);
    put("d3d9perf: end\r\n");
    ExitProcess(42);
}
