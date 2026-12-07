//
//  SecureEnclaveKeyError.swift
//  HWKeyStore
//
//  Created by Wallet Developer on 27/02/2023.
//

import Foundation
import Security

enum SecureEnclaveKeyError: Error {
    private static func format(message: String, with description: String?) -> String {
        guard let description else {
            return message
        }

        return "\(message): \(description)"
    }

    case fetch(status: OSStatus)
    case create(keyChainError: Error?)
    case derivePublicKey(keyChainError: Error?)
    case sign(keyChainError: Error?)
    case encrypt(keyChainError: Error?)
    case decrypt(keyChainError: Error?)
    case delete(errorMessage: String?)

    var isInteractionNotAllowed: Bool {
        switch self {
        case let .fetch(status):
            return status == errSecInteractionNotAllowed
        case let .create(error), let .encrypt(error), let .decrypt(error):
            let underlying = error as NSError?
            return underlying?.domain == NSOSStatusErrorDomain && underlying?.code == Int(errSecInteractionNotAllowed)
        case .derivePublicKey, .sign, .delete:
            // Opening the database key file only requires key lookup, creation, encryption, and decryption.
            return false
        }
    }

    var localizedDescription: String {
        switch self {
        case let .fetch(status: status):
            return Self.format(message: "Could not fetch private key", with: SecCopyErrorMessageString(status, nil) as String?)
        case let .create(keyChainError: keyChainError):
            return Self.format(message: "Could not create private key", with: keyChainError?.localizedDescription)
        case let .derivePublicKey(keyChainError: keyChainError):
            return Self.format(message: "Could not derive public key", with: keyChainError?.localizedDescription)
        case let .sign(keyChainError: keyChainError):
            return Self.format(message: "Could not sign with private key", with: keyChainError?.localizedDescription)
        case let .encrypt(keyChainError: keyChainError):
            return Self.format(message: "Could not encrypt", with: keyChainError?.localizedDescription)
        case let .decrypt(keyChainError: keyChainError):
            return Self.format(message: "Could not decrypt", with: keyChainError?.localizedDescription)
        case let .delete(errorMessage: errorMessage):
            return Self.format(message: "Could not delete private key", with: errorMessage)
        }
    }
}
