import 'dart:convert';

import 'package:flutter_rust_bridge/flutter_rust_bridge.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/wallet_core/error/core_error.dart';
import 'package:wallet/src/wallet_core/error/flutter_api_error.dart';
import 'package:wallet/src/wallet_core/typed/typed_wallet_core.dart';
import 'package:wallet_core/core.dart';

import '../../mocks/core_mock_data.dart';
import '../../mocks/wallet_mocks.dart';

const _kSamplePin = '112233';
const _kSampleIssuer = CoreMockData.organization;

void main() {
  /// WalletCore.init can only be called once, so setting up and assigning mock here.
  final MockWalletCoreApi core = MockWalletCoreApi();
  WalletCore.initMock(api: core);

  late MockMapper<String, CoreError> errorMapper;
  late TypedWalletCore typedWalletCore;

  setUp(() async {
    errorMapper = MockMapper();
    typedWalletCore = TypedWalletCore(errorMapper);

    // Setup default error mock
    when(errorMapper.map(any)).thenAnswer((invocation) {
      return CoreGenericError(invocation.positionalArguments.first);
    });
  });

  tearDown(() => clearInteractions(core));

  group('postInit', () {
    test('should default to uninitialized and not clear streams', () async {
      final initialized = await isInitialized(); // Call #1
      expect(initialized, isFalse);
      await postInit(); // Call #2
      verify(core.crateApiFullIsInitialized()).called(2);

      // Verify clear methods are NOT called
      verifyNoMoreInteractions(core);
    });

    test('should clear streams when postInit is called after previous initialization', () async {
      when(core.crateApiFullIsInitialized()).thenAnswer((_) async => true);
      final initialized = await isInitialized(); // Call #1

      expect(initialized, isTrue);
      await postInit(); // Call #2
      verify(core.crateApiFullIsInitialized()).called(2);

      // Verify clear stream methods are called
      verify(core.crateApiFullClearLockStream()).called(1);
      verify(core.crateApiFullClearConfigurationStream()).called(1);
      verify(core.crateApiFullClearVersionStateStream()).called(1);
      verify(core.crateApiFullClearAttestationsStream()).called(1);
      verify(core.crateApiFullClearRecentHistoryStream()).called(1);
      verify(core.crateApiFullClearScheduledNotificationsStream()).called(1);
      verify(core.crateApiFullClearDirectNotificationsCallback()).called(1);
      verify(core.crateApiFullClearSentryBreadcrumbCallback()).called(1);

      // Make sure wallet starts out locked
      verify(core.crateApiFullLockWallet()).called(1);
    });
  });

  group('isValidPin', () {
    test('should pass pin validation on to core', () async {
      when(core.crateApiFullIsValidPin(pin: _kSamplePin)).thenAnswer((realInvocation) async => PinValidationResult.Ok);
      final result = await typedWalletCore.isValidPin(_kSamplePin);

      expect(result, PinValidationResult.Ok);
      verify(core.crateApiFullIsValidPin(pin: _kSamplePin)).called(1);
    });
  });

  group('register', () {
    test('should pass register on to core', () async {
      await typedWalletCore.register(_kSamplePin);
      verify(core.crateApiFullRegister(pin: _kSamplePin)).called(1);
    });
  });

  group('isRegistered', () {
    test('should pass registration check on to core', () async {
      await typedWalletCore.isRegistered();
      verify(core.crateApiFullHasRegistration()).called(1);
    });
  });

  group('lockWallet', () {
    test('should pass lock wallet on to core', () async {
      await typedWalletCore.lockWallet();
      verify(core.crateApiFullLockWallet()).called(1);
    });
  });

  group('unlockWallet', () {
    test('should pass unlock wallet on to core', () async {
      await typedWalletCore.unlockWallet(_kSamplePin);
      verify(core.crateApiFullUnlockWallet(pin: _kSamplePin)).called(1);
    });
  });

  group('isLocked', () {
    test('should fetch the locked state through core by setting the lock stream', () async {
      // Verify we don't observe the stream pre-emptively
      verifyNever(core.crateApiFullSetLockStream());
      // But make sure we do call into the core once we check the isLocked stream
      await typedWalletCore.isLocked.first;
      verify(core.crateApiFullSetLockStream()).called(1);
    });
  });

  group('createdPidIssuanceUri', () {
    test('should pass create pid issuance redirect uri on to core', () async {
      await typedWalletCore.createPidIssuanceRedirectUri();
      verify(core.crateApiFullCreatePidIssuanceRedirectUri()).called(1);
    });
  });

  group('identifyUri', () {
    test('should pass identify uri on to core', () async {
      const uri = 'https://example.org';
      await typedWalletCore.identifyUri(uri);

      verify(core.crateApiFullIdentifyUri(uri: uri)).called(1);
    });
  });

  group('cancelSession', () {
    test('should pass cancel session on to core', () async {
      await typedWalletCore.cancelSession();
      verify(core.crateApiFullCancelSession()).called(1);
    });
  });

  group('observeConfig', () {
    test('should fetch the configuration through core by setting the configuration stream', () async {
      when(core.crateApiFullSetConfigurationStream()).thenAnswer(
        (_) => Stream.value(
          const FlutterConfiguration(
            inactiveWarningTimeout: 0,
            inactiveLockTimeout: 0,
            backgroundLockTimeout: 0,
            pidAttestations: [],
            staticAssetsBaseUrl: '',
            version: '0',
            environment: 'test',
          ),
        ),
      );
      // Verify we don't observe the stream pre-emptively
      verifyNever(core.crateApiFullSetConfigurationStream());
      // But make sure we do call into the core once we check the configuration stream
      await typedWalletCore.observeConfig().first;
      verify(core.crateApiFullSetConfigurationStream()).called(1);
    });
  });

  group('observeVersionState', () {
    test('should fetch the version state through core by setting the version state stream', () async {
      when(core.crateApiFullSetVersionStateStream()).thenAnswer(
        (_) => Stream.value(const FlutterVersionState.ok()),
      );
      // Verify we don't observe the stream pre-emptively
      verifyNever(core.crateApiFullSetVersionStateStream());
      // But make sure we do call into the core once we check the version state stream
      await typedWalletCore.observeVersionState().first;
      verify(core.crateApiFullSetVersionStateStream()).called(1);
    });
  });

  group('issueCredentialsForReview', () {
    test('should pass issue credentials for review on to core', () async {
      await typedWalletCore.issueCredentialsForReview(_kSamplePin);
      verify(core.crateApiFullIssueCredentialsForReview(pin: _kSamplePin)).called(1);
    });
  });

  group('commitIssuedCredentials', () {
    test('should pass accept issued credentials on to core', () async {
      await typedWalletCore.commitIssuedCredentials();
      verify(core.crateApiFullCommitIssuedCredentials()).called(1);
    });
  });

  group('resetWallet', () {
    test('should pass reset wallet pid on to core', () async {
      await typedWalletCore.resetWallet();
      verify(core.crateApiFullResetWallet()).called(1);
    });
  });

  group('observeAttestations', () {
    test('should fetch attestation through WalletCore on observeAttestations', () {
      final List<AttestationPresentation> mockAttestations = [
        const AttestationPresentation(
          identity: AttestationIdentity.fixed(id: '0'),
          attestationType: 'pid_id',
          format: .SdJwt,
          displayMetadata: [],
          attributes: [],
          issuer: _kSampleIssuer,
          validityStatus: ValidityStatus_Valid(validUntil: null),
        ),
        const AttestationPresentation(
          identity: AttestationIdentity.fixed(id: '0'),
          attestationType: 'pid_address',
          format: .SdJwt,
          displayMetadata: [],
          attributes: [],
          issuer: _kSampleIssuer,
          validityStatus: ValidityStatus_Valid(validUntil: null),
        ),
      ];
      when(core.crateApiFullSetAttestationsStream()).thenAnswer((realInvocation) => Stream.value(mockAttestations));

      expect(
        TypedWalletCore(errorMapper).observeCards(),
        emitsInOrder([hasLength(mockAttestations.length)]),
      );
    });

    test('should emit a new value on observeAttestations when WalletCore exposes new attestations', () {
      final List<AttestationPresentation> initialCards = [
        const AttestationPresentation(
          identity: AttestationIdentity.fixed(id: '0'),
          attestationType: 'pid_id',
          format: .SdJwt,
          displayMetadata: [],
          attributes: [],
          issuer: _kSampleIssuer,
          validityStatus: ValidityStatus_Valid(validUntil: null),
        ),
      ];
      final List<AttestationPresentation> updatedCards = [
        const AttestationPresentation(
          identity: AttestationIdentity.fixed(id: '0'),
          attestationType: 'pid_id',
          format: .SdJwt,
          displayMetadata: [],
          attributes: [],
          issuer: _kSampleIssuer,
          validityStatus: ValidityStatus_Valid(validUntil: null),
        ),
        const AttestationPresentation(
          identity: AttestationIdentity.fixed(id: '0'),
          attestationType: 'pid_address',
          format: .SdJwt,
          displayMetadata: [],
          attributes: [],
          issuer: _kSampleIssuer,
          validityStatus: ValidityStatus_Valid(validUntil: null),
        ),
      ];
      when(
        core.crateApiFullSetAttestationsStream(),
      ).thenAnswer((realInvocation) => Stream.fromIterable([[], initialCards, updatedCards]));

      expect(
        TypedWalletCore(errorMapper).observeCards(),
        emitsInOrder([hasLength(0), hasLength(initialCards.length), hasLength(updatedCards.length)]),
      );
    });

    test('should emit only the last value on a new subscription to observeAttestations', () async {
      final List<AttestationPresentation> initialCards = [
        const AttestationPresentation(
          identity: AttestationIdentity.fixed(id: '0'),
          attestationType: 'pid_id',
          format: .SdJwt,
          displayMetadata: [],
          attributes: [],
          issuer: _kSampleIssuer,
          validityStatus: ValidityStatus_Valid(validUntil: null),
        ),
      ];
      final List<AttestationPresentation> updatedCards = [
        const AttestationPresentation(
          identity: AttestationIdentity.fixed(id: '0'),
          attestationType: 'pid_id',
          format: .SdJwt,
          displayMetadata: [],
          attributes: [],
          issuer: _kSampleIssuer,
          validityStatus: ValidityStatus_Valid(validUntil: null),
        ),
        const AttestationPresentation(
          identity: AttestationIdentity.fixed(id: '0'),
          attestationType: 'pid_address',
          format: .SdJwt,
          displayMetadata: [],
          attributes: [],
          issuer: _kSampleIssuer,
          validityStatus: ValidityStatus_Valid(validUntil: null),
        ),
      ];
      when(
        core.crateApiFullSetAttestationsStream(),
      ).thenAnswer((realInvocation) => Stream.fromIterable([initialCards, updatedCards]));

      final typedCore = TypedWalletCore(errorMapper);

      /// This makes sure the observeCards() had a chance initialize
      await typedCore.observeCards().take(2).last;

      /// On a new subscription we now only expect to see the last value
      expect(typedCore.observeCards(), emitsInOrder([hasLength(updatedCards.length)]));
    });
  });

  group('notifications', () {
    test('should pass observeNotifications on to core', () async {
      when(core.crateApiFullSetScheduledNotificationsStream()).thenAnswer((_) => Stream.value([]));
      await typedWalletCore.observeNotifications().first;

      verify(core.crateApiFullSetScheduledNotificationsStream()).called(1);
    });

    test('should pass setupNotificationCallback on to core', () {
      typedWalletCore.setupNotificationCallback((_) {});
      verify(core.crateApiFullClearDirectNotificationsCallback()).called(1);
      verify(core.crateApiFullSetDirectNotificationsCallback(callback: anyNamed('callback'))).called(1);
    });
  });

  group('history', () {
    test('should pass getHistory on to core', () async {
      await typedWalletCore.getHistory(page: 0, pageSize: 100);
      verify(core.crateApiFullGetHistory(page: 0, pageSize: 100)).called(1);
    });

    test('should pass getHistoryForCard on to core', () async {
      await typedWalletCore.getHistoryForCard('test-id');
      verify(core.crateApiFullGetHistoryForCard(attestationId: 'test-id')).called(1);
    });

    test('should pass observeRecentHistory on to core', () async {
      when(core.crateApiFullSetRecentHistoryStream()).thenAnswer((_) => Stream.value([]));
      await typedWalletCore.observeRecentHistory().first;

      verify(core.crateApiFullSetRecentHistoryStream()).called(1);
    });
  });

  group('pin management', () {
    test('should pass checkPin on to core', () async {
      await typedWalletCore.checkPin(_kSamplePin);
      verify(core.crateApiFullCheckPin(pin: _kSamplePin)).called(1);
    });

    test('should pass changePin on to core', () async {
      await typedWalletCore.changePin(_kSamplePin, 'new-pin');
      verify(core.crateApiFullChangePin(oldPin: _kSamplePin, newPin: 'new-pin')).called(1);
    });

    test('should pass continueChangePin on to core', () async {
      await typedWalletCore.continueChangePin(_kSamplePin);
      verify(core.crateApiFullContinueChangePin(pin: _kSamplePin)).called(1);
    });
  });

  group('biometrics', () {
    test('should pass isBiometricLoginEnabled on to core', () async {
      await typedWalletCore.isBiometricLoginEnabled();
      verify(core.crateApiFullIsBiometricUnlockEnabled()).called(1);
    });

    test('should pass setBiometricUnlock on to core', () async {
      await typedWalletCore.setBiometricUnlock(enabled: true);
      verify(core.crateApiFullSetBiometricUnlock(enable: true)).called(1);
    });

    test('should pass unlockWithBiometrics on to core', () async {
      await typedWalletCore.unlockWithBiometrics();
      verify(core.crateApiFullUnlockWalletWithBiometrics()).called(1);
    });
  });

  group('pid and issuance', () {
    test('should pass createPidRenewalRedirectUri on to core', () async {
      await typedWalletCore.createPidRenewalRedirectUri();
      verify(core.crateApiFullCreatePidRenewalRedirectUri()).called(1);
    });

    test('should pass continuePidIssuance on to core', () async {
      await typedWalletCore.continueIssuanceWithRedirectUri('uri');
      verify(core.crateApiFullContinueIssuanceWithRedirectUri(uri: 'uri')).called(1);
    });

    test('should pass continueDisclosureBasedIssuance on to core', () async {
      await typedWalletCore.continueDisclosureBasedIssuance(_kSamplePin, [1, 2], 'en');
      verify(
        core.crateApiFullContinueDisclosureBasedIssuance(pin: _kSamplePin, selectedIndices: [1, 2], uiLanguage: 'en'),
      ).called(1);
    });

    test('should pass startIssuanceFromOffer on to core', () async {
      when(core.crateApiFullStartIssuanceFromOffer(offerUri: 'uri', uiLanguage: 'en')).thenAnswer(
        (_) async => const IssuanceStartResult.authorizationUrl('https://example.org/auth'),
      );
      await typedWalletCore.startIssuanceFromOffer('uri', 'en');

      verify(core.crateApiFullStartIssuanceFromOffer(offerUri: 'uri', uiLanguage: 'en')).called(1);
    });

    test('should pass commitIssuedPid on to core', () async {
      await typedWalletCore.commitIssuedPid(_kSamplePin);
      verify(core.crateApiFullCommitIssuedPid(pin: _kSamplePin)).called(1);
    });
  });

  group('disclosure', () {
    test('should pass startDisclosure on to core', () async {
      await typedWalletCore.startDisclosure('uri', isQrCode: true);
      verify(core.crateApiFullStartDisclosure(uri: 'uri', isQrCode: true)).called(1);
    });

    test('should pass startCloseProximityDisclosure on to core', () async {
      await typedWalletCore.startCloseProximityDisclosure(wrprcStrictMode: true, callback: (_) {});
      verify(core.crateApiFullStartCloseProximityDisclosure(wrprcStrictMode: true, callback: anyNamed('callback')))
          .called(1);
    });

    test('should pass continueCloseProximityDisclosure on to core', () async {
      await typedWalletCore.continueCloseProximityDisclosure();
      verify(core.crateApiFullContinueCloseProximityDisclosure()).called(1);
    });

    test('should pass acceptDisclosure on to core', () async {
      await typedWalletCore.acceptDisclosure(_kSamplePin, [1, 2]);
      verify(core.crateApiFullAcceptDisclosure(pin: _kSamplePin, selectedIndices: [1, 2])).called(1);
    });
  });

  group('pin recovery', () {
    test('should pass createPinRecoveryRedirectUri on to core', () async {
      await typedWalletCore.createPinRecoveryRedirectUri();
      verify(core.crateApiFullCreatePinRecoveryRedirectUri()).called(1);
    });

    test('should pass continuePinRecovery on to core', () async {
      await typedWalletCore.continuePinRecovery('uri');
      verify(core.crateApiFullContinuePinRecovery(uri: 'uri')).called(1);
    });

    test('should pass completePinRecovery on to core', () async {
      await typedWalletCore.completePinRecovery(_kSamplePin);
      verify(core.crateApiFullCompletePinRecovery(pin: _kSamplePin)).called(1);
    });

    test('should pass cancelPinRecovery on to core', () async {
      await typedWalletCore.cancelPinRecovery();
      verify(core.crateApiFullCancelPinRecovery()).called(1);
    });
  });

  group('wallet transfer', () {
    test('should pass initWalletTransfer on to core', () async {
      await typedWalletCore.initWalletTransfer();
      verify(core.crateApiFullInitWalletTransfer()).called(1);
    });

    test('should pass pairWalletTransfer on to core', () async {
      await typedWalletCore.pairWalletTransfer('uri');
      verify(core.crateApiFullPairWalletTransfer(uri: 'uri')).called(1);
    });

    test('should pass confirmWalletTransfer on to core', () async {
      await typedWalletCore.confirmWalletTransfer(_kSamplePin);
      verify(core.crateApiFullConfirmWalletTransfer(pin: _kSamplePin)).called(1);
    });

    test('should pass transferWallet on to core', () async {
      await typedWalletCore.transferWallet();
      verify(core.crateApiFullTransferWallet()).called(1);
    });

    test('should pass receiveWalletTransfer on to core', () async {
      await typedWalletCore.receiveWalletTransfer();
      verify(core.crateApiFullReceiveWalletTransfer()).called(1);
    });

    test('should pass cancelWalletTransfer on to core', () async {
      await typedWalletCore.cancelWalletTransfer();
      verify(core.crateApiFullCancelWalletTransfer()).called(1);
    });

    test('should pass getWalletTransferState on to core', () async {
      await typedWalletCore.getWalletTransferState();
      verify(core.crateApiFullGetWalletTransferState()).called(1);
    });

    test('should pass skipWalletTransfer on to core', () async {
      await typedWalletCore.skipWalletTransfer();
      verify(core.crateApiFullSkipWalletTransfer()).called(1);
    });
  });

  group('misc', () {
    test('should pass getVersionString on to core', () async {
      await typedWalletCore.getVersionString();
      verify(core.crateApiFullGetVersionString()).called(1);
    });

    test('should pass getWalletState on to core', () async {
      await typedWalletCore.getWalletState();
      verify(core.crateApiFullGetWalletState()).called(1);
    });

    test('should pass getRegistrationRevocationCode on to core', () async {
      await typedWalletCore.getRegistrationRevocationCode();
      verify(core.crateApiFullGetRegistrationRevocationCode()).called(1);
    });

    test('should pass getRevocationCode on to core', () async {
      await typedWalletCore.getRevocationCode(_kSamplePin);
      verify(core.crateApiFullGetRevocationCode(pin: _kSamplePin)).called(1);
    });
  });

  ///Verify that methods convert potential [FfiException]s into the expected [CoreError]s
  group('handleCoreException', () {
    /// Create a [FfiException] that should be converted to a [CoreError]
    final flutterApiError = const FlutterApiError(type: FlutterApiErrorType.generic, description: null, data: null);
    final ffiException = AnyhowException(jsonEncode(flutterApiError));

    test('should convert an FfiException into a CoreError on isValidPin', () async {
      when(core.crateApiFullIsValidPin(pin: _kSamplePin)).thenAnswer((_) async => throw ffiException);
      expect(() async => typedWalletCore.isValidPin(_kSamplePin), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on register', () async {
      when(core.crateApiFullRegister(pin: _kSamplePin)).thenAnswer((_) async => throw ffiException);
      expect(() async => typedWalletCore.register(_kSamplePin), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on isRegistered', () async {
      when(core.crateApiFullHasRegistration()).thenAnswer((_) async => throw ffiException);
      expect(() async => typedWalletCore.isRegistered(), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on lockWallet', () async {
      when(core.crateApiFullLockWallet()).thenAnswer((_) async => throw ffiException);
      expect(() async => typedWalletCore.lockWallet(), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on unlockWallet', () async {
      when(core.crateApiFullUnlockWallet(pin: _kSamplePin)).thenAnswer((_) async => throw ffiException);
      expect(() async => typedWalletCore.unlockWallet(_kSamplePin), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on createPidIssuanceRedirectUri', () async {
      when(core.crateApiFullCreatePidIssuanceRedirectUri()).thenAnswer((_) async => throw ffiException);
      expect(() async => typedWalletCore.createPidIssuanceRedirectUri(), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on identifyUri', () async {
      when(core.crateApiFullIdentifyUri(uri: 'https://example.org')).thenThrow(ffiException);
      expect(() => typedWalletCore.identifyUri('https://example.org'), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on cancelSession', () async {
      when(core.crateApiFullCancelSession()).thenAnswer((_) async => throw ffiException);
      expect(() async => typedWalletCore.cancelSession(), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on issueCredentialsForReview', () async {
      when(core.crateApiFullIssueCredentialsForReview(pin: _kSamplePin)).thenAnswer((_) async => throw ffiException);
      expect(() async => typedWalletCore.issueCredentialsForReview(_kSamplePin), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on commitIssuedCredentials', () async {
      when(core.crateApiFullCommitIssuedCredentials()).thenAnswer((_) async => throw ffiException);
      expect(() async => typedWalletCore.commitIssuedCredentials(), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on resetWallet', () async {
      when(core.crateApiFullResetWallet()).thenAnswer((_) async => throw ffiException);
      expect(() async => typedWalletCore.resetWallet(), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on checkPin', () async {
      when(core.crateApiFullCheckPin(pin: _kSamplePin)).thenThrow(ffiException);
      expect(() => typedWalletCore.checkPin(_kSamplePin), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on changePin', () async {
      when(core.crateApiFullChangePin(oldPin: _kSamplePin, newPin: _kSamplePin)).thenThrow(ffiException);
      expect(() => typedWalletCore.changePin(_kSamplePin, _kSamplePin), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on continueChangePin', () async {
      when(core.crateApiFullContinueChangePin(pin: _kSamplePin)).thenThrow(ffiException);
      expect(() => typedWalletCore.continueChangePin(_kSamplePin), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on createPidRenewalRedirectUri', () async {
      when(core.crateApiFullCreatePidRenewalRedirectUri()).thenThrow(ffiException);
      expect(() => typedWalletCore.createPidRenewalRedirectUri(), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on continuePidIssuance', () async {
      when(core.crateApiFullContinueIssuanceWithRedirectUri(uri: 'https://example.org')).thenThrow(ffiException);
      expect(() => typedWalletCore.continueIssuanceWithRedirectUri('https://example.org'), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on continueDisclosureBasedIssuance', () async {
      when(
        core.crateApiFullContinueDisclosureBasedIssuance(pin: _kSamplePin, selectedIndices: [], uiLanguage: 'nl'),
      ).thenThrow(ffiException);
      expect(() => typedWalletCore.continueDisclosureBasedIssuance(_kSamplePin, [], 'nl'), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on startIssuanceFromOffer', () async {
      when(core.crateApiFullStartIssuanceFromOffer(offerUri: 'https://example.org', uiLanguage: 'nl'))
          .thenThrow(ffiException);
      expect(() => typedWalletCore.startIssuanceFromOffer('https://example.org', 'nl'), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on acceptDisclosure', () async {
      when(core.crateApiFullAcceptDisclosure(pin: _kSamplePin, selectedIndices: [])).thenThrow(ffiException);
      expect(() => typedWalletCore.acceptDisclosure(_kSamplePin, []), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on startDisclosure', () async {
      when(core.crateApiFullStartDisclosure(uri: 'https://example.org', isQrCode: false)).thenThrow(ffiException);
      expect(() => typedWalletCore.startDisclosure('https://example.org'), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on startCloseProximityDisclosure', () async {
      when(core.crateApiFullStartCloseProximityDisclosure(wrprcStrictMode: true, callback: anyNamed('callback')))
          .thenThrow(ffiException);
      expect(
        () => typedWalletCore.startCloseProximityDisclosure(wrprcStrictMode: true, callback: (_) {}),
        throwsA(isA<CoreError>()),
      );
    });

    test('should convert an FfiException into a CoreError on continueCloseProximityDisclosure', () async {
      when(core.crateApiFullContinueCloseProximityDisclosure()).thenThrow(ffiException);
      expect(() => typedWalletCore.continueCloseProximityDisclosure(), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on getHistory', () async {
      when(core.crateApiFullGetHistory(page: anyNamed('page'), pageSize: anyNamed('pageSize'))).thenThrow(ffiException);
      expect(() => typedWalletCore.getHistory(page: 0, pageSize: 100), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on getHistoryForCard', () async {
      when(core.crateApiFullGetHistoryForCard(attestationId: '0')).thenThrow(ffiException);
      expect(() => typedWalletCore.getHistoryForCard('0'), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on isBiometricLoginEnabled', () async {
      when(core.crateApiFullIsBiometricUnlockEnabled()).thenThrow(ffiException);
      expect(() => typedWalletCore.isBiometricLoginEnabled(), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on setBiometricUnlock', () async {
      when(core.crateApiFullSetBiometricUnlock(enable: true)).thenThrow(ffiException);
      expect(() => typedWalletCore.setBiometricUnlock(enabled: true), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on unlockWithBiometrics', () async {
      when(core.crateApiFullUnlockWalletWithBiometrics()).thenThrow(ffiException);
      expect(() => typedWalletCore.unlockWithBiometrics(), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on getVersionString', () async {
      when(core.crateApiFullGetVersionString()).thenThrow(ffiException);
      expect(() => typedWalletCore.getVersionString(), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on createPinRecoveryRedirectUri', () async {
      when(core.crateApiFullCreatePinRecoveryRedirectUri()).thenThrow(ffiException);
      expect(() => typedWalletCore.createPinRecoveryRedirectUri(), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on continuePinRecovery', () async {
      when(core.crateApiFullContinuePinRecovery(uri: 'https://example.org')).thenThrow(ffiException);
      expect(() => typedWalletCore.continuePinRecovery('https://example.org'), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on completePinRecovery', () async {
      when(core.crateApiFullCompletePinRecovery(pin: _kSamplePin)).thenThrow(ffiException);
      expect(() => typedWalletCore.completePinRecovery(_kSamplePin), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on cancelPinRecovery', () async {
      when(core.crateApiFullCancelPinRecovery()).thenThrow(ffiException);
      expect(() => typedWalletCore.cancelPinRecovery(), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on initWalletTransfer', () async {
      when(core.crateApiFullInitWalletTransfer()).thenThrow(ffiException);
      expect(() => typedWalletCore.initWalletTransfer(), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on pairWalletTransfer', () async {
      when(core.crateApiFullPairWalletTransfer(uri: 'https://example.org')).thenThrow(ffiException);
      expect(() => typedWalletCore.pairWalletTransfer('https://example.org'), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on confirmWalletTransfer', () async {
      when(core.crateApiFullConfirmWalletTransfer(pin: _kSamplePin)).thenThrow(ffiException);
      expect(() => typedWalletCore.confirmWalletTransfer(_kSamplePin), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on transferWallet', () async {
      when(core.crateApiFullTransferWallet()).thenThrow(ffiException);
      expect(() => typedWalletCore.transferWallet(), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on receiveWalletTransfer', () async {
      when(core.crateApiFullReceiveWalletTransfer()).thenThrow(ffiException);
      expect(() => typedWalletCore.receiveWalletTransfer(), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on cancelWalletTransfer', () async {
      when(core.crateApiFullCancelWalletTransfer()).thenThrow(ffiException);
      expect(() => typedWalletCore.cancelWalletTransfer(), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on getWalletTransferState', () async {
      when(core.crateApiFullGetWalletTransferState()).thenThrow(ffiException);
      expect(() => typedWalletCore.getWalletTransferState(), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on skipWalletTransfer', () async {
      when(core.crateApiFullSkipWalletTransfer()).thenThrow(ffiException);
      expect(() => typedWalletCore.skipWalletTransfer(), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on getWalletState', () async {
      when(core.crateApiFullGetWalletState()).thenThrow(ffiException);
      expect(() => typedWalletCore.getWalletState(), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on commitIssuedPid', () async {
      when(core.crateApiFullCommitIssuedPid(pin: _kSamplePin)).thenThrow(ffiException);
      expect(() => typedWalletCore.commitIssuedPid(_kSamplePin), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on getRegistrationRevocationCode', () async {
      when(core.crateApiFullGetRegistrationRevocationCode()).thenThrow(ffiException);
      expect(() => typedWalletCore.getRegistrationRevocationCode(), throwsA(isA<CoreError>()));
    });

    test('should convert an FfiException into a CoreError on getRevocationCode', () async {
      when(core.crateApiFullGetRevocationCode(pin: _kSamplePin)).thenThrow(ffiException);
      expect(() => typedWalletCore.getRevocationCode(_kSamplePin), throwsA(isA<CoreError>()));
    });
  });
}
