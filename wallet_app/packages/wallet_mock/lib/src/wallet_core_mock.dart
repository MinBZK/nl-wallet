import 'dart:async';
import 'dart:convert';
import 'dart:developer';

import 'package:collection/collection.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';
import 'package:rxdart/rxdart.dart';
import 'package:wallet_core/core.dart';

import '../mock.dart';
import 'data/mock/mock_attestations.dart';
import 'log/wallet_event_log.dart';
import 'manager/disclosure_manager.dart';
import 'manager/pin_manager.dart';
import 'manager/transfer_manager.dart';
import 'wallet/wallet.dart';

class WalletCoreMock implements WalletCoreApi {
  /// Simulate the behaviour of the real WalletCore, which requires a call to `init`
  bool _isInitialized = false;

  final IssuanceManager _issuanceManager;
  final DisclosureManager _disclosureManager;
  final TransferManager _transferManager;

  final PinManager _pinManager;
  final Wallet _wallet;
  final WalletEventLog _eventLog;

  bool _isBiometricsEnabled = false;

  /// The DigiD based PID session; unlike disclosure based issuance it has no [IssuanceManager].
  /// Starts when the redirect uri is created, as it does in the core.
  bool _hasActivePidSession = false;

  /// Set when the PID was issued for review, until it is committed or the session is cancelled.
  bool _pidIssuedForReview = false;

  WalletCoreMock(
    this._pinManager,
    this._wallet,
    this._eventLog,
    this._issuanceManager,
    this._disclosureManager,
    this._transferManager,
  );

  @override
  Future<StartDisclosureResult> crateApiFullStartDisclosure({required String uri, required bool isQrCode}) async {
    final jsonPayload = jsonDecode(Uri.decodeComponent(Uri.parse(uri).fragment));
    final isDisclosureBasedIssuance = jsonPayload['type'] == 'issue';

    // Detect and re-route disclosure based issuance requests
    if (isDisclosureBasedIssuance) return _issuanceManager.startIssuance(uri);
    // Proceed with normal disclosure
    return _disclosureManager.startDisclosure(uri, isQrCode: isQrCode);
  }

  @override
  Future<StartDisclosureResult> crateApiFullContinueCloseProximityDisclosure() async {
    throw UnimplementedError();
  }

  @override
  Future<String?> crateApiFullCancelSession() async {
    _hasActivePidSession = false;
    _pidIssuedForReview = false;
    if (_disclosureManager.hasActiveDisclosureSession) return _disclosureManager.cancelDisclosure().then((_) => null);
    if (_issuanceManager.hasActiveIssuanceSession) return _issuanceManager.cancelIssuance();
    return null;
  }

  @override
  Future<AcceptDisclosureResult> crateApiFullAcceptDisclosure({
    required List<int> selectedIndices,
    required String pin,
  }) async {
    return _disclosureManager.acceptDisclosure(pin);
  }

  @override
  Future<IssueCredentialsResult> crateApiFullIssueCredentialsForReview({required String pin}) async {
    if (_hasActivePidSession) return _issuePidForReview(pin);
    if (_issuanceManager.hasActiveIssuanceSession) return _issuanceManager.issueCredentialsForReview(pin);
    throw StateError('No active issuance session');
  }

  IssueCredentialsResult _issuePidForReview(String pin) {
    final result = _pinManager.checkPin(pin);
    switch (result) {
      case WalletInstructionResult_Ok():
        _pidIssuedForReview = true;
        return IssueCredentialsResult.ok(kPidAttestations);
      case WalletInstructionResult_InstructionError():
        return IssueCredentialsResult.instructionError(error: result.error);
    }
  }

  @override
  Future<void> crateApiFullCommitIssuedCredentials() async {
    if (_issuanceManager.hasActiveIssuanceSession) return _issuanceManager.commitIssuedCredentials();
    throw StateError('No issued credentials to commit');
  }

  @override
  Future<PidIssuanceResult> crateApiFullCommitIssuedPid({required String pin}) async {
    if (!_pidIssuedForReview) throw StateError('No issued PID to commit');
    final result = _pinManager.checkPin(pin);
    final isRenewalFlow = !_wallet.isEmpty;

    switch (result) {
      case WalletInstructionResult_Ok():
        _hasActivePidSession = false;
        _pidIssuedForReview = false;
        _wallet.add(kPidAttestations);
        for (final it in kPidAttestations) {
          _eventLog.logIssuance(it, isRenewal: isRenewalFlow);
        }
        return const PidIssuanceResult_Ok(transferAvailable: false);
      case WalletInstructionResult_InstructionError():
        if (!isRenewalFlow && result.error is WalletInstructionError_Timeout) {
          /// PVW-1037 (criteria 6): Handle the special case where the user has forgotten her pin during initial setup.
          await resetWallet();
        }
        return PidIssuanceResult_InstructionError(error: result.error);
    }
  }

