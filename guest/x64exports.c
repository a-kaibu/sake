/*
 * guest/exports.c と同じ DLL の x64 の版が export する名前を全て書くゲスト。32 ビットの DLL とは名前が違う (kernel32 の Interlocked 系は
 * 32 ビットだけ、RtlUnwindEx は x64 だけ)。
 */
#include "exports.c"
