/* ソケットの設定を読む宣言。getsockopt は長さの分だけ書き込みうるので、置き場より長い長さは翻訳できない形で呼ぶ
 * (sake-lint の guest-option-size と、sake-guestbuild の試験が確かめる)。 */
#ifndef SAKE_GUEST_SOCK_H
#define SAKE_GUEST_SOCK_H

#include "win.h"

typedef DWORD SOCKET;

IMPORT int WINAPI getsockopt(SOCKET socket, int level, int option, void *value, int *length);

/* `value` に `size` バイトの置き場があると伝えて設定を読む。`length` には答えの長さが残る。 */
static inline int ask_option(SOCKET made, int level, int option, void *const value __attribute__((pass_object_size(0))), int size, int *length)
    __attribute__((diagnose_if((unsigned int)size > __builtin_object_size(value, 0), "置き場より長い長さで設定を読む", "error"))) {
    *length = size;
    return getsockopt(made, level, option, value, length);
}

#endif
