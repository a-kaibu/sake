/*
 * [exports.c](exports.c) の書き方で、x64 の bcryptprimitives.dll・userenv.dll・uxtheme.dll・bcrypt.dll・dwmapi.dll・crypt32.dll・wintrust.dll・imagehlp.dll・d2d1.dll・dwrite.dll・ncrypt.dll の名前を書くゲスト。
 */
#define EXPORTS_NAME "x64exportsrt"
static const char *const dlls[] = {
    "bcryptprimitives.dll",
    "userenv.dll",
    "uxtheme.dll",
    "bcrypt.dll",
    "dwmapi.dll",
    "crypt32.dll",
    "wintrust.dll",
    "imagehlp.dll",
    "d2d1.dll",
    "dwrite.dll",
    "ncrypt.dll",
};
#include "exports.c"
