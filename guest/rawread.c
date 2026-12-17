/* Owned direct legacy msvcrt _read observation fixture; not a golden.
 * Inputs b, t, w, c isolate binary, text, write-only and closed-fd cases.
 * The test uses only a normal file in its fresh working directory and
 * valid fixed-size buffers, including error cases. No system assets. */
#include "out.h"
#include "crt.h"

IMPORT int _read(int fd, void *buffer, unsigned int count);

static const char payload[] = {'A', '\r', '\n', 26, 0, 'B'};
static const char *const data_name = "sake-rawread-owned.bin";

static void fill(unsigned char *p) {
    for (unsigned int i = 0; i < 12; ++i) p[i] = 0xa5;
}

static DWORD untouched(const unsigned char *p, unsigned int start, unsigned int end) {
    for (unsigned int i = start; i < end; ++i) {
        if (p[i] != 0xa5) return 0;
    }
    return 1;
}

static DWORD bytes3(const unsigned char *p) {
    return ((DWORD)p[1] << 16) | ((DWORD)p[2] << 8) | p[3];
}

static int seed(void) {
    FILE *f = fopen(data_name, "wb");
    if (f == NULL) return 0;
    size_t wrote = fwrite(payload, 1, sizeof(payload), f);
    return fclose(f) == 0 && wrote == sizeof(payload);
}

static void probe_binary(FILE *f) {
    unsigned char p[12];
    int fd = _fileno(f);
    fill(p);
    line("b.zero", (DWORD)_read(fd, p + 1, 0));
    line("b.zero.untouched", untouched(p, 0, 12));
    fill(p);
    line("b.first", (DWORD)_read(fd, p + 1, 3));
    line("b.first.bytes", bytes3(p));
    line("b.first.bounds", untouched(p, 0, 1) && untouched(p, 4, 12));
    fill(p);
    line("b.second", (DWORD)_read(fd, p + 1, 8));
    line("b.second.bytes", bytes3(p));
    line("b.second.bounds", untouched(p, 0, 1) && untouched(p, 9, 12));
    fill(p);
    line("b.eof", (DWORD)_read(fd, p + 1, 8));
    line("b.eof.untouched", untouched(p, 0, 12));
}

static void probe_text(FILE *f) {
    unsigned char p[12];
    int fd = _fileno(f);
    fill(p);
    line("t.first", (DWORD)_read(fd, p + 1, 8));
    line("t.first.prefix", ((DWORD)p[1] << 8) | p[2]);
    line("t.first.bounds", untouched(p, 0, 1) && untouched(p, 9, 12));
    fill(p);
    line("t.eof", (DWORD)_read(fd, p + 1, 8));
    line("t.eof.untouched", untouched(p, 0, 12));
    int seek = fseek(f, 0, SEEK_SET);
    line("t.seek", (DWORD)seek);
    if (seek != 0) return;
    fill(p);
    line("t.again", (DWORD)_read(fd, p + 1, 3));
    line("t.again.prefix", ((DWORD)p[1] << 8) | p[2]);
    line("t.again.bounds", untouched(p, 0, 1) && untouched(p, 4, 12));
}

static void probe_error(int fd) {
    unsigned char p[12];
    fill(p);
    *_errno() = 0;
    const int n = _read(fd, p + 1, 3);
    const int err = *_errno();
    line("err.ret", (DWORD)n);
    line("err.errno", (DWORD)err);
    line("err.untouched", untouched(p, 0, 12));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    const char *cmd = GetCommandLineA();
    size_t n = length(cmd);
    while (n != 0 && (cmd[n - 1] == ' ' || cmd[n - 1] == '\t' || cmd[n - 1] == '"')) --n;
    const char c = n == 0 ? '\0' : cmd[n - 1];
    if (c != 'b' && c != 't' && c != 'w' && c != 'c') {
        ExitProcess(70);
        return;
    }
    line("rawread.case", (DWORD)c);
    if (!seed()) {
        ExitProcess(71);
        return;
    }
    const char *mode = c == 't' ? "rt" : (c == 'w' ? "wb" : "rb");
    FILE *f = fopen(c == 'w' ? "sake-rawread-write-only.bin" : data_name, mode);
    if (f == NULL) {
        ExitProcess(72);
        return;
    }
    int fd = _fileno(f);
    if (fd < 3) {
        ExitProcess(73);
        return;
    }
    if (c == 'b') {
        probe_binary(f);
    } else if (c == 't') {
        probe_text(f);
    } else if (c == 'w') {
        probe_error(fd);
    } else if (fclose(f) == 0) {
        /* No other fd operation occurs before the read of the closed fd. */
        f = NULL;
        probe_error(fd);
    } else {
        ExitProcess(74);
        return;
    }
    if (f != NULL && fclose(f) != 0) {
        ExitProcess(75);
        return;
    }
    put("rawread: complete\r\n");
    ExitProcess(42);
}
