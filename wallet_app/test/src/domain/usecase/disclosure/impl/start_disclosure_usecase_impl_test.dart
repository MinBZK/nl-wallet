import 'package:mockito/mockito.dart';
import 'package:test/test.dart';
import 'package:wallet/src/domain/model/disclosure/disclosure_session_type.dart';
import 'package:wallet/src/domain/model/disclosure/disclosure_type.dart';
import 'package:wallet/src/domain/model/disclosure/start_disclosure_request.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/usecase/disclosure/impl/start_disclosure_usecase_impl.dart';
import 'package:wallet/src/domain/usecase/disclosure/start_disclosure_usecase.dart';
import 'package:wallet/src/util/extension/string_extension.dart';
import 'package:wallet/src/wallet_core/error/core_error.dart';

import '../../../../mocks/wallet_mock_data.dart';
import '../../../../mocks/wallet_mocks.mocks.dart';

void main() {
  final repository = MockDisclosureRepository();
  late StartDisclosureUseCase usecase;

  setUp(() {
    usecase = StartDisclosureUseCaseImpl(repository);
  });

  tearDown(() {
    clearInteractions(repository);
  });

  test('should return ReadyToDisclose when all is good', () async {
    final readyToDiscloseResult = StartDisclosureReadyToDisclose(
      relyingParty: WalletMockData.organization,
      requestPurpose: 'requestPurpose'.untranslated,
      sessionType: DisclosureSessionType.crossDevice,
      type: DisclosureType.login,
      sharedDataWithOrganizationBefore: false,
      cardRequests: [],
    );
    when(repository.startDisclosure(any, isQrCode: anyNamed('isQrCode'))).thenAnswer(
      (_) async => readyToDiscloseResult,
    );

    final result = await usecase.invoke(const StartDisclosureRequest.deeplink('disclosureUri'));

    expect(result.hasError, isFalse);
    expect(result.value, readyToDiscloseResult);
  });

  test('should return MissingAttributes when attributes are missing', () async {
    final missingAttributesResult = StartDisclosureMissingAttributes(
      relyingParty: WalletMockData.organization,
      sessionType: DisclosureSessionType.crossDevice,
      missingAttributes: [],
    );
    when(repository.startDisclosure(any, isQrCode: anyNamed('isQrCode'))).thenAnswer(
      (_) async => missingAttributesResult,
    );

    final result = await usecase.invoke(const StartDisclosureRequest.deeplink('disclosureUri'));

    expect(result.hasError, isFalse);
    expect(result.value, missingAttributesResult);
  });

  test(
    'should return ExternalScannerError when CoreDisclosureSourceMismatchError is thrown for crossDevice',
    () async {
      when(
        repository.startDisclosure(any, isQrCode: anyNamed('isQrCode')),
      ).thenAnswer((_) async => throw const CoreDisclosureSourceMismatchError('', isCrossDevice: true));

      final result = await usecase.invoke(const StartDisclosureRequest.qrScan('disclosureUri'));

      expect(result.hasError, isTrue);
      expect(result.error, isA<ExternalScannerError>());
    },
  );

  test(
    'should NOT return ExternalScannerError when CoreDisclosureSourceMismatchError is thrown for sameDevice',
    () async {
      when(
        repository.startDisclosure(any, isQrCode: anyNamed('isQrCode')),
      ).thenAnswer((_) async => throw const CoreDisclosureSourceMismatchError('', isCrossDevice: false));

      final result = await usecase.invoke(const StartDisclosureRequest.deeplink('disclosureUri'));

      expect(result.hasError, isTrue);
      expect(result.error, isA<GenericError>());
    },
  );

  test('should return ExpiredError when CoreExpiredSessionError is thrown (retry=true)', () async {
    when(
      repository.startDisclosure(any, isQrCode: anyNamed('isQrCode')),
    ).thenAnswer((_) async => throw const CoreExpiredSessionError('expired', canRetry: true));

    final result = await usecase.invoke(const StartDisclosureRequest.deeplink('disclosureUri'));

    expect(result.hasError, isTrue);
    expect(
      result.error,
      isA<SessionError>()
          .having((error) => error.state, 'state', SessionState.expired)
          .having((error) => error.canRetry, 'canRetry', isTrue),
    );
  });

  test('should return ExpiredError when CoreExpiredSessionError is thrown (retry=false)', () async {
    when(
      repository.startDisclosure(any, isQrCode: anyNamed('isQrCode')),
    ).thenAnswer((_) async => throw const CoreExpiredSessionError('expired', canRetry: false));

    final result = await usecase.invoke(const StartDisclosureRequest.deeplink('disclosureUri'));

    expect(result.hasError, isTrue);
    expect(
      result.error,
      isA<SessionError>()
          .having((error) => error.state, 'state', SessionState.expired)
          .having((error) => error.canRetry, 'canRetry', isFalse),
    );
  });

  test('should return ExpiredError when CoreCancelledSessionError is thrown', () async {
    when(
      repository.startDisclosure(any, isQrCode: anyNamed('isQrCode')),
    ).thenAnswer((_) async => throw const CoreCancelledSessionError('cancelled'));

    final result = await usecase.invoke(const StartDisclosureRequest.deeplink('disclosureUri'));

    expect(result.hasError, isTrue);
    expect(result.error, isA<SessionError>().having((error) => error.state, 'state', SessionState.cancelled));
  });

  test('should return NetworkError when CoreNetworkError is thrown', () async {
    when(
      repository.startDisclosure(any, isQrCode: anyNamed('isQrCode')),
    ).thenAnswer((_) async => throw const CoreNetworkError('server'));

    final result = await usecase.invoke(const StartDisclosureRequest.deeplink('disclosureUri'));

    expect(result.hasError, isTrue);
    expect(result.error, isA<NetworkError>());
  });

  test('should include the returnUrl in GenericError if CoreGenericError contains it', () async {
    when(
      repository.startDisclosure(any, isQrCode: anyNamed('isQrCode')),
    ).thenAnswer((_) async => throw const CoreGenericError('generic', data: {'return_url': 'https://example.org'}));

    final result = await usecase.invoke(const StartDisclosureRequest.deeplink('disclosureUri'));

    expect(result.hasError, isTrue);
    expect(
      result.error,
      isA<GenericError>().having(
        (error) => error.redirectUrl,
        'redirectUrl matches that from the original error',
        'https://example.org',
      ),
    );
  });

  test('should call startCloseProximityDisclosure when the request is CloseProximity', () async {
    final readyToDiscloseResult = StartDisclosureReadyToDisclose(
      relyingParty: WalletMockData.organization,
      requestPurpose: 'requestPurpose'.untranslated,
      sessionType: DisclosureSessionType.sameDevice,
      type: DisclosureType.login,
      sharedDataWithOrganizationBefore: false,
      cardRequests: [],
    );
    when(repository.continueCloseProximityDisclosure()).thenAnswer(
      (_) async => readyToDiscloseResult,
    );

    final result = await usecase.invoke(const StartDisclosureRequest.closeProximity());

    expect(result.hasError, isFalse);
    expect(result.value, readyToDiscloseResult);
    verify(repository.continueCloseProximityDisclosure()).called(1);
    verifyNever(repository.startDisclosure(any, isQrCode: anyNamed('isQrCode')));
  });
}