  @override
  Future<void> crateApiFullClearAttestationsStream() async {
    // Stub only, no need to clear it on the mock
  }

  @override
  Future<void> crateApiFullClearConfigurationStream() async {
    // Stub only, no need to clear it on the mock
  }

  @override
  Future<void> crateApiFullClearConfigExpiredStream() async {
    // Stub only, no need to clear it on the mock
  }

  @override
  Future<void> crateApiFullClearVersionStateStream() async {
    // Stub only, no need to clear it on the mock
  }

  @override
  Future<void> crateApiFullClearLockStream() async {
    // Stub only, no need to clear it on the mock
  }

  @override
  Future<void> crateApiFullClearRecentHistoryStream() async {
    // Stub only, no need to clear it on the mock
  }

  @override
  Future<Organization> crateApiFullContinueIssuanceWithRedirectUri({required String uri}) async {
    if (uri.contains('mock') && _issuanceManager.hasActiveIssuanceSession) {
      return _issuanceManager.sessionAttestations!.first.issuer;
    }
    return kPidAttestations.first.issuer;
  }

  @override
  Future<Organization> crateApiFullContinueIssuanceWithTransactionCode({required String transactionCode}) =>
      // TODO(PVW-6650): Implement continuing issuance after the user has entered the Transaction Code.
      throw UnimplementedError();

  @override
  Future<IssuanceStartResult> crateApiFullStartIssuanceFromOffer({
    required String offerUri,
    required String uiLanguage,
  }) => _issuanceManager.startIssuanceFromOffer(offerUri);

  @override
  Future<String> crateApiFullCreatePidIssuanceRedirectUri() async {
    _hasActivePidSession = true;
    return MockConstants.pidIssuanceRedirectUri;
  }

  @override
  Future<bool> crateApiFullHasRegistration() async => _pinManager.isRegistered;

  @override
  Future<IdentifyUriResult> crateApiFullIdentifyUri({required String uri}) async {
    final jsonPayload = jsonDecode(Uri.decodeComponent(Uri.parse(uri).fragment));
    final type = jsonPayload['type'] as String;
    if (type == 'verify') return IdentifyUriResult.Disclosure;
    if (type == 'issue') return IdentifyUriResult.DisclosureBasedIssuance;
    if (type == 'sign') throw UnsupportedError('Sign not yet supported');
    if (type == 'offer') return IdentifyUriResult.CredentialOffer;
    throw UnsupportedError('Unsupported uri: $uri');
  }

  @override
  Future<void> crateApiFullInit() async => _isInitialized = true;

  @override
  Future<bool> crateApiFullIsInitialized() async => _isInitialized;

  @override
  Future<PinValidationResult> crateApiFullIsValidPin({required String pin}) async {
    const digits = 6;
    if (pin.length != digits) return PinValidationResult.OtherIssue;
    if (pin.split('').toSet().length <= 1) return PinValidationResult.TooFewUniqueDigits;

    // Check for ascending or descending sequences
    final pinDigits = pin.split('').map(int.parse);
    var ascending = true;
    var descending = true;
    int? prev;
    for (final digit in pinDigits) {
      if (prev != null) {
        if (digit != prev + 1) ascending = false;
        if (digit != prev - 1) descending = false;
      }
      prev = digit;
    }
    if (ascending || descending) return PinValidationResult.SequentialDigits;

    return PinValidationResult.Ok;
  }

  @override
  Future<void> crateApiFullLockWallet() async => _wallet.lock();

  @override
  Future<void> crateApiFullRegister({required String pin}) async {
    _pinManager.setPin(pin);
    _wallet.unlock();
  }

  @override
  Future<void> crateApiFullResetWallet() async {
    _hasActivePidSession = false;
    _pidIssuedForReview = false;
    await _pinManager.resetPin();
    _wallet.reset();
    _eventLog.reset();
  }

  @override
  Stream<List<AttestationPresentation>> crateApiFullSetAttestationsStream() => _wallet.attestationsStream;

  @override
  Stream<FlutterConfiguration> crateApiFullSetConfigurationStream() {
    return Stream.value(
      FlutterConfiguration(
        inactiveWarningTimeout: const Duration(minutes: 1).inSeconds,
        inactiveLockTimeout: const Duration(minutes: 3).inSeconds,
        backgroundLockTimeout: const Duration(seconds: 20).inSeconds,
        // Prioritised list of PID variants; anything matching after the first match is hidden.
        // Listing another attestation type here (e.g. the address card) would thus hide it.
        pidAttestations: [
          const PidAttestation(format: Format.SdJwt, attestationType: MockAttestationTypes.pid),
          const PidAttestation(format: Format.MsoMdoc, attestationType: MockAttestationTypes.pid),
        ],
        staticAssetsBaseUrl: 'https://example.com/',
        version: '1',
        environment: 'mock',
      ),
    );
  }

