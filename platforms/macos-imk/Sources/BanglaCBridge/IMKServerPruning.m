/* SPDX-License-Identifier: MIT OR Apache-2.0 */
/* Must be compiled with `-fno-objc-arc` so manual dictionary cleanup never double-releases. */

#import <Foundation/Foundation.h>
#include "BanglaCBridge.h"

#if __has_feature(objc_arc)
#error "IMKServerPruning.m must be compiled without ARC (-fno-objc-arc)"
#endif

bool BanglaPruneIMKControllerByKey(void *server, uintptr_t keyAddress) {
    if (server == NULL || keyAddress == 0) {
        return false;
    }

    @try {
        id imkServer = (id)server;
        if (![imkServer isKindOfClass:[NSObject class]]) {
            return false;
        }

        // Apple's InputMethodKit stores active controllers inside `_private._controllers`
        // keyed by client/controller pointer numbers and sometimes retains stale entries
        // across Caps Lock or secure-input focus switches.
        id privateObj = [imkServer valueForKey:@"_private"];
        if (privateObj == nil) {
            return false;
        }

        id controllers = [privateObj valueForKey:@"_controllers"];
        if (![controllers isKindOfClass:[NSMutableDictionary class]]) {
            return false;
        }

        NSMutableDictionary *dict = (NSMutableDictionary *)controllers;
        NSNumber *key = [NSNumber numberWithUnsignedLongLong:(unsigned long long)keyAddress];
        if ([dict objectForKey:key] != nil) {
            [dict removeObjectForKey:key];
            return true;
        }
        return false;
    } @catch (NSException *exception) {
        (void)exception;
        return false;
    }
}
