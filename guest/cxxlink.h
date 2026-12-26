/*
 * C++ のゲストが msvcrt.dll の例外の関数に結びつくための部品。
 *
 * clang の作る呼び出しは __CxxFrameHandler3 と stdcall の _CxxThrowException@8 を呼ぶので、msvcrt.dll の export (OS の
 * msvcrt.dll も sake のものも __CxxFrameHandler と _CxxThrowException) へ飛ばす。後始末から漏れた例外で呼ぶ
 * __std_terminate も msvcrt.dll の terminate へ飛ばす。型の名札の仮想関数の表は、MSVC では
 * 実行ファイルが持つ (ここの例外の関数は読まない)。
 */
#ifndef SAKE_GUEST_CXXLINK_H
#define SAKE_GUEST_CXXLINK_H

#ifdef _WIN64
__asm__(".text\n"
        ".globl __CxxFrameHandler3\n"
        "__CxxFrameHandler3:\n\t"
        "jmpq *__imp___CxxFrameHandler(%rip)\n"
        ".globl __std_terminate\n"
        "__std_terminate:\n\t"
        "jmpq *\"__imp_?terminate@@YAXXZ\"(%rip)\n"
        ".section .rdata,\"dr\"\n"
        ".globl \"??_7type_info@@6B@\"\n"
        ".p2align 3\n"
        "\"??_7type_info@@6B@\":\n\t"
        ".quad 0\n"
        ".text\n");
#else
__asm__(".text\n"
        ".globl ___CxxFrameHandler3\n"
        "___CxxFrameHandler3:\n\t"
        "jmpl *__imp____CxxFrameHandler\n"
        ".globl __CxxThrowException@8\n"
        "__CxxThrowException@8:\n\t"
        "jmpl *__imp___CxxThrowException\n"
        ".globl ___std_terminate\n"
        "___std_terminate:\n\t"
        "jmpl *\"__imp_?terminate@@YAXXZ\"\n"
        ".section .rdata,\"dr\"\n"
        ".globl \"??_7type_info@@6B@\"\n"
        ".p2align 2\n"
        "\"??_7type_info@@6B@\":\n\t"
        ".long 0\n"
        ".text\n");
#endif

#endif
