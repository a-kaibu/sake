/*
 * 名前の付いた写像を二つのプロセスで使うこと (kernel32 の CreateFileMappingA・OpenFileMappingA・MapViewOfFile)。同じ実行
 * ファイルを引数 "child" で子として起こす。子は答えを写像 "report" の見え方へ書き、親がそれを書き出す。
 *
 * - seen・back: 親の書いた値を子が読み、子の書いた値を親が読む。
 * - open.*: 開く権利の組と、そのハンドルが許す見え方。
 * - again: 同じ名前の写像を子が作るとき。
 * - copy.*: 書くまで共有する見え方に子が書いた値は、親にも子の他の見え方にも見えない。
 * - reserve.*: SEC_RESERVE の写像のページを子が確定すると、親の見え方にも確定したページが見える。逆も。
 * - kept・view・orphan: 子がハンドルも見え方も閉じずに終わった後の、親がハンドルを持つ写像・親が見え方だけを持つ写像・
 *   誰も持たない写像。
 * - parent: 親が閉じた写像を、子が持つ間と、子の終わった後に開く。
 */
#include "mapview.h"

typedef struct {
    DWORD cb;
    DWORD unused[16];
} STARTUPINFOA;

typedef struct {
    HANDLE process;
    HANDLE thread;
    DWORD process_id;
    DWORD thread_id;
} PROCESS_INFORMATION;

IMPORT BOOL WINAPI CreateProcessA(LPCSTR application, char *command, LPVOID process_security, LPVOID thread_security,
                                  BOOL inherit, DWORD flags, LPVOID environment, LPCSTR directory, STARTUPINFOA *startup,
                                  PROCESS_INFORMATION *information);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);
IMPORT HANDLE WINAPI OpenEventA(DWORD access, BOOL inherit, LPCSTR name);

#define EVENT_ALL_ACCESS 0x1F0003u
#define READY "sake.sharemap.ready"
#define GO "sake.sharemap.go"
#define REPORT "sake.sharemap.report"
#define RESERVE "sake.sharemap.reserve"
#define PARENT "sake.sharemap.parent"
#define KEPT "sake.sharemap.kept"
#define VIEW "sake.sharemap.view"
#define ORPHAN "sake.sharemap.orphan"
#define WAIT 20000
#define NOTES 0x400u
#define NOTE_COUNT 200u

static char self[260];
static char command[300];

/* 子の答えを書く先 (写像 "report" の見え方の NOTES バイト目から、数・値の並び)。 */
static volatile DWORD *notes;

static void note(DWORD value) {
    DWORD at = notes[0];
    if (at < NOTE_COUNT) {
        notes[1 + at] = value;
        notes[0] = at + 1;
    }
}

/* 見え方を置いて、成否と最後のエラーと権限を書き、外す。 */
static void note_view(HANDLE mapping, DWORD access) {
    Info info = {0};
    LPVOID base;
    SetLastError(MARK);
    base = MapViewOfFile(mapping, access, 0, 0, 0);
    note(base != NULL ? 1u : 0u);
    note(GetLastError());
    if (base != NULL) {
        VirtualQuery(base, &info, sizeof info);
        UnmapViewOfFile(base);
    }
    note(info.protect);
}

/* 権利 `access` で開いて、三つの見え方を試す。 */
static void note_rights(DWORD access) {
    HANDLE opened;
    SetLastError(MARK);
    opened = OpenFileMappingA(access, FALSE, REPORT);
    note(opened != NULL ? 1u : 0u);
    note(GetLastError());
    note_view(opened, FILE_MAP_READ);
    note_view(opened, FILE_MAP_WRITE);
    note_view(opened, FILE_MAP_COPY);
    CloseHandle(opened);
}

static void note_page(DWORD address) {
    Info info = {0};
    VirtualQuery((const void *)address, &info, sizeof info);
    note(info.size);
    note(info.state);
    note(info.protect);
    note(info.allocation_protect);
}

/* 新しい写像を作って値を書き、見え方もハンドルも閉じない。 */
static void leave(LPCSTR name, DWORD value) {
    HANDLE made = CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, PAGE_READWRITE, 0, PAGE, name);
    volatile DWORD *shown = (volatile DWORD *)MapViewOfFile(made, FILE_MAP_WRITE, 0, 0, 0);
    shown[0] = value;
}

