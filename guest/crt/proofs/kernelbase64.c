/*
 * x64 のプログラムに置く kernelbase.dll (guest/crt/kernelbase64.def) の証明。番地と語の幅だけが違う同じ源なので、kernelbase.c の証明を
 * 64 ビットの幅で一つずつ動かす (`sake-ci kani` が、名前の終わりが 64.c のファイルを x86-64 の Windows の幅で解く)。
 */
#define _WIN64 1
#include "kernelbase.c"

/* 範囲: x64 のプログラムに置く kernelbase.dll (kernelbase64.def) で、kernelbase_last_error と同じ性質を 64 ビットの語と TEB64 の欄で (CBMC、LLP64)。範囲は kernelbase_last_error と同じ。 */
/* cbmc::proof unwind(4) */
void kernelbase64_last_error(void) {
    kernelbase_last_error();
}

/* 範囲: x64 のプログラムに置く kernelbase.dll (kernelbase64.def) で、kernelbase_thread_ids と同じ性質を 64 ビットの語と TEB64 の欄で (CBMC、LLP64)。範囲は kernelbase_thread_ids と同じ。 */
/* cbmc::proof unwind(4) */
void kernelbase64_thread_ids(void) {
    kernelbase_thread_ids();
}

/* 範囲: x64 のプログラムに置く kernelbase.dll (kernelbase64.def) で、kernelbase_debugger_present と同じ性質を 64 ビットの語と TEB64 の欄で (CBMC、LLP64)。範囲は kernelbase_debugger_present と同じ。 */
/* cbmc::proof unwind(4) */
void kernelbase64_debugger_present(void) {
    kernelbase_debugger_present();
}

/* 範囲: x64 のプログラムに置く kernelbase.dll (kernelbase64.def) で、kernelbase_tls_get_value と同じ性質を 64 ビットの語と TEB64 の欄で (CBMC、LLP64)。範囲は kernelbase_tls_get_value と同じ。 */
/* cbmc::proof unwind(4) */
void kernelbase64_tls_get_value(void) {
    kernelbase_tls_get_value();
}

/* 範囲: x64 のプログラムに置く kernelbase.dll (kernelbase64.def) で、kernelbase_tls_set_value と同じ性質を 64 ビットの語と TEB64 の欄で (CBMC、LLP64)。範囲は kernelbase_tls_set_value と同じ。 */
/* cbmc::proof unwind(4) */
void kernelbase64_tls_set_value(void) {
    kernelbase_tls_set_value();
}

/* 範囲: x64 のプログラムに置く kernelbase.dll (kernelbase64.def) で、kernelbase_critsec_enter と同じ性質を 64 ビットの語と TEB64 の欄で (CBMC、LLP64)。範囲は kernelbase_critsec_enter と同じ。 */
/* cbmc::proof unwind(4) */
void kernelbase64_critsec_enter(void) {
    kernelbase_critsec_enter();
}

/* 範囲: x64 のプログラムに置く kernelbase.dll (kernelbase64.def) で、kernelbase_critsec_try_enter と同じ性質を 64 ビットの語と TEB64 の欄で (CBMC、LLP64)。範囲は kernelbase_critsec_try_enter と同じ。 */
/* cbmc::proof unwind(4) */
void kernelbase64_critsec_try_enter(void) {
    kernelbase_critsec_try_enter();
}

/* 範囲: x64 のプログラムに置く kernelbase.dll (kernelbase64.def) で、kernelbase_critsec_leave と同じ性質を 64 ビットの語と TEB64 の欄で (CBMC、LLP64)。範囲は kernelbase_critsec_leave と同じ。 */
/* cbmc::proof unwind(4) */
void kernelbase64_critsec_leave(void) {
    kernelbase_critsec_leave();
}

/* 範囲: x64 のプログラムに置く kernelbase.dll (kernelbase64.def) で、kernelbase_srw_try と同じ性質を 64 ビットの語と TEB64 の欄で (CBMC、LLP64)。範囲は kernelbase_srw_try と同じ。 */
/* cbmc::proof unwind(4) */
void kernelbase64_srw_try(void) {
    kernelbase_srw_try();
}

