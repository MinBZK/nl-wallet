import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/wallet_core/error/core_error.dart';
import 'package:wallet/src/wallet_core/error/core_error_mapper.dart';
import 'package:wallet/src/wallet_core/error/data/core_error_data.dart';
import 'package:wallet/src/wallet_core/error/flutter_api_error.dart';

void main() {
  const defaultDescription = 'core error description';
  late CoreErrorMapper errorMapper;

  setUp(() {
    errorMapper = CoreErrorMapper();
  });

  test('should throw when mapping empty string', () {
    expect(() => errorMapper.map(''), throwsException);
  });

  test('should throw when mapping invalid string', () {
    expect(() => errorMapper.map('this is not valid json'), throwsException);
  });

  test('should map FlutterApiErrorType.generic to CoreGenericError', () {
    final error = const FlutterApiError(
      type: FlutterApiErrorType.generic,
      description: defaultDescription,
      data: null,
    );
    final errorJson = jsonEncode(error);
    final result = errorMapper.map(errorJson);

    expect(result, const CoreGenericError(defaultDescription));
  });

  test('should map FlutterApiErrorType.server to CoreGenericError', () {
    // Server errors don't require any dedicated handling just yet (rust side is still defining when exactly this is relevant). So
    // it should be treated as a generic error for now.
    final error = const FlutterApiError(
      type: FlutterApiErrorType.server,
      description: defaultDescription,
      data: {'http_error': 'some extra error information might show up here'},
    );
    final errorJson = jsonEncode(error);
    final result = errorMapper.map(errorJson);

    expect(result, CoreGenericError(defaultDescription, data: error.data));
  });

  test('should map FlutterApiErrorType.walletState to CoreStateError', () {
    final error = const FlutterApiError(
      type: FlutterApiErrorType.walletState,
      description: defaultDescription,
      data: null,
    );
    final errorJson = jsonEncode(error);
    final result = errorMapper.map(errorJson);

    expect(result, const CoreStateError(defaultDescription));
  });

  test('should map FlutterApiErrorType.networking to CoreNetworkError', () {
    final error = const FlutterApiError(
      type: FlutterApiErrorType.networking,
      description: defaultDescription,
      data: null,
    );
    final errorJson = jsonEncode(error);
    final result = errorMapper.map(errorJson);

    expect(result, const CoreNetworkError(defaultDescription));
  });

  test('should map FlutterApiErrorType.redirectUri to CoreRedirectUriError with RedirectError.unknown', () {
    final error = const FlutterApiError(
      type: FlutterApiErrorType.redirectUri,
      description: defaultDescription,
      data: null,
    );
    final errorJson = jsonEncode(error);
    final result = errorMapper.map(errorJson);

    expect(result, const CoreRedirectUriError(defaultDescription, redirectError: RedirectError.unknown));
  });

  test(
    'should map FlutterApiErrorType.redirectUri with invalid data to CoreRedirectUriError with RedirectError.unknown',
    () {
      final error = const FlutterApiError(
        type: FlutterApiErrorType.redirectUri,
        description: defaultDescription,
        data: {'redirect_error': 'xxyyzz'},
      );
      final errorJson = jsonEncode(error);
      final result = errorMapper.map(errorJson);

      expect(
        result,
        CoreRedirectUriError(defaultDescription, redirectError: RedirectError.unknown, data: error.data),
      );
    },
  );

  test(
    'should map FlutterApiErrorType.redirectUri with accessDenied data to CoreRedirectUriError with RedirectError.accessDenied',
    () {
      final error = const FlutterApiError(
        type: FlutterApiErrorType.redirectUri,
        description: defaultDescription,
        data: {'redirect_error': 'access_denied'},
      );
      final errorJson = jsonEncode(error);
      final result = errorMapper.map(errorJson);

      expect(
        result,
        CoreRedirectUriError(defaultDescription, redirectError: RedirectError.accessDenied, data: error.data),
      );
    },
  );

  test(
    'should map FlutterApiErrorType.redirectUri with serverError data to CoreRedirectUriError with RedirectError.serverError',
    () {
      final error = const FlutterApiError(
        type: FlutterApiErrorType.redirectUri,
        description: defaultDescription,
        data: {'redirect_error': 'server_error'},
      );
      final errorJson = jsonEncode(error);
      final result = errorMapper.map(errorJson);

      expect(
        result,
        CoreRedirectUriError(defaultDescription, redirectError: RedirectError.serverError, data: error.data),
      );
    },
  );

  test(
    'should map a FlutterApiErrorType.expiredSession with canRetry data set to true to CoreExpiredSessionError with canRetry=true',
    () {
      final Map<String, dynamic> data = {'can_retry': true};
      final error = FlutterApiError(
        type: FlutterApiErrorType.expiredSession,
        description: defaultDescription,
        data: data,
      );
      final errorJson = jsonEncode(error);
      final result = errorMapper.map(errorJson);

      expect(result, CoreExpiredSessionError(defaultDescription, canRetry: true, data: data));
    },
  );

  test('should map FlutterApiErrorType.hardwareKeyUnsupported to CoreHardwareKeyUnsupportedError', () {
    final error = const FlutterApiError(
      type: FlutterApiErrorType.hardwareKeyUnsupported,
      description: defaultDescription,
      data: null,
    );
    final errorJson = jsonEncode(error);
    final result = errorMapper.map(errorJson);

    expect(result, const CoreHardwareKeyUnsupportedError(defaultDescription));
  });

  test('should map FlutterApiErrorType.attestation to CoreAttestationError', () {
    final error = const FlutterApiError(
      type: FlutterApiErrorType.attestation,
      description: defaultDescription,
      data: null,
    );
    final errorJson = jsonEncode(error);
    final result = errorMapper.map(errorJson);

    expect(result, const CoreAttestationError(defaultDescription));
  });

  test('should map FlutterApiErrorType.disclosureSourceMismatch to CoreDisclosureSourceMismatchError', () {
    final error = const FlutterApiError(
      type: FlutterApiErrorType.disclosureSourceMismatch,
      description: defaultDescription,
      data: null,
    );
    final errorJson = jsonEncode(error);
    final result = errorMapper.map(errorJson);

    expect(result, const CoreDisclosureSourceMismatchError(defaultDescription, isCrossDevice: false));
  });

  test(
    'should map FlutterApiErrorType.disclosureSourceMismatch with isCrossDevice to CoreDisclosureSourceMismatchError',
    () {
      final error = const FlutterApiError(
        type: FlutterApiErrorType.disclosureSourceMismatch,
        description: defaultDescription,
        data: {'session_type': 'cross_device'},
      );
      final errorJson = jsonEncode(error);
      final result = errorMapper.map(errorJson);

      expect(
        result,
        CoreDisclosureSourceMismatchError(defaultDescription, isCrossDevice: true, data: error.data),
      );
    },
  );

  test('should map FlutterApiErrorType.cancelledSession to CoreCancelledSessionError', () {
    final error = const FlutterApiError(
      type: FlutterApiErrorType.cancelledSession,
      description: defaultDescription,
      data: null,
    );
    final errorJson = jsonEncode(error);
    final result = errorMapper.map(errorJson);

    expect(result, const CoreCancelledSessionError(defaultDescription));
  });

  test('should map FlutterApiErrorType.closeProximityDisconnected to CoreCloseProximityDisconnectedError', () {
    final error = const FlutterApiError(
      type: FlutterApiErrorType.closeProximityDisconnected,
      description: defaultDescription,
      data: {'session_type': 'cross_device'},
    );
    final errorJson = jsonEncode(error);
    final result = errorMapper.map(errorJson);

    expect(result, CoreCloseProximityDisconnectedError(defaultDescription, data: error.data));
  });

  test('should map FlutterApiErrorType.issuer to CoreRelyingPartyError', () {
    final error = const FlutterApiError(
      type: FlutterApiErrorType.issuer,
      description: defaultDescription,
      data: null,
    );
    final errorJson = jsonEncode(error);
    final result = errorMapper.map(errorJson);

    expect(result, CoreRelyingPartyError(defaultDescription));
  });

  test('should map FlutterApiErrorType.issuer with organization name to CoreRelyingPartyError', () {
    final error = const FlutterApiError(
      type: FlutterApiErrorType.issuer,
      description: defaultDescription,
      data: {
        'organization_name': 'Test',
      },
    );
    final errorJson = jsonEncode(error);
    final result = errorMapper.map(errorJson);

    expect(
      result,
      CoreRelyingPartyError(
        defaultDescription,
        data: error.data,
        organizationName: 'Test',
      ),
    );
  });

  test('should map FlutterApiErrorType.verifier to CoreRelyingPartyError', () {
    final error = const FlutterApiError(
      type: FlutterApiErrorType.verifier,
      description: defaultDescription,
      data: null,
    );
    final errorJson = jsonEncode(error);
    final result = errorMapper.map(errorJson);

    expect(result, CoreRelyingPartyError(defaultDescription));
  });

  test('should map FlutterApiErrorType.verifier with organization name to CoreRelyingPartyError', () {
    final error = const FlutterApiError(
      type: FlutterApiErrorType.verifier,
      description: defaultDescription,
      data: {
        'organization_name': 'Test',
      },
    );
    final errorJson = jsonEncode(error);
    final result = errorMapper.map(errorJson);

    expect(
      result,
      CoreRelyingPartyError(
        defaultDescription,
        data: error.data,
        organizationName: 'Test',
      ),
    );
  });

  test('should map FlutterApiErrorType.wrongIdentity to CoreWrongIdentityError', () {
    final error = const FlutterApiError(
      type: FlutterApiErrorType.wrongIdentity,
      description: defaultDescription,
      data: null,
    );
    final errorJson = jsonEncode(error);
    final result = errorMapper.map(errorJson);

    expect(result, const CoreWrongIdentityError(defaultDescription));
  });

  test('should map FlutterApiErrorType.authorizationDenied to CoreAuthorizationDeniedError', () {
    final error = const FlutterApiError(
      type: FlutterApiErrorType.authorizationDenied,
      description: defaultDescription,
      data: null,
    );
    final errorJson = jsonEncode(error);
    final result = errorMapper.map(errorJson);

    expect(result, const CoreAuthorizationDeniedError(defaultDescription));
  });

  test('should map FlutterApiErrorType.revoked to CoreAccountRevokedError', () {
    final revocationData = RevocationData(
      revocationReason: .userRequest,
      canRegisterNewAccount: true,
    );
    final errorData = CoreErrorData(revocationData: revocationData).toJson();
    final error = FlutterApiError(
      type: FlutterApiErrorType.revoked,
      description: defaultDescription,
      data: errorData,
    );
    final errorJson = jsonEncode(error);
    final result = errorMapper.map(errorJson);

    expect(result, CoreAccountRevokedError(defaultDescription, revocationData: revocationData, data: errorData));
  });
}
