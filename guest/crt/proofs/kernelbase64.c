/*
 * x64 のプログラムに置く kernelbase.dll (guest/crt/kernelbase64.def) の証明。番地と語の幅だけが違う同じ源なので、kernelbase.c の証明を
 * 64 ビットの幅で一つずつ動かす (scripts/ci/kani.py が、名前の終わりが 64.c のファイルを x86-64 の Windows の幅で解く)。
 */
#define _WIN64 1
#include "kernelbase.c"

/* cbmc::proof */
void kernelbase64_last_error(void) {
    kernelbase_last_error();
}

/* cbmc::proof */
void kernelbase64_thread_ids(void) {
    kernelbase_thread_ids();
}

/* cbmc::proof */
void kernelbase64_debugger_present(void) {
    kernelbase_debugger_present();
}

/* cbmc::proof */
void kernelbase64_tls_get_value(void) {
    kernelbase_tls_get_value();
}

/* cbmc::proof */
void kernelbase64_tls_set_value(void) {
    kernelbase_tls_set_value();
}

/* cbmc::proof */
void kernelbase64_critsec_enter(void) {
    kernelbase_critsec_enter();
}

/* cbmc::proof */
void kernelbase64_critsec_try_enter(void) {
    kernelbase_critsec_try_enter();
}

/* cbmc::proof */
void kernelbase64_critsec_leave(void) {
    kernelbase_critsec_leave();
}

/* cbmc::proof */
void kernelbase64_srw_try(void) {
    kernelbase_srw_try();
}

/* cbmc::proof */
void kernelbase64_srw_acquire(void) {
    kernelbase_srw_acquire();
}

/* cbmc::proof */
void kernelbase64_srw_release(void) {
    kernelbase_srw_release();
}

/* cbmc::proof */
void kernelbase64_condition_sleep(void) {
    kernelbase_condition_sleep();
}

/* cbmc::proof */
void condition_variable_init64(void) {
    condition_variable_init();
}

/* cbmc::proof */
void kernelbase64_condition_wake(void) {
    kernelbase_condition_wake();
}

/* cbmc::proof */
void kernelbase64_address_wait(void) {
    kernelbase_address_wait();
}

/* cbmc::proof */
void kernelbase64_address_wake(void) {
    kernelbase_address_wake();
}

/* cbmc::proof */
void kernelbase64_once_begin(void) {
    kernelbase_once_begin();
}

/* cbmc::proof */
void kernelbase64_once_complete(void) {
    kernelbase_once_complete();
}

/* cbmc::proof */
void kernelbase64_once_execute(void) {
    kernelbase_once_execute();
}
