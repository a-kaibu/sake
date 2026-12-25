/*
 * 子プロセスへのハンドルの継承のゲスト (kernel32 の CreateProcessA のアプリケーションの名前・継承・STARTUPINFO の標準
 * ハンドル)。同じ実行ファイルを引数 "child <番号> <継承しないハンドルの値>" で子として起こす。子は調べた結果を
 * 終了コードと、渡されたパイプへ書くバイトで返す。
 *
 * 親の行:
 * - inherit.*: 継承の印のあるパイプと無いパイプを持ち、継承を真にして起こす。子は印のある側の値へ書き、印の無い側の値へ
 *   書けるかを調べる。
 * - std.*: STARTF_USESTDHANDLES でパイプを子の標準入出力にする。子は標準入力を読んで標準出力と標準エラーへ写し、
 *   GetStdHandle の値が渡した値と同じかを終了コードに入れる。
 * - noinherit.*: 継承を偽にして、継承の印のあるパイプの値を子に渡す。
 * - name.*: アプリケーションの名前を渡し、コマンド行の先頭の語が実行ファイルでない起こし方と、無い名前。
 *
 * sake と Windows 実機で標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct {
    DWORD cb;
    LPCSTR reserved;
    LPCSTR desktop;
    LPCSTR title;
    DWORD x, y, x_size, y_size, x_chars, y_chars, fill, flags;
    unsigned short show, reserved2;
    unsigned char *reserved3;
    HANDLE input, output, error;
} STARTUPINFOA;

typedef struct {
    HANDLE process;
    HANDLE thread;
    DWORD process_id;
    DWORD thread_id;
} PROCESS_INFORMATION;

typedef struct {
    DWORD length;
    LPVOID descriptor;
    BOOL inherit;
} SECURITY_ATTRIBUTES;

#define USESTDHANDLES 0x100u
#define FLAG_INHERIT 1u

IMPORT BOOL WINAPI CreateProcessA(LPCSTR application, char *command, LPVOID process_security, LPVOID thread_security,
                                  BOOL inherit, DWORD flags, LPVOID environment, LPCSTR directory, STARTUPINFOA *startup,
                                  PROCESS_INFORMATION *information);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);
IMPORT BOOL WINAPI CreatePipe(HANDLE *read, HANDLE *write, SECURITY_ATTRIBUTES *attributes, DWORD size);
IMPORT BOOL WINAPI SetHandleInformation(HANDLE handle, DWORD mask, DWORD flags);
IMPORT BOOL WINAPI GetHandleInformation(HANDLE handle, DWORD *flags);
IMPORT DWORD WINAPI GetFileType(HANDLE handle);

static char self[260];
static char command[400];

static DWORD length_of(const char *text) {
    DWORD n = 0;
    while (text[n] != 0) {
        n++;
    }
    return n;
}

static char *append(char *to, const char *from) {
    while (*from != 0) {
        *to++ = *from++;
    }
    *to = 0;
    return to;
}

static char *append_number(char *to, DWORD value) {
    char digits[12];
    int n = 0;
    do {
        digits[n++] = (char)('0' + value % 10);
        value /= 10;
    } while (value != 0);
    while (n > 0) {
        *to++ = digits[--n];
    }
    *to = 0;
    return to;
}

static const char *word(const char *text, DWORD *value) {
    while (*text == ' ') {
        text++;
    }
    *value = 0;
    while (*text >= '0' && *text <= '9') {
        *value = *value * 10 + (DWORD)(*text++ - '0');
    }
    return text;
}

/* 子: mode 0 は handle へ "ok" を書き、other への書き込みの結果を終了コードに入れる。mode 1 は標準入力を写す。 */
static void child(const char *arguments) {
    DWORD mode, handle, other, done = 0;
    DWORD code = 0;
    arguments = word(arguments, &mode);
    arguments = word(arguments, &handle);
    word(arguments, &other);
    if (mode == 0) {
        /* 起こした直後の最後のエラーは決まっていない (Windows 実機は 0xBB が残る)。 */
        SetLastError(0);
        code |= WriteFile((HANDLE)handle, "ok", 2, &done, NULL) ? 1u : 0u;
        code |= (GetLastError() & 0xFFFu) << 8;
        SetLastError(0);
        code |= WriteFile((HANDLE)other, "no", 2, &done, NULL) ? 2u : 0u;
        code |= (GetLastError() & 0xFFFu) << 20;
    } else {
        char bytes[64];
        DWORD got = 0;
        HANDLE input = GetStdHandle((DWORD)-10);
        HANDLE output = GetStdHandle(STD_OUTPUT_HANDLE);
        HANDLE error = GetStdHandle(STD_ERROR_HANDLE);
        code |= (DWORD)input == handle ? 1u : 0u;
        code |= (DWORD)output == other ? 2u : 0u;
        code |= GetFileType(input) << 8;
        code |= GetFileType(output) << 16;
        while (ReadFile(input, bytes, sizeof(bytes), &got, NULL) && got != 0) {
            WriteFile(output, bytes, got, &done, NULL);
            WriteFile(error, "!", 1, &done, NULL);
        }
        code |= (GetLastError() & 0xFFu) << 24;
    }
    ExitProcess(code);
}

