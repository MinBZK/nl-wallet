//
//  KeyStoreError+From.swift
//  HWKeyStore
//
//  Created by Wallet Developer on 27/02/2023.
//

import Foundation

extension KeyStoreError {
    static func from(_ error: SecureEnclaveKeyError, protectionEnabledAndLocked: Bool = false) -> Self {
        // The keychain can deny interaction for other reasons, and unrelated key errors can occur while locked.
        if protectionEnabledAndLocked, error.isInteractionNotAllowed {
            return .DeviceLocked
        }
        return .KeyError(reason: error.localizedDescription)
    }
}