/* 範囲: x64 のプログラムに置く kernelbase.dll (kernelbase64.def) で、kernelbase_srw_acquire と同じ性質を 64 ビットの語と TEB64 の欄で (CBMC、LLP64)。範囲は kernelbase_srw_acquire と同じ。 */
/* cbmc::proof unwind(4) */
void kernelbase64_srw_acquire(void) {
    kernelbase_srw_acquire();
}

/* 範囲: x64 のプログラムに置く kernelbase.dll (kernelbase64.def) で、kernelbase_srw_release と同じ性質を 64 ビットの語と TEB64 の欄で (CBMC、LLP64)。範囲は kernelbase_srw_release と同じ。 */
/* cbmc::proof unwind(4) */
void kernelbase64_srw_release(void) {
    kernelbase_srw_release();
}

/* 範囲: x64 のプログラムに置く kernelbase.dll (kernelbase64.def) で、kernelbase_condition_sleep と同じ性質を 64 ビットの語と TEB64 の欄で (CBMC、LLP64)。範囲は kernelbase_condition_sleep と同じ。 */
/* cbmc::proof unwind(4) */
void kernelbase64_condition_sleep(void) {
    kernelbase_condition_sleep();
}

/* 範囲: x64 のプログラムに置く kernelbase.dll (kernelbase64.def) で、condition_variable_init と同じ性質を 64 ビットの語と TEB64 の欄で (CBMC、LLP64)。範囲は condition_variable_init と同じ。 */
/* cbmc::proof unwind(4) */
void condition_variable_init64(void) {
    condition_variable_init();
}

/* 範囲: x64 のプログラムに置く kernelbase.dll (kernelbase64.def) で、kernelbase_condition_wake と同じ性質を 64 ビットの語と TEB64 の欄で (CBMC、LLP64)。範囲は kernelbase_condition_wake と同じ。 */
/* cbmc::proof unwind(4) */
void kernelbase64_condition_wake(void) {
    kernelbase_condition_wake();
}

/* 範囲: x64 のプログラムに置く kernelbase.dll (kernelbase64.def) で、kernelbase_address_wait と同じ性質を 64 ビットの語と TEB64 の欄で (CBMC、LLP64)。範囲は kernelbase_address_wait と同じ。 */
/* cbmc::proof unwind(4) */
void kernelbase64_address_wait(void) {
    kernelbase_address_wait();
}

/* 範囲: x64 のプログラムに置く kernelbase.dll (kernelbase64.def) で、kernelbase_address_wake と同じ性質を 64 ビットの語と TEB64 の欄で (CBMC、LLP64)。範囲は kernelbase_address_wake と同じ。 */
/* cbmc::proof unwind(4) */
void kernelbase64_address_wake(void) {
    kernelbase_address_wake();
}

/* 範囲: x64 のプログラムに置く kernelbase.dll (kernelbase64.def) で、kernelbase_once_begin と同じ性質を 64 ビットの語と TEB64 の欄で (CBMC、LLP64)。範囲は kernelbase_once_begin と同じ。 */
/* cbmc::proof unwind(4) */
void kernelbase64_once_begin(void) {
    kernelbase_once_begin();
}

/* 範囲: x64 のプログラムに置く kernelbase.dll (kernelbase64.def) で、kernelbase_once_complete と同じ性質を 64 ビットの語と TEB64 の欄で (CBMC、LLP64)。範囲は kernelbase_once_complete と同じ。 */
/* cbmc::proof unwind(4) */
void kernelbase64_once_complete(void) {
    kernelbase_once_complete();
}

/* 範囲: x64 のプログラムに置く kernelbase.dll (kernelbase64.def) で、kernelbase_once_execute と同じ性質を 64 ビットの語と TEB64 の欄で (CBMC、LLP64)。範囲は kernelbase_once_execute と同じ。 */
/* cbmc::proof unwind(4) */
void kernelbase64_once_execute(void) {
    kernelbase_once_execute();
}