static void drain(const char *name, HANDLE read) {
    char bytes[65];
    DWORD got = 0;
    DWORD total = 0;
    put(name);
    put("=");
    while (ReadFile(read, bytes, sizeof(bytes) - 1, &got, NULL) && got != 0) {
        bytes[got] = 0;
        put(bytes);
        total += got;
    }
    put("\r\n");
    put(name);
    line(".length", total);
    put(name);
    line(".error", GetLastError());
}

/* 子を起こして終わりを待ち、終了コードを書く。起こせなければエラーを書く。 */
static BOOL run(const char *name, LPCSTR application, BOOL inherit, STARTUPINFOA *startup, HANDLE *held, int held_count) {
    PROCESS_INFORMATION made;
    DWORD code = 0;
    BOOL started;
    int i;
    SetLastError(0);
    started = CreateProcessA(application, command, NULL, NULL, inherit, 0, NULL, NULL, startup, &made);
    put(name);
    line(".started", (DWORD)started);
    put(name);
    line(".error", GetLastError());
    /* 子に渡した端は親で閉じる (読む側が終わりを知る)。 */
    for (i = 0; i < held_count; i++) {
        CloseHandle(held[i]);
    }
    if (!started) {
        return FALSE;
    }
    WaitForSingleObject(made.process, INFINITE);
    GetExitCodeProcess(made.process, &code);
    put(name);
    line(".exit", code);
    CloseHandle(made.thread);
    CloseHandle(made.process);
    return TRUE;
}

static void compose(DWORD mode, DWORD handle, DWORD other) {
    char *end = append(command, "\"");
    end = append(end, self);
    end = append(end, "\" child ");
    end = append_number(end, mode);
    end = append(end, " ");
    end = append_number(end, handle);
    end = append(end, " ");
    append_number(end, other);
}

static void inherited(const char *name, BOOL inherit) {
    SECURITY_ATTRIBUTES attributes = {sizeof(SECURITY_ATTRIBUTES), NULL, TRUE};
    STARTUPINFOA startup = {0};
    startup.cb = sizeof(STARTUPINFOA);
    HANDLE read, write, hidden_read, hidden_write;
    DWORD flags = 0;
    CreatePipe(&read, &write, &attributes, 0);
    CreatePipe(&hidden_read, &hidden_write, NULL, 0);
    GetHandleInformation(write, &flags);
    put(name);
    line(".flags.given", flags);
    GetHandleInformation(hidden_write, &flags);
    put(name);
    line(".flags.hidden", flags);
    compose(0, (DWORD)write, (DWORD)hidden_write);
    run(name, NULL, inherit, &startup, &write, 1);
    CloseHandle(hidden_write);
    drain(name, read);
    CloseHandle(read);
    CloseHandle(hidden_read);
}

static void standard(const char *name, BOOL inherit, LPCSTR application) {
    SECURITY_ATTRIBUTES attributes = {sizeof(SECURITY_ATTRIBUTES), NULL, TRUE};
    STARTUPINFOA startup = {0};
    startup.cb = sizeof(STARTUPINFOA);
    HANDLE in_read, in_write, out_read, out_write, held[2];
    DWORD done = 0;
    CreatePipe(&in_read, &in_write, &attributes, 0);
    CreatePipe(&out_read, &out_write, &attributes, 0);
    SetHandleInformation(in_write, FLAG_INHERIT, 0);
    SetHandleInformation(out_read, FLAG_INHERIT, 0);
    GetHandleInformation(in_write, &done);
    put(name);
    line(".flags.cleared", done);
    done = 0;
    startup.flags = USESTDHANDLES;
    startup.input = in_read;
    startup.output = out_write;
    startup.error = out_write;
    compose(1, (DWORD)in_read, (DWORD)out_write);
    WriteFile(in_write, "abc", 3, &done, NULL);
    CloseHandle(in_write);
    held[0] = in_read;
    held[1] = out_write;
    run(name, application, inherit, &startup, held, 2);
    drain(name, out_read);
    CloseHandle(out_read);
}

void entry(void) {
    const char *line_of_command = GetCommandLineA();
    const char *found = line_of_command;
    STARTUPINFOA startup = {0};
    startup.cb = sizeof(STARTUPINFOA);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    while (*found != 0 && !(found[0] == 'c' && found[1] == 'h' && found[2] == 'i' && found[3] == 'l' && found[4] == 'd' &&
                            found[5] == ' ')) {
        found++;
    }
    if (*found != 0) {
        child(found + 6);
    }
    GetModuleFileNameA(NULL, self, sizeof(self));
    inherited("inherit", TRUE);
    standard("std", TRUE, NULL);
    standard("named", TRUE, self);
    inherited("noinherit", FALSE);
    command[0] = 'x';
    command[1] = 0;
    run("name.missing", "nothing.exe", FALSE, &startup, NULL, 0);
    put("name.length");
    line("", length_of(command));
    ExitProcess(42);
}
