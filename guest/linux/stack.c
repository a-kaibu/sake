// 最初のスタックとレジスタ、使う人の識別、uname を書く。番地はそのまま書く (番地の無作為化を切って比べる)。
#include "linux.h"

int start(u32 *stack) {
    u32 *at = stack;
    u32 count = *at++;
    hex("aligned", (u32)stack & 15);
    hex("count", count);
    for (int list = 0; list < 2; list++) {
        for (; *at; at++) {
            hex(list ? "environment" : "argument", *at);
            text((const char *)*at);
            text("\n");
        }
        at++;
    }
    // 照合する欄: PHDR PHENT PHNUM PAGESZ BASE FLAGS ENTRY UID EUID GID EGID PLATFORM CLKTCK SECURE RANDOM EXECFN。
    // HWCAP は CPU ごとに違い、vDSO や rseq の欄はカーネルの構成で変わる。
    u32 wanted = 0x8282fbf8u;
    for (; at[0]; at += 2) {
        if (at[0] >= 32 || !(wanted >> at[0] & 1)) continue;
        hex("kind", at[0]);
        hex("value", at[1]);
        if (at[0] == 15 || at[0] == 31) {
            text((const char *)at[1]);
            text("\n");
        }
    }
    hex("break", (u32)call3(SYS_brk, 0, 0, 0));
    static const u32 who[] = {SYS_getpid, SYS_gettid, SYS_getppid, SYS_getuid, SYS_geteuid, SYS_getgid, SYS_getegid, SYS_getuid32, SYS_geteuid32, SYS_getgid32, SYS_getegid32};
    for (u32 i = 0; i < sizeof who / sizeof *who; i++) hex("who", (u32)call3(who[i], 0, 0, 0));
    char names[6][65];
    hex("uname", (u32)call3(SYS_uname, (u32)names, 0, 0));
    text(names[0]);
    text(names[4]);
    text("\n");
    hex("uname to nowhere", (u32)call3(SYS_uname, 16, 0, 0));
    hex("no such call", (u32)call3(100000, 0, 0, 0));
    return 300;
}
