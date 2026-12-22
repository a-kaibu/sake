// C のランタイム (musl・glibc) が始めに使うシステムコールの答えを書く。
#include "linux.h"

int start(u32 *stack) {
    (void)stack;
    static u32 thread, head[3];
    // 覚える番地は、触れられなくても断られない。
    u32 process = (u32)call3(SYS_getpid, 0, 0, 0);
    hex("tid", (u32)call3(SYS_set_tid_address, (u32)&thread, 0, 0) - process);
    hex("tid-nowhere", (u32)call3(SYS_set_tid_address, 16, 0, 0) - process);
    head[0] = (u32)head;
    for (u32 len = 0; len < 32; len += 4) hex("robust", (u32)call3(SYS_set_robust_list, (u32)head, len, 0));
    hex("robust-nowhere", (u32)call3(SYS_set_robust_list, 16, 12, 0));
    for (u32 fd = 0; fd < 5; fd++) {
        // 開いていない記述子が先に断られる。
        u32 number = fd < 3 ? fd : fd == 3 ? 77 : 0xffffffff;
        hex("fd", number);
        for (u32 command = 0x5401; command < 0x5460; command++) {
            if (number == fd && (command == 0x541b || command == 0x5421 || command == 0x5452)) continue;
            hex("ioctl", (u32)call3(SYS_ioctl, number, command, (u32)&thread));
            hex("nowhere", (u32)call3(SYS_ioctl, number, command, 16));
        }
    }
    hex("thread", thread);
    return 0;
}
