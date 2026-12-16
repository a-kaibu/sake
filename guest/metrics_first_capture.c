/*
 * First GetSystemMetrics observations, not a model or an application replay.
 * The same PE runs in fresh processes with argument 0, 1, or 3: how many
 * successful buffered LoadStringW calls precede the first metric. No window,
 * focus, display or DPI calls. Capture each LastError before any logging.
 */
#include "out.h"

IMPORT HANDLE WINAPI GetModuleHandleW(const unsigned short *name);
IMPORT int WINAPI LoadStringW(HANDLE instance, unsigned int id, unsigned short *buffer, int capacity);
IMPORT int WINAPI GetSystemMetrics(int index);

#define SM_CYCAPTION 4
#define SM_CXSIZE 0x1e
#define MARK 1234u

typedef struct {
    int pixels;
    DWORD error;
} Sample;

static int prelude_count(void) {
    /* The capture launcher supplies exactly one fixed ASCII digit argument. */
    const char *command = GetCommandLineA();
    DWORD n = length(command);
    if (n < 2 || command[n - 2] != ' ') {
        return -1;
    }
    switch (command[n - 1]) {
    case '0': return 0;
    case '1': return 1;
    case '3': return 3;
    default: return -1;
    }
}

static BOOL read_strings(HANDLE module, int count) {
    static const unsigned int ids[] = {20u, 21u, 22u};
    static const int lengths[] = {6, 6, 7};
    if (module == NULL) {
        return FALSE;
    }
    for (int i = 0; i < count; ++i) {
        unsigned short buffer[32];
        buffer[lengths[i]] = 0xffffu;
        const int got = LoadStringW(module, ids[i], buffer, 32);
        if (got != lengths[i] || buffer[lengths[i]] != 0) {
            return FALSE;
        }
    }
    return TRUE;
}

static Sample sample(int index) {
    Sample row;
    SetLastError(MARK);
    row.pixels = GetSystemMetrics(index);
    row.error = GetLastError();
    return row;
}

void entry(void) {
    const int count = prelude_count();
    HANDLE module = GetModuleHandleW(NULL);
    if (count < 0 || !read_strings(module, count)) {
        ExitProcess(21);
        return;
    }
    const Sample caption_first = sample(SM_CYCAPTION);
    const Sample caption_repeat = sample(SM_CYCAPTION);
    const Sample size_first = sample(SM_CXSIZE);
    const Sample size_repeat = sample(SM_CXSIZE);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("prelude", (DWORD)count);
    line("caption_first.pixels", (DWORD)caption_first.pixels);
    line("caption_first.last_error", caption_first.error);
    line("caption_repeat.pixels", (DWORD)caption_repeat.pixels);
    line("caption_repeat.last_error", caption_repeat.error);
    line("size_first.pixels", (DWORD)size_first.pixels);
    line("size_first.last_error", size_first.error);
    line("size_repeat.pixels", (DWORD)size_repeat.pixels);
    line("size_repeat.last_error", size_repeat.error);
    ExitProcess(42);
}
