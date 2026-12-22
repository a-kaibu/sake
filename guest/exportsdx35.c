/*
 * guest/exportsdx43.c と同じく、d3dx9_35.dll が export する名前を全て書くゲスト (体験版 e155 が import し、guest/loaddx35.c が名前を引く)。
 */
#define EXPORTS_NAME "exportsdx35"
static const char *const dlls[] = {
    "d3dx9_35.dll",
};
#include "exports.c"