static void child(void) {
    HANDLE ready = OpenEventA(EVENT_ALL_ACCESS, FALSE, READY);
    HANDLE go = OpenEventA(EVENT_ALL_ACCESS, FALSE, GO);
    HANDLE report = OpenFileMappingA(FILE_MAP_ALL_ACCESS, FALSE, REPORT);
    volatile DWORD *shared = (volatile DWORD *)MapViewOfFile(report, FILE_MAP_WRITE, 0, 0, 0);
    volatile DWORD *copy;
    HANDLE again;
    HANDLE reserve;
    DWORD at;
    if (shared == NULL) {
        ExitProcess(1);
    }
    notes = shared + NOTES / 4;
    note(shared[0]);
    shared[1] = 0x22222222u;

    note_rights(FILE_MAP_WRITE);
    note_rights(FILE_MAP_READ | FILE_MAP_WRITE);

    SetLastError(MARK);
    again = CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, PAGE_READWRITE, 0, PAGE, REPORT);
    note(again != NULL ? 1u : 0u);
    note(GetLastError());
    CloseHandle(again);

    copy = (volatile DWORD *)MapViewOfFile(report, FILE_MAP_COPY, 0, 0, 0);
    note(copy[0]);
    copy[0] = 0x33333333u;
    note(copy[0]);
    note(shared[0]);

    reserve = OpenFileMappingA(FILE_MAP_ALL_ACCESS, FALSE, RESERVE);
    at = (DWORD)MapViewOfFile(reserve, FILE_MAP_WRITE, 0, 0, 0);
    note_page(at);
    note(VirtualAlloc((LPVOID)(at + PAGE), PAGE, MEM_COMMIT, PAGE_READWRITE) == (LPVOID)(at + PAGE) ? 1u : 0u);
    *(volatile DWORD *)(at + PAGE) = 0x44444444u;
    note_page(at + PAGE);

    OpenFileMappingA(FILE_MAP_READ, FALSE, PARENT);
    leave(KEPT, 0x55555555u);
    leave(VIEW, 0x66666666u);
    leave(ORPHAN, 0x77777777u);
    SetEvent(ready);
    WaitForSingleObject(go, WAIT);

    /* 親が確定したページと、親が後から書いた値。 */
    note_page(at + 3 * PAGE);
    note(*(volatile DWORD *)(at + 3 * PAGE));
    note(shared[2]);
    ExitProcess(7);
}

/* コマンドラインの最後が " child" か。 */
static BOOL is_child(const char *text) {
    const char *word = " child";
    DWORD end = length(text);
    DWORD i;
    if (end < 6) {
        return FALSE;
    }
    for (i = 0; i < 6; i++) {
        if (text[end - 6 + i] != word[i]) {
            return FALSE;
        }
    }
    return TRUE;
}

static void append(DWORD *at, const char *text) {
    DWORD i;
    for (i = 0; text[i] != 0; i++) {
        command[(*at)++] = text[i];
    }
    command[*at] = 0;
}

/* 子の答えの次の値。 */
static DWORD next_note;

static void show(const char *name) {
    line(name, next_note < notes[0] ? notes[1 + next_note] : 0xFFFFFFFFu);
    next_note++;
}

static void show_view(const char *name) {
    put(name);
    put(":\r\n");
    show("  ok");
    show("  error");
    show("  protect");
}

static void show_page(const char *name) {
    put(name);
    put(":\r\n");
    show("  size");
    show("  state");
    show("  protect");
    show("  allocation_protect");
}

/* 開けるかを書き、開けたら値を書いて閉じる。 */
static void try_open(const char *name, LPCSTR object) {
    HANDLE opened;
    SetLastError(MARK);
    opened = OpenFileMappingA(FILE_MAP_READ, FALSE, object);
    put(name);
    put(":\r\n");
    line("  ok", opened != NULL ? 1u : 0u);
    line("  error", GetLastError());
    if (opened != NULL) {
        volatile DWORD *shown = (volatile DWORD *)MapViewOfFile(opened, FILE_MAP_READ, 0, 0, 0);
        line("  value", shown[0]);
        UnmapViewOfFile((LPCVOID)shown);
        CloseHandle(opened);
    }
}

