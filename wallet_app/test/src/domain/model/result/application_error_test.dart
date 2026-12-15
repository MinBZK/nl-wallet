import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/pin/check_pin_result.dart';
import 'package:wallet/src/domain/model/pin/pin_validation_error.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/wallet_core/error/core_error.dart';

void main() {
  final sourceError = Exception('source');
  final sourceError2 = Exception('source2');

  group('GenericError', () {
    test('should match props', () {
      expect(
        GenericError('message', redirectUrl: 'url', sourceError: sourceError),
        GenericError('message', redirectUrl: 'url', sourceError: sourceError),
      );
    });

    test('should not match props', () {
      expect(
        GenericError('message', redirectUrl: 'url', sourceError: sourceError),
        isNot(GenericError('message2', redirectUrl: 'url', sourceError: sourceError)),
      );
      expect(
        GenericError('message', redirectUrl: 'url', sourceError: sourceError),
        isNot(GenericError('message', redirectUrl: 'url2', sourceError: sourceError)),
      );
      expect(
        GenericError('message', redirectUrl: 'url', sourceError: sourceError),
        isNot(GenericError('message', redirectUrl: 'url', sourceError: sourceError2)),
      );
    });
  });

  group('NetworkError', () {
    test('should match props', () {
      expect(
        NetworkError(hasInternet: true, statusCode: 200, sourceError: sourceError),
        NetworkError(hasInternet: true, statusCode: 200, sourceError: sourceError),
      );
    });

    test('should not match props', () {
      expect(
        NetworkError(hasInternet: true, statusCode: 200, sourceError: sourceError),
        isNot(NetworkError(hasInternet: false, statusCode: 200, sourceError: sourceError)),
      );
      expect(
        NetworkError(hasInternet: true, statusCode: 200, sourceError: sourceError),
        isNot(NetworkError(hasInternet: true, statusCode: 404, sourceError: sourceError)),
      );
      expect(
        NetworkError(hasInternet: true, statusCode: 200, sourceError: sourceError),
        isNot(NetworkError(hasInternet: true, statusCode: 200, sourceError: sourceError2)),
      );
    });
  });

  group('ValidatePinError', () {
    test('should match props', () {
      expect(
        ValidatePinError(PinValidationError.tooFewUniqueDigits, sourceError: sourceError),
        ValidatePinError(PinValidationError.tooFewUniqueDigits, sourceError: sourceError),
      );
    });

    test('should not match props', () {
      expect(
        ValidatePinError(PinValidationError.tooFewUniqueDigits, sourceError: sourceError),
        isNot(ValidatePinError(PinValidationError.sequentialDigits, sourceError: sourceError)),
      );
      expect(
        ValidatePinError(PinValidationError.tooFewUniqueDigits, sourceError: sourceError),
        isNot(ValidatePinError(PinValidationError.tooFewUniqueDigits, sourceError: sourceError2)),
      );
    });
  });

  group('CheckPinError', () {
    test('should match props', () {
      expect(
        CheckPinError(CheckPinResultIncorrect(attemptsLeftInRound: 3), sourceError: sourceError),
        CheckPinError(CheckPinResultIncorrect(attemptsLeftInRound: 3), sourceError: sourceError),
      );
    });

    test('should not match props', () {
      expect(
        CheckPinError(CheckPinResultIncorrect(attemptsLeftInRound: 3), sourceError: sourceError),
        isNot(CheckPinError(CheckPinResultIncorrect(attemptsLeftInRound: 2), sourceError: sourceError)),
      );
      expect(
        CheckPinError(CheckPinResultIncorrect(attemptsLeftInRound: 3), sourceError: sourceError),
        isNot(CheckPinError(CheckPinResultIncorrect(attemptsLeftInRound: 3), sourceError: sourceError2)),
      );
    });
  });

  group('HardwareUnsupportedError', () {
    test('should match props', () {
      expect(
        HardwareUnsupportedError(sourceError: sourceError),
        HardwareUnsupportedError(sourceError: sourceError),
      );
    });

    test('should not match props', () {
      expect(
        HardwareUnsupportedError(sourceError: sourceError),
        isNot(HardwareUnsupportedError(sourceError: sourceError2)),
      );
    });
  });

  group('ApplicationStateError', () {
    test('should match props', () {
      expect(
        ApplicationStateError(sourceError: sourceError),
        ApplicationStateError(sourceError: sourceError),
      );
    });

    test('should not match props', () {
      expect(
        ApplicationStateError(sourceError: sourceError),
        isNot(ApplicationStateError(sourceError: sourceError2)),
      );
    });
  });

  group('SessionError', () {
    test('should match props', () {
      expect(
        SessionError(state: SessionState.expired, sourceError: sourceError),
        SessionError(state: SessionState.expired, sourceError: sourceError),
      );
    });

    test('should not match props', () {
      expect(
        SessionError(state: SessionState.expired, sourceError: sourceError),
        isNot(SessionError(state: SessionState.cancelled, sourceError: sourceError)),
      );
      expect(
        SessionError(state: SessionState.expired, sourceError: sourceError),
        isNot(SessionError(state: SessionState.expired, sourceError: sourceError2)),
      );
    });
  });

  group('RedirectUriError', () {
    test('should match props', () {
      expect(
        RedirectUriError(redirectError: RedirectError.loginRequired, sourceError: sourceError),
        RedirectUriError(redirectError: RedirectError.loginRequired, sourceError: sourceError),
      );
    });

    test('should not match props', () {
      expect(
        RedirectUriError(redirectError: RedirectError.loginRequired, sourceError: sourceError),
        isNot(RedirectUriError(redirectError: RedirectError.accessDenied, sourceError: sourceError)),
      );
      expect(
        RedirectUriError(redirectError: RedirectError.loginRequired, sourceError: sourceError),
        isNot(RedirectUriError(redirectError: RedirectError.loginRequired, sourceError: sourceError2)),
      );
    });
  });

  group('ExternalScannerError', () {
    test('should match props', () {
      expect(
        ExternalScannerError(sourceError: sourceError),
        ExternalScannerError(sourceError: sourceError),
      );
    });

    test('should not match props', () {
      expect(
        ExternalScannerError(sourceError: sourceError),
        isNot(ExternalScannerError(sourceError: sourceError2)),
      );
    });
  });

  group('WrongIdentityError', () {
    test('should match props', () {
      expect(
        WrongIdentityError(sourceError: sourceError),
        WrongIdentityError(sourceError: sourceError),
      );
    });

    test('should not match props', () {
      expect(
        WrongIdentityError(sourceError: sourceError),
        isNot(WrongIdentityError(sourceError: sourceError2)),
      );
    });
  });

  group('AuthorizationDeniedError', () {
    test('should match props', () {
      expect(
        AuthorizationDeniedError(sourceError: sourceError),
        AuthorizationDeniedError(sourceError: sourceError),
      );
    });

    test('should not match props', () {
      expect(
        AuthorizationDeniedError(sourceError: sourceError),
        isNot(AuthorizationDeniedError(sourceError: sourceError2)),
      );
    });
  });

  group('RelyingPartyError', () {
    test('should match props', () {
      expect(
        RelyingPartyError(sourceError: sourceError, organizationName: 'org'),
        RelyingPartyError(sourceError: sourceError, organizationName: 'org'),
      );
    });

    test('should not match props', () {
      expect(
        RelyingPartyError(sourceError: sourceError, organizationName: 'org'),
        isNot(
          RelyingPartyError(sourceError: sourceError, organizationName: 'org2'),
        ),
      );
      expect(
        RelyingPartyError(sourceError: sourceError, organizationName: 'org'),
        isNot(
          RelyingPartyError(sourceError: sourceError2, organizationName: 'org'),
        ),
      );
    });
  });
}
