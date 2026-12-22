/* 署名の区画の大きさの境目を、数・印・大きさごとに測る。第一引数の番号から始める。 */
#define entry whole_guest
#include "../guest/d3dreflectedge.c"
#undef entry
IMPORT const char *WINAPI GetCommandLineA(void);
void entry(void) {
    static const char *const KINDS[] = {"ISGN", "OSG5", "PSG1"};
    static const DWORD STRIDES[] = {24, 28, 32};
    const char *line = GetCommandLineA(); DWORD i, k, many, bytes, at = 0, from = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; line[i] != 0; i++) { if (line[i] >= '0' && line[i] <= '9') from = from * 10 + line[i] - '0'; else from = 0; }
    for (many = 1; many < 4; many++) for (k = 0; k < 3; k++) for (bytes = 0; bytes < STRIDES[k] * many + 12; bytes++, at++) {
        void *made = NULL; DWORD size, result;
        if (at < from) continue;
        for (i = 0; i < 1024; i++) box[i] = bodies[i] = 0;
        for (i = 0; i < 256; i++) words[i] = 0;
        words[0] = many; words[1] = 8;
        with_program(0x50); add(KINDS[k], words, bytes); size = finish();
        hex(many); say(" "); say(KINDS[k]); hex(bytes); hex(at); flush();
        result = D3DReflect(box, size, REFLECTION, &made); say(" ->"); hex(result);
        if (result == 0) CALL0(made, 2);
        say("\r\n"); flush();
    }
    ExitProcess(42);
}
