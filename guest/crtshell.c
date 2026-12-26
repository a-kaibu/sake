/*
 * 命令の解釈系で動かす子プロセスの縦断シナリオ (msvcrt.dll の system・_popen・_pclose)。解釈系 (COMSPEC) はこの実行
 * ファイル自身にする。子は "/c" の後の命令を標準出力へ書き、命令の初めの字で終了コードや入力の読みを選ぶ。
 *
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

IMPORT DWORD WINAPI GetModuleFileNameA(void *module, char *out, DWORD room);
IMPORT BOOL WINAPI ReadFile(HANDLE file, void *buffer, DWORD count, DWORD *read, void *overlapped);

static void result(const char *name, int value) {
    fflush(stdout);
    put(name);
    line("", (DWORD)value);
}

/* 子: 命令を [ ] で囲んで書き、命令が "cat" なら標準入力を写す。"exitN" なら N で終わる。 */
static void child(const char *command) {
    put("child[");
    put(command);
    put("]\r\n");
    if (strcmp(command, "cat") == 0) {
        char bytes[64];
        DWORD got = 0;
        while (ReadFile(GetStdHandle((DWORD)-10), bytes, sizeof(bytes) - 1, &got, NULL) && got != 0) {
            bytes[got] = 0;
            put("in{");
            put(bytes);
            put("}\r\n");
        }
    }
    exit(strncmp(command, "exit", 4) == 0 ? command[4] - '0' : 0);
}

static void dump(const char *name, FILE *stream) {
    static char bytes[200];
    size_t length = fread(bytes, 1, sizeof(bytes) - 1, stream);
    size_t i;
    put(name);
    put("=");
    for (i = 0; i < length; i++) {
        char pair[3];
        pair[0] = "0123456789abcdef"[(unsigned char)bytes[i] >> 4];
        pair[1] = "0123456789abcdef"[(unsigned char)bytes[i] & 15];
        pair[2] = 0;
        put(pair);
    }
    put("\r\n");
}

void entry(void) {
    static char self[520];
    static char setting[600] = "COMSPEC=";
    const char *line_of_command = GetCommandLineA();
    const char *switched = strstr(line_of_command, " /c ");
    FILE *stream;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    if (switched != NULL) {
        child(switched + 4);
    }
    GetModuleFileNameA(NULL, self, sizeof(self));
    strcat(setting, self);
    result("putenv", _putenv(setting));
    result("system.null", system(NULL));
    result("system.zero", system("hello world"));
    result("system.code", system("exit7"));
    stream = _popen("exit3", "r");
    result("popen.opened", stream != NULL);
    dump("popen.text", stream);
    result("pclose", _pclose(stream));
    stream = _popen("two words \"quoted\"", "rb");
    dump("popen.binary", stream);
    result("pclose.binary", _pclose(stream));
    stream = _popen("cat", "w");
    result("popen.write", stream != NULL);
    fputs("first\nsecond\n", stream);
    result("pclose.write", _pclose(stream));
    stream = _popen("x", "q");
    result("popen.mode", stream == NULL);
    result("popen.errno", *_errno());
    result("pclose.other", _pclose(stdout));
    exit(42);
}
