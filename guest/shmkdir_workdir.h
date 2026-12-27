/* 同じ native run の他のゲストや、このゲストの前の実行が作った名前を使わない。 */
#ifndef SAKE_GUEST_SHMKDIR_WORKDIR_H
#define SAKE_GUEST_SHMKDIR_WORKDIR_H

IMPORT BOOL WINAPI SetCurrentDirectoryA(LPCSTR path);

static BOOL fresh_workdir(void) {
    char name[] = "shmkdir-0000";
    DWORD attempt;
    for (attempt = 0; attempt < 10000u; attempt++) {
        DWORD number = attempt;
        DWORD digit;
        for (digit = 0; digit < 4u; digit++) {
            name[sizeof name - 2u - digit] = (char)('0' + number % 10u);
            number /= 10u;
        }
        if (CreateDirectoryA(name, NULL)) {
            return SetCurrentDirectoryA(name);
        }
        if (GetLastError() != 183u) { /* ERROR_ALREADY_EXISTS */
            return FALSE;
        }
    }
    return FALSE;
}

#endif
