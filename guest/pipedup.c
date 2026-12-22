/*
 * パイプの端と NUL を写した (DuplicateHandle) ときの数え方と、それらへの GetFileInformationByHandle・GetFileTime・CancelIo。
 *
 * - 端の写しは同じ端を指し、元を閉じても、全ての写しを閉じるまで相手には開いて見える。
 * - 番号 (index_low) は実行のたびに変わるので、二つの間で同じかだけを書く。
 * - 情報の行は答えと最後のエラーと、変わらない欄 (属性、時刻が 0 か、長さ、リンクの数)。
 */
#include "out.h"

typedef struct {
    DWORD attributes;
    DWORD creation[2];
    DWORD access[2];
    DWORD write[2];
    DWORD volume;
    DWORD size_high;
    DWORD size_low;
    DWORD links;
    DWORD index_high;
    DWORD index_low;
} INFORMATION;

IMPORT BOOL WINAPI CreatePipe(HANDLE *read, HANDLE *write, void *attributes, DWORD size);
IMPORT BOOL WINAPI PeekNamedPipe(HANDLE pipe, void *buffer, DWORD size, DWORD *read, DWORD *available, DWORD *left);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT BOOL WINAPI DuplicateHandle(HANDLE from_process, HANDLE source, HANDLE to_process, HANDLE *target, DWORD access, BOOL inherit, DWORD options);
IMPORT BOOL WINAPI GetFileInformationByHandle(HANDLE file, INFORMATION *info);
IMPORT BOOL WINAPI GetFileTime(HANDLE file, DWORD *creation, DWORD *access, DWORD *write);
IMPORT BOOL WINAPI CancelIo(HANDLE file);

#define MARK 1234u
#define FILL 0xA5A5A5A5u

static void say(const char *name, BOOL answer, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put(" result=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(error);
    put(" value=");
    put_hex(value);
    put("\r\n");
}

static HANDLE copy(const char *name, HANDLE source, DWORD options) {
    HANDLE target = NULL;
    BOOL answer;
    SetLastError(MARK);
    answer = DuplicateHandle(GetCurrentProcess(), source, GetCurrentProcess(), &target, 0, FALSE, options);
    say(name, answer, GetFileType(target) == GetFileType(source) || (options & 1u) != 0);
    return target;
}

static void shut(const char *name, HANDLE handle) {
    BOOL answer;
    SetLastError(MARK);
    answer = CloseHandle(handle);
    say(name, answer, 0);
}

static void send(const char *name, HANDLE pipe, const char *text, DWORD len) {
    DWORD count = 0x77;
    BOOL answer;
    SetLastError(MARK);
    answer = WriteFile(pipe, text, len, &count, NULL);
    say(name, answer, count);
}

static void take(const char *name, HANDLE pipe) {
    static char into[16];
    DWORD count = 0x77;
    BOOL answer;
    SetLastError(MARK);
    answer = ReadFile(pipe, into, 2, &count, NULL);
    say(name, answer, count);
}

static void peek(const char *name, HANDLE pipe) {
    DWORD available = 0x77;
    BOOL answer;
    SetLastError(MARK);
    answer = PeekNamedPipe(pipe, NULL, 0, NULL, &available, NULL);
    say(name, answer, available);
}

static DWORD info(const char *name, HANDLE file) {
    INFORMATION data;
    DWORD i, times[6], zero;
    BOOL answer;
    for (i = 0; i < sizeof data / 4; i++) {
        ((DWORD *)&data)[i] = FILL;
    }
    for (i = 0; i < 6; i++) {
        times[i] = FILL;
    }
    put(name);
    SetLastError(MARK);
    answer = GetFileInformationByHandle(file, &data);
    say(".info", answer, data.attributes);
    put(name);
    put(".fields");
    zero = 1;
    for (i = 0; i < 2; i++) {
        zero &= data.creation[i] == 0 && data.access[i] == 0 && data.write[i] == 0;
    }
    put(" times_zero=");
    put_hex(zero);
    put(" volume=");
    put_hex(data.volume);
    put(" size=");
    put_hex(data.size_high);
    put(",");
    put_hex(data.size_low);
    put(" links=");
    put_hex(data.links);
    put(" index_high=");
    put_hex(data.index_high);
    put(" index_low_zero=");
    put_hex(data.index_low == 0);
    put("\r\n");
    put(name);
    SetLastError(MARK);
    answer = GetFileTime(file, times, &times[2], &times[4]);
    say(".time", answer, 0);
    put(name);
    put(".times");
    for (i = 0; i < 6; i++) {
        put(" ");
        put_hex(times[i]);
    }
    put("\r\n");
    put(name);
    SetLastError(MARK);
    answer = CancelIo(file);
    say(".cancel", answer, 0);
    return data.index_low;
}

void entry(void) {
    HANDLE read, write, second, third, nul;
    DWORD of_read, of_write, of_copy;
    out = GetStdHandle(STD_OUTPUT_HANDLE);

    CreatePipe(&read, &write, NULL, 0);
    second = copy("write.copy", write, 2);
    shut("write.close", write);
    peek("write.one_left", read);
    send("write.by_copy", second, "abcd", 4);
    take("read.first", read);
    third = copy("read.copy", read, 2);
    shut("read.close", read);
    take("read.by_copy", third);
    second = copy("write.move", second, 3);
    peek("write.moved", third);
    info("pipe.read", third);
    info("pipe.write", second);
    read = copy("read.move", third, 3);
    send("write.after_move", second, "ef", 2);
    shut("write.last", second);
    take("read.rest", read);
    take("read.broken", read);
    shut("read.last", read);

    CreatePipe(&read, &write, NULL, 0);
    third = copy("read2.copy", read, 2);
    send("write2.unread", write, "mno", 3);
    of_read = info("pipe2.read", read);
    of_copy = info("pipe2.copy", third);
    of_write = info("pipe2.write", write);
    line("index.copy_same", of_read == of_copy);
    line("index.ends_same", of_read == of_write);
    second = NULL;
    nul = NULL;
    CreatePipe(&second, &nul, NULL, 0);
    line("index.pipes_same", info("pipe3.read", second) == of_read);
    shut("pipe3.write.close", nul);
    info("pipe3.broken", second);
    shut("pipe3.read.close", second);
    shut("read2.close", read);
    send("write2.one_left", write, "gh", 2);
    shut("read2.last", third);
    send("write2.none", write, "ij", 2);
    shut("write2.close", write);

    nul = CreateFileA("NUL", 0xC0000000u, 3, NULL, 3, 0, NULL);
    second = copy("nul.copy", nul, 2);
    shut("nul.close", nul);
    send("nul.write", second, "kl", 2);
    take("nul.read", second);
    info("nul", second);
    shut("nul.last", second);
    put("pipedup: end\r\n");
    ExitProcess(42);
}
