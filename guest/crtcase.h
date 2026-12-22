/*
 * C ランタイムの関数を、行ごとに新しいスレッドで一度だけ呼ぶ部品 (row.h と crt.h の後に取り込む)。
 *
 * `行=答え errno` (答えのポインタは NULL なら 0、他は `p`)。例外なら `行 raise=例外の番号` でスレッドを終える。
 * 引数の誤りの知らせ (OutputDebugStringA) は `debug:<文>` と書いて続ける。
 */
#ifndef SAKE_GUEST_CRTCASE_H
#define SAKE_GUEST_CRTCASE_H

typedef struct {
    DWORD code;
    DWORD flags;
    void *next;
    void *address;
    DWORD count;
    DWORD information[15];
} ExceptionRecord;
typedef struct {
    ExceptionRecord *record;
    void *context;
} ExceptionPointers;

IMPORT void *WINAPI AddVectoredExceptionHandler(DWORD first, long(WINAPI *handler)(ExceptionPointers *));
IMPORT __declspec(noreturn) void WINAPI ExitThread(DWORD code);

/* 行の答えがポインタか。 */
static int pointer;

static inline DWORD given(const void *got) {
    pointer = got != NULL;
    return 0;
}

/* 札と、呼び出し。 */
typedef struct Case {
    const char *label;
    DWORD (*call)(void);
} Case;

#define ROW(name, call) static DWORD name(void) { return (DWORD)(call); }
#define NAMED(name) {#name, name}

static long WINAPI raised(ExceptionPointers *pointers) {
    if (pointers->record->code == 0x40010006u) {
        const char *message = (const char *)pointers->record->information[1];
        add_text(" debug:");
        for (; *message != 0; message++) {
            add(*message == '\n' ? '/' : *message);
        }
        return 0;
    }
    add_text(" raise=");
    add_number(pointers->record->code);
    finish();
    ExitThread(1);
}

static DWORD WINAPI worker(LPVOID argument) {
    const Case *row_case = argument;
    DWORD got;
    add_text(row_case->label);
    *_errno() = 99;
    SetLastError(MARK);
    pointer = 0;
    got = row_case->call();
    {
        DWORD error = GetLastError();
        add('=');
        if (pointer) {
            add('p');
        } else {
            add_number(got);
        }
        add_error(error);
    }
    if (*_errno() != 99) {
        add_text(" errno ");
        add_number((DWORD)*_errno());
    }
    finish();
    return 0;
}

/* 全ての行を順に呼ぶ。 */
static inline void run_cases(const Case *cases, DWORD count) {
    DWORD at;
    AddVectoredExceptionHandler(1, raised);
    for (at = 0; at < count; at++) {
        HANDLE thread = CreateThread(NULL, 0, worker, (void *)&cases[at], 0, NULL);
        WaitForSingleObject(thread, 0xFFFFFFFFu);
        CloseHandle(thread);
    }
}

#endif