  @override
  Stream<bool> crateApiFullSetConfigExpiredStream() => Stream.value(false);

  @override
  Stream<FlutterVersionState> crateApiFullSetVersionStateStream() {
    return Stream.value(const FlutterVersionState.ok());
  }

  @override
  Stream<bool> crateApiFullSetLockStream() => _wallet.lockedStream;

  @override
  Future<WalletInstructionResult> crateApiFullUnlockWallet({required String pin}) async {
    final result = _pinManager.checkPin(pin);
    final bool pinMatches = result is WalletInstructionResult_Ok;
    if (pinMatches) {
      _wallet.unlock();
    } else {
      _wallet.lock();
    }
    return result;
  }

  @override
  Future<List<WalletEvent>> crateApiFullGetHistory({required int page, required int pageSize}) async =>
      _eventLog.log.slices(pageSize).elementAtOrNull(page) ?? [];

  @override
  Future<List<WalletEvent>> crateApiFullGetHistoryForCard({required String attestationId}) async =>
      _eventLog.logForAttestationId(attestationId);

  @override
  Stream<List<WalletEvent>> crateApiFullSetRecentHistoryStream() => _eventLog.logStream;

  @override
  Future<DisclosureBasedIssuanceInstructionResult> crateApiFullContinueDisclosureBasedIssuance({
    required List<int> selectedIndices,
    required String pin,
    required String uiLanguage,
  }) async {
    assert(_issuanceManager.hasActiveIssuanceSession, 'invalid state');
    final attestations = await _issuanceManager.discloseForIssuance(pin);
    try {
      return DisclosureBasedIssuanceInstructionResult.ok(
        attestations.isEmpty
            ? const DisclosureBasedIssuanceResult.noIssuableAttestations()
            : DisclosureBasedIssuanceResult.issuedForReview(attestations),
      );
    } on WalletInstructionError catch (error) {
      return DisclosureBasedIssuanceInstructionResult.instructionError(error: error);
    } catch (ex) {
      rethrow;
    }
  }

  @override
  Future<bool> crateApiFullIsBiometricUnlockEnabled() async => _isBiometricsEnabled;

  @override
  Future<void> crateApiFullUnlockWalletWithBiometrics() async => _wallet.unlock();

  @override
  Future<void> crateApiFullSetBiometricUnlock({required bool enable}) async => _isBiometricsEnabled = enable;

  @override
  Future<WalletInstructionResult> crateApiFullChangePin({required String oldPin, required String newPin}) async {
    final result = _pinManager.checkPin(oldPin);
    final validationResult = await isValidPin(pin: newPin);
    if (validationResult != PinValidationResult.Ok) throw StateError('Pin should be validated in the flow beforehand');
    await Future.delayed(const Duration(seconds: 1));
    // Should be followed with a call to [continueChangePin] to actually update the PIN.
    return result;
  }

  @override
  Future<WalletInstructionResult> crateApiFullContinueChangePin({required String pin}) async {
    _pinManager.updatePin(pin);
    await Future.delayed(const Duration(milliseconds: 500));
    return _pinManager.checkPin(pin);
  }

  @override
  Future<WalletInstructionResult> crateApiFullCheckPin({required String pin}) async => _pinManager.checkPin(pin);

  @override
  Future<String> crateApiFullGetVersionString() async => MockConstants.versionString;

  @override
  Future<String> crateApiFullCreatePidRenewalRedirectUri() async {
    await Future.delayed(const Duration(seconds: 1));
    _hasActivePidSession = true;
    return MockConstants.pidRenewalRedirectUri;
  }

  @override
  Future<String> crateApiFullCreatePinRecoveryRedirectUri() async {
    await Future.delayed(const Duration(seconds: 1));
    return MockConstants.pinRecoveryRedirectUri;
  }

  @override
  Future<void> crateApiFullContinuePinRecovery({required String uri}) async {
    await Future.delayed(const Duration(seconds: 1));
  }

  @override
  Future<WalletInstructionResult> crateApiFullCompletePinRecovery({required String pin}) async {
    await Future.delayed(const Duration(seconds: 1));
    _pinManager.updatePin(pin);
    _wallet.unlock();
    return const WalletInstructionResult.ok();
  }