void entry(void) {
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION info = {0};
    volatile DWORD *shared;
    volatile DWORD *kept;
    volatile DWORD *viewed;
    HANDLE ready;
    HANDLE go;
    HANDLE report;
    HANDLE reserve;
    HANDLE parent;
    HANDLE kept_handle;
    HANDLE viewed_handle;
    DWORD held;
    DWORD at = 0;
    DWORD code = 0;
    if (is_child(GetCommandLineA())) {
        child();
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sharemap: start\r\n");
    ready = CreateEventA(NULL, TRUE, FALSE, READY);
    go = CreateEventA(NULL, TRUE, FALSE, GO);
    report = create("report", INVALID_HANDLE_VALUE, PAGE_READWRITE, 0, PAGE, REPORT);
    reserve = create("reserve", INVALID_HANDLE_VALUE, PAGE_READWRITE | SEC_RESERVE, 0, 4 * PAGE, RESERVE);
    parent = create("parent", INVALID_HANDLE_VALUE, PAGE_READWRITE, 0, PAGE, PARENT);
    shared = (volatile DWORD *)MapViewOfFile(report, FILE_MAP_WRITE, 0, 0, 0);
    held = (DWORD)MapViewOfFile(reserve, FILE_MAP_WRITE, 0, 0, 0);
    shared[0] = 0x11111111u;

    GetModuleFileNameA(NULL, self, sizeof self);
    append(&at, "\"");
    append(&at, self);
    append(&at, "\" child");
    startup.cb = sizeof startup;
    line("process", (DWORD)CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &info));
    line("ready", WaitForSingleObject(ready, WAIT));

    line("first.after_copy", shared[0]);
    line("back", shared[1]);
    query("reserve.first", held, held);
    query("reserve.by_child", held, held + PAGE);
    line("reserve.value", *(volatile DWORD *)(held + PAGE));
    CloseHandle(parent);
    try_open("parent.held_by_child", PARENT);
    kept_handle = OpenFileMappingA(FILE_MAP_ALL_ACCESS, FALSE, KEPT);
    kept = (volatile DWORD *)MapViewOfFile(kept_handle, FILE_MAP_WRITE, 0, 0, 0);
    viewed_handle = OpenFileMappingA(FILE_MAP_ALL_ACCESS, FALSE, VIEW);
    viewed = (volatile DWORD *)MapViewOfFile(viewed_handle, FILE_MAP_WRITE, 0, 0, 0);
    line("kept.value", kept[0]);
    line("view.value", viewed[0]);
    CloseHandle(viewed_handle);
    try_open("view.child_alive", VIEW);
    try_open("orphan.child_alive", ORPHAN);
    line("commit", VirtualAlloc((LPVOID)(held + 3 * PAGE), PAGE, MEM_COMMIT, PAGE_READWRITE) == (LPVOID)(held + 3 * PAGE) ? 1u : 0u);
    *(volatile DWORD *)(held + 3 * PAGE) = 0x88888888u;
    shared[2] = 0x99999999u;
    SetEvent(go);
    line("exit", WaitForSingleObject(info.process, WAIT));
    GetExitCodeProcess(info.process, &code);
    line("exit.code", code);

    notes = shared + NOTES / 4;
    line("notes", notes[0]);
    show("seen");
    put("open.write:\r\n");
    show("  ok");
    show("  error");
    show_view("open.write.view_read");
    show_view("open.write.view_write");
    show_view("open.write.view_copy");
    put("open.read_write:\r\n");
    show("  ok");
    show("  error");
    show_view("open.read_write.view_read");
    show_view("open.read_write.view_write");
    show_view("open.read_write.view_copy");
    put("again:\r\n");
    show("  ok");
    show("  error");
    show("copy.before");
    show("copy.after");
    show("copy.shared");
    show_page("child.reserve.first");
    show("child.reserve.commit");
    show_page("child.reserve.committed");
    show_page("child.reserve.by_parent");
    show("child.reserve.value");
    show("child.later");

    line("kept.after", kept[0]);
    kept[0] = 0xAAAAAAAAu;
    try_open("kept.open", KEPT);
    line("view.after", viewed[0]);
    try_open("view.open", VIEW);
    try_open("orphan.open", ORPHAN);
    try_open("parent.open", PARENT);
    query("reserve.after", held, held + PAGE);
    line("reserve.after.value", *(volatile DWORD *)(held + PAGE));
    unmap("view.unmap", (DWORD)viewed);
    unmap("kept.unmap", (DWORD)kept);
    close("kept.close", kept_handle);
    try_open("kept.gone", KEPT);
    put("sharemap: end\r\n");
    ExitProcess(42);
}
