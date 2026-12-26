#include "out.h"

/* CreateRemoteThread と CreateRemoteThreadEx を、自分のプロセスのハンドルと、違うハンドルと、権利の足りないハンドルで呼ぶ。 */

typedef DWORD (WINAPI *START)(void *);
IMPORT HANDLE WINAPI CreateRemoteThread(HANDLE process, void *security, DWORD stack, START start, void *parameter, DWORD flags, DWORD *id);
IMPORT HANDLE WINAPI CreateRemoteThreadEx(HANDLE process, void *security, DWORD stack, START start, void *parameter, DWORD flags, void *attributes, DWORD *id);
IMPORT HANDLE WINAPI OpenProcess(DWORD access, BOOL inherit, DWORD id);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT DWORD WINAPI GetCurrentThreadId(void);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT HANDLE WINAPI CreateEventA(void *security, BOOL manual, BOOL initial, const char *name);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);
IMPORT BOOL WINAPI GetExitCodeThread(HANDLE thread, DWORD *code);
IMPORT DWORD WINAPI ResumeThread(HANDLE thread);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);

#define CREATE_THREAD 0x0002u
#define VM_OPERATION 0x0008u
#define VM_READ 0x0010u
#define VM_WRITE 0x0020u
#define QUERY_INFORMATION 0x0400u
#define QUERY_LIMITED 0x1000u
#define NEEDED (CREATE_THREAD | VM_OPERATION | VM_READ | VM_WRITE | QUERY_INFORMATION)

static DWORD seen_id;

static DWORD WINAPI next(void *parameter) {
    seen_id = GetCurrentThreadId();
    return (DWORD)parameter + 1;
}

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

/* 作れたら、走らせて終了コードと ID を確かめる。 */
static void finish(HANDLE thread, DWORD id, BOOL suspended) {
    DWORD code = 0;
    if (thread == NULL) {
        line("  id.untouched", id == 0xCCCCCCCCu);
        return;
    }
    if (suspended) {
        line("  waiting", WaitForSingleObject(thread, 0));
        line("  resumed", ResumeThread(thread));
    }
    line("  wait", WaitForSingleObject(thread, 5000));
    GetExitCodeThread(thread, &code);
    line("  code", code);
    line("  id", id == seen_id);
    CloseHandle(thread);
}

static void call(const char *name, HANDLE process, DWORD flags) {
    DWORD id = 0xCCCCCCCCu;
    HANDLE thread;
    SetLastError(1234u);
    thread = CreateRemoteThread(process, NULL, 0, next, (void *)41, flags, &id);
    result(name, thread != NULL);
    finish(thread, id, flags == 4);
}

static void extended(const char *name, HANDLE process, DWORD flags) {
    DWORD id = 0xCCCCCCCCu;
    HANDLE thread;
    SetLastError(1234u);
    thread = CreateRemoteThreadEx(process, NULL, 0, next, (void *)99, flags, NULL, &id);
    result(name, thread != NULL);
    finish(thread, id, flags == 4);
}

static void opened(const char *name, DWORD access) {
    HANDLE process = OpenProcess(access, 0, GetCurrentProcessId());
    call(name, process, 0);
    CloseHandle(process);
}

void entry(void) {
    HANDLE event, process;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crthread: start\r\n");
    call("pseudo", GetCurrentProcess(), 0);
    call("suspended", GetCurrentProcess(), 4);
    opened("needed", NEEDED);
    opened("limited", CREATE_THREAD | VM_OPERATION | VM_READ | VM_WRITE | QUERY_LIMITED);
    opened("no.create", NEEDED & ~CREATE_THREAD);
    opened("no.operation", NEEDED & ~VM_OPERATION);
    opened("no.read", NEEDED & ~VM_READ);
    opened("no.write", NEEDED & ~VM_WRITE);
    opened("no.query", NEEDED & ~QUERY_INFORMATION);
    opened("create.only", CREATE_THREAD);
    call("null", NULL, 0);
    call("thread", GetCurrentThread(), 0);
    event = CreateEventA(NULL, 1, 0, NULL);
    call("event", event, 0);
    CloseHandle(event);
    process = OpenProcess(NEEDED, 0, GetCurrentProcessId());
    CloseHandle(process);
    call("closed", process, 0);
    extended("ex", GetCurrentProcess(), 0);
    extended("ex.suspended", GetCurrentProcess(), 4);
    extended("ex.null", NULL, 0);
    put("crthread: end\r\n");
    ExitProcess(42);
}
