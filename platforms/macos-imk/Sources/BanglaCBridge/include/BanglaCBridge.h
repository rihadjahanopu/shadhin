#ifndef BANGLA_C_BRIDGE_H
#define BANGLA_C_BRIDGE_H

#include <stdbool.h>
#include <stdint.h>

#include "bangla_core.h"

#ifdef __cplusplus
extern "C" {
#endif

/**
 * Removes a retired `IMKInputController` entry from `IMKServer`'s private
 * controller dictionary (`_private._controllers`) when compiled with MRC (`-fno-objc-arc`).
 *
 * Gracefully returns `false` and performs a safe no-op if Apple changes private
 * ivar/property layouts in a future macOS release.
 */
bool BanglaPruneIMKControllerByKey(void * _Nonnull server, uintptr_t keyAddress);

#ifdef __cplusplus
}
#endif

#endif /* BANGLA_C_BRIDGE_H */
