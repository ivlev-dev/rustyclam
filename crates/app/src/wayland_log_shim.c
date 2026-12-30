#include <stdarg.h>

__attribute__((weak)) void wl_log_trampoline_to_rust_client(const char *fmt, va_list list) {
    (void)fmt;
    (void)list;
}
