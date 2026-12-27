/*
 * x64 の A 版の資格情報の列挙 (advapi32 の CredEnumerateA)。表の番地は 8 バイトで、CREDENTIALA は 80 バイト。
 * 使う名前は "sake-test-x64" で始め、終わりに消す。
 */
#include "out.h"

typedef struct {
    DWORD flags;
    DWORD type;
    const char *target;
    const char *comment;
    DWORD written[2];
    DWORD size;
    const unsigned char *blob;
    DWORD persist;
    DWORD count;
    const void *attributes;
    const char *alias;
    const char *user;
} CREDENTIALA;

typedef struct {
    const char *target;
    const char *netbios_server;
    const char *dns_server;
    const char *netbios_domain;
    const char *dns_domain;
    const char *tree;
    const char *package;
    DWORD flags;
    DWORD type_count;
    DWORD *types;
} TARGETA;

IMPORT BOOL WINAPI CredWriteA(const CREDENTIALA *credential, DWORD flags);
IMPORT BOOL WINAPI CredEnumerateA(const char *filter, DWORD flags, DWORD *count, CREDENTIALA ***credentials);
IMPORT BOOL WINAPI CredDeleteA(const char *target, DWORD type, DWORD flags);
IMPORT BOOL WINAPI CredReadDomainCredentialsA(const TARGETA *target, DWORD flags, DWORD *count, CREDENTIALA ***credentials);
IMPORT void WINAPI CredFree(void *buffer);

#define MARK 1234u

static void answer(const char *name, BOOL returned) {
    DWORD error = GetLastError();
    put(name);
    line(".returned", (DWORD)returned);
    put(name);
    line(".error", error);
}

static void text(const char *name, const char *value) {
    put(name);
    put("=");
    put(value == NULL ? "(null)" : value);
    put("\r\n");
}

static void write(const char *target, const char *user) {
    static const unsigned char blob[3] = {1, 2, 3};
    static CREDENTIALA credential;
    credential.type = 1;
    credential.target = target;
    credential.user = user;
    credential.blob = blob;
    credential.size = sizeof(blob);
    credential.persist = 1;
    SetLastError(MARK);
    answer("write", CredWriteA(&credential, 0));
}

static void domain(void) {
    static TARGETA target;
    CREDENTIALA **found = (CREDENTIALA **)&target;
    DWORD count = 7;
    target.target = "sake-test-x64-none";
    SetLastError(MARK);
    answer("domain", CredReadDomainCredentialsA(&target, 0, &count, &found));
    line("domain.count", count);
    line("domain.null", (DWORD)(found == NULL));
}

void entry(void) {
    CREDENTIALA **found = NULL;
    DWORD count = 7, i;
    BOOL returned;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64credansi: start\r\n");
    write("sake-test-x64:1", "first");
    write("sake-test-x64:2", "second");
    SetLastError(MARK);
    returned = CredEnumerateA("sake-test-x64:*", 0, &count, &found);
    answer("enumerate", returned);
    line("count", count);
    for (i = 0; returned && i < count; i++) {
        text("  target", found[i]->target);
        text("  user", found[i]->user);
        text("  comment", found[i]->comment);
        line("  size", found[i]->size);
        line("  blob", found[i]->blob[2]);
    }
    if (returned) {
        CredFree(found);
    }
    SetLastError(MARK);
    answer("delete.1", CredDeleteA("sake-test-x64:1", 1, 0));
    SetLastError(MARK);
    answer("delete.2", CredDeleteA("sake-test-x64:2", 1, 0));
    domain();
    put("x64credansi: end\r\n");
    ExitProcess(42);
}