  @override
  Future<void> crateApiFullCancelPinRecovery() async {
    await Future.delayed(const Duration(milliseconds: 300));
  }

  @override
  Future<String> crateApiFullInitWalletTransfer() => _transferManager.initWalletTransfer();

  @override
  Future<void> crateApiFullPairWalletTransfer({required String uri}) async => _transferManager.pairWalletTransfer(uri);

  @override
  Future<WalletInstructionResult> crateApiFullConfirmWalletTransfer({required String pin}) async =>
      _transferManager.confirmWalletTransfer(pin);

  @override
  Future<void> crateApiFullTransferWallet() => _transferManager.transferWallet();

  @override
  Future<void> crateApiFullCancelWalletTransfer() async => _transferManager.cancelWalletTransfer();

  @override
  Future<void> crateApiFullSkipWalletTransfer() async => log('Transfer skipped');

  @override
  Future<TransferSessionState> crateApiFullGetWalletTransferState() => _transferManager.getTransferState();

  @override
  Future<WalletState> crateApiFullGetWalletState() async {
    if (!_pinManager.isRegistered) return const WalletState.unregistered();

    // Support basic [WalletState]s for the mock build. Like the core, an active session wins
    // over 'empty': during the initial PID issuance the wallet is still empty.
    WalletState state = const WalletState.ready();
    if (_hasActivePidSession || _issuanceManager.hasActiveIssuanceSession) {
      state = const WalletState.inIssuanceFlow();
    } else if (_disclosureManager.hasActiveDisclosureSession) {
      state = const WalletState.inDisclosureFlow();
    } else if (_wallet.isEmpty) {
      state = const WalletState.empty();
    }
    // Wrap in Locked state when wallet is locked
    final locked = await _wallet.lockedStream.first;
    if (locked) return WalletState.locked(subState: state);
    return state;
  }

  @override
  Future<void> crateApiFullReceiveWalletTransfer() => Future.delayed(const Duration(seconds: 2));

  @override
  Future<void> crateApiFullClearScheduledNotificationsStream() async {}

  @override
  Stream<List<AppNotification>> crateApiFullSetScheduledNotificationsStream() => PublishSubject();

  @override
  Future<void> crateApiFullSetDirectNotificationsCallback({
    required FutureOr<void> Function(List<(int, NotificationType)>) callback,
  }) async {}

  @override
  Future<void> crateApiFullClearDirectNotificationsCallback() async {}

  @override
  Future<void> crateApiFullClearSentryBreadcrumbCallback() async {}

  @override
  Future<void> crateApiFullSetSentryBreadcrumbCallback({
    required FutureOr<void> Function(String) callback,
  }) async {}

  @override
  Future<String> crateApiFullGetRegistrationRevocationCode() async => 'AB12CD34EF56GH78IJ';

  @override
  Future<RevocationCodeResult> crateApiFullGetRevocationCode({required String pin}) async {
    final result = _pinManager.checkPin(pin);
    switch (result) {
      case WalletInstructionResult_Ok():
        return const RevocationCodeResult.ok(revocationCode: 'AB12CD34EF56GH78IJ');
      case WalletInstructionResult_InstructionError():
        return RevocationCodeResult.instructionError(error: result.error);
    }
  }

  @override
  Future<WalletInstructionResult> crateApiFullDeleteAttestation({
    required String pin,
    required String attestationId,
  }) async {
    final result = _pinManager.checkPin(pin);
    switch (result) {
      case WalletInstructionResult_Ok():
        final attestation = _wallet.remove(attestationId);
        if (attestation != null) _eventLog.logDeletion(attestation);
        return result;
      case WalletInstructionResult_InstructionError():
        return result;
    }
  }

  @override
  Future<void> crateApiFullPerformBackgroundSync() => Future.delayed(const Duration(seconds: 2));

  @override
  Future<String> crateApiFullStartCloseProximityDisclosure({
    required bool wrprcStrictMode,
    required FutureOr<void> Function(CloseProximityDisclosureFlutterUpdate) callback,
  }) async => 'mdoc:example.org';

  @override
  String crateModelsImageSanitizedSvgXml({required SanitizedSvg that}) => '<svg></svg>';

  @override
  // ignore: non_constant_identifier_names
  RustArcIncrementStrongCountFnType get rust_arc_increment_strong_count_SanitizedSvg => throw UnimplementedError();

  @override
  // ignore: non_constant_identifier_names
  RustArcDecrementStrongCountFnType get rust_arc_decrement_strong_count_SanitizedSvg => throw UnimplementedError();

  @override
  // ignore: non_constant_identifier_names
  CrossPlatformFinalizerArg get rust_arc_decrement_strong_count_SanitizedSvgPtr => throw UnimplementedError();
}
