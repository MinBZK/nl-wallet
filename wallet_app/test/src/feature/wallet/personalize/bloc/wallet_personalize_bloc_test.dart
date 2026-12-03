import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/data/repository/pid/pid_repository.dart';
import 'package:wallet/src/domain/model/flow_progress.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/feature/wallet/personalize/bloc/wallet_personalize_bloc.dart';
import 'package:wallet/src/wallet_core/error/core_error.dart';

import '../../../../mocks/wallet_mock_data.dart';
import '../../../../mocks/wallet_mocks.dart';

void main() {
  late MockGetWalletCardsUseCase mockGetWalletCardsUseCase;
  late MockGetPidIssuanceUrlUseCase mockGetPidIssuanceUrlUseCase;
  late MockCancelSessionUseCase mockCancelSessionUseCase;
  late MockContinuePidIssuanceUseCase mockContinuePidIssuanceUseCase;
  late MockIsWalletInitializedWithPidUseCase mockIsWalletInitializedWithPidUseCase;

  setUp(() async {
    mockGetWalletCardsUseCase = MockGetWalletCardsUseCase();
    mockGetPidIssuanceUrlUseCase = MockGetPidIssuanceUrlUseCase();
    mockCancelSessionUseCase = MockCancelSessionUseCase();
    mockContinuePidIssuanceUseCase = MockContinuePidIssuanceUseCase();
    mockIsWalletInitializedWithPidUseCase = MockIsWalletInitializedWithPidUseCase();
  });

  blocTest(
    'ltc1 verify initial state',
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
    ),
    verify: (bloc) => expect(bloc.state, const WalletPersonalizeInitial()),
  );

  test('Verify app crashes when isInitializedWithPid throws a StateError', () {
    // This usecase should never throw, if it does we are in an invalid state and should just crash.
    when(mockIsWalletInitializedWithPidUseCase.invoke()).thenThrow(StateError('error'));

    expect(
      () => WalletPersonalizeBloc(
        mockGetWalletCardsUseCase,
        mockGetPidIssuanceUrlUseCase,
        mockCancelSessionUseCase,
        mockContinuePidIssuanceUseCase,
        mockIsWalletInitializedWithPidUseCase,
      ),
      throwsA(isA<StateError>()),
    );
  });

  blocTest(
    'ltc1 verify initial state when wallet is initialized with pid',
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
    ),
    setUp: () {
      when(mockGetWalletCardsUseCase.invoke()).thenAnswer((_) async => Result.success([WalletMockData.card]));
      when(mockIsWalletInitializedWithPidUseCase.invoke()).thenAnswer((_) => Future.value(true));
    },
    wait: const Duration(milliseconds: 50),
    verify: (bloc) {
      expect(bloc.state, WalletPersonalizeSuccess(addedCards: [WalletMockData.card], userCanTransfer: false));
    },
  );

  blocTest(
    'ltc1 verify successful path to pid issuance - with wallet transfer option',
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
    ),
    setUp: () {
      when(mockGetWalletCardsUseCase.invoke()).thenAnswer((_) async => Result.success([WalletMockData.card]));
      when(mockGetPidIssuanceUrlUseCase.invoke()).thenAnswer((_) async => const Result.success('pid_issuance_url'));
    },
    act: (bloc) async {
      bloc.add(WalletPersonalizeLoginWithDigidClicked());
      await Future.delayed(const Duration(milliseconds: 10));
      bloc.add(WalletPersonalizePidRetrieved(WalletMockData.card.attributes));
      await Future.delayed(const Duration(milliseconds: 10));
      bloc.add(WalletPersonalizeOfferingAccepted(WalletMockData.card.attributes));
      await Future.delayed(const Duration(milliseconds: 10));
      bloc.add(const WalletPersonalizePinConfirmed(TransferState.available));
    },
    expect: () => [
      const WalletPersonalizeLoadingIssuanceUrl(),
      const WalletPersonalizeConnectDigid('pid_issuance_url'),
      WalletPersonalizeCheckData(availableAttributes: WalletMockData.card.attributes),
      WalletPersonalizeConfirmPin(WalletMockData.card.attributes),
      const WalletPersonalizeAddingCards(FlowProgress(currentStep: 7, totalSteps: 8)),
      WalletPersonalizeSuccess(addedCards: [WalletMockData.card], userCanTransfer: true),
    ],
  );

  blocTest(
    'ltc1 verify getting issuance url error path',
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
    ),
    setUp: () {
      when(mockGetWalletCardsUseCase.invoke()).thenAnswer((_) async => Result.success([WalletMockData.card]));
      when(mockGetPidIssuanceUrlUseCase.invoke()).thenAnswer(
        (_) async => const Result.error(GenericError('failed to get issuance url', sourceError: 'test')),
      );
    },
    act: (bloc) async {
      bloc.add(WalletPersonalizeLoginWithDigidClicked());
    },
    expect: () => [
      const WalletPersonalizeLoadingIssuanceUrl(),
      isA<WalletPersonalizeDigidFailure>(),
    ],
  );

  blocTest(
    'ltc1 verify successful path from continuePidIssuance (i.e. deeplink back into app)',
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
    ),
    setUp: () {
      when(mockGetWalletCardsUseCase.invoke()).thenAnswer((_) async => Result.success([WalletMockData.card]));
      when(mockContinuePidIssuanceUseCase.invoke('auth_url')).thenAnswer(
        (_) async => const Result.success(null),
      );
    },
    act: (bloc) async {
      bloc.add(const WalletPersonalizeContinuePidIssuance('auth_url'));
      await Future.delayed(const Duration(milliseconds: 10));
      bloc.add(const WalletPersonalizeContinueToPinPressed());
      await Future.delayed(const Duration(milliseconds: 10));
      bloc.add(WalletPersonalizePidRetrieved(WalletMockData.card.attributes));
      await Future.delayed(const Duration(milliseconds: 10));
      bloc.add(WalletPersonalizeOfferingAccepted(WalletMockData.card.attributes));
      await Future.delayed(const Duration(milliseconds: 10));
      bloc.add(const WalletPersonalizePinConfirmed(TransferState.unavailable));
    },
    expect: () => [
      const WalletPersonalizeAuthenticating(),
      const WalletPersonalizeDigidVerified(),
      const WalletPersonalizeConfirmPinToRetrieve(),
      WalletPersonalizeCheckData(availableAttributes: WalletMockData.card.attributes),
      WalletPersonalizeConfirmPin(WalletMockData.card.attributes),
      const WalletPersonalizeAddingCards(FlowProgress(currentStep: 7, totalSteps: 8)),
      WalletPersonalizeSuccess(addedCards: [WalletMockData.card], userCanTransfer: false),
    ],
  );

  blocTest(
    'verify back from the commit pin returns to the review of the issued pid',
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
    ),
    setUp: () {
      when(mockContinuePidIssuanceUseCase.invoke('auth_url')).thenAnswer(
        (_) async => const Result.success(null),
      );
    },
    act: (bloc) async {
      bloc.add(const WalletPersonalizeContinuePidIssuance('auth_url'));
      await Future.delayed(const Duration(milliseconds: 10));
      bloc.add(const WalletPersonalizeContinueToPinPressed());
      await Future.delayed(const Duration(milliseconds: 10));
      bloc.add(WalletPersonalizePidRetrieved(WalletMockData.card.attributes));
      await Future.delayed(const Duration(milliseconds: 10));
      bloc.add(WalletPersonalizeOfferingAccepted(WalletMockData.card.attributes));
      await Future.delayed(const Duration(milliseconds: 10));
      bloc.add(WalletPersonalizeBackPressed());
    },
    expect: () => [
      const WalletPersonalizeAuthenticating(),
      const WalletPersonalizeDigidVerified(),
      const WalletPersonalizeConfirmPinToRetrieve(),
      WalletPersonalizeCheckData(availableAttributes: WalletMockData.card.attributes),
      WalletPersonalizeConfirmPin(WalletMockData.card.attributes),
      WalletPersonalizeCheckData(availableAttributes: WalletMockData.card.attributes, didGoBack: true),
    ],
  );

  blocTest(
    'ltc1 verify that accessDenied error leads to WalletPersonalizeDigidCancelled',
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
    ),
    setUp: () {
      when(mockGetWalletCardsUseCase.invoke()).thenAnswer((_) async => Result.success([WalletMockData.card]));
      when(mockGetPidIssuanceUrlUseCase.invoke()).thenAnswer((_) async => const Result.success('pid_issuance_url'));
      when(mockContinuePidIssuanceUseCase.invoke('auth_url')).thenAnswer(
        (_) async => const Result.error(RedirectUriError(redirectError: RedirectError.accessDenied, sourceError: '')),
      );
    },
    act: (bloc) async {
      bloc.add(const WalletPersonalizeContinuePidIssuance('auth_url'));
    },
    expect: () => [
      const WalletPersonalizeAuthenticating(),
      isA<WalletPersonalizeLoadInProgress>(),
      const WalletPersonalizeDigidCancelled(),
    ],
  );

  blocTest(
    'ltc1 rejecting the offered pid puts the user back at the initial state',
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
    ),
    setUp: () {
      when(mockContinuePidIssuanceUseCase.invoke('auth_url')).thenAnswer(
        (_) async => const Result.success(null),
      );
    },
    act: (bloc) async {
      bloc.add(const WalletPersonalizeContinuePidIssuance('auth_url'));
      await Future.delayed(const Duration(milliseconds: 10));
      bloc.add(const WalletPersonalizeContinueToPinPressed());
      await Future.delayed(const Duration(milliseconds: 10));
      bloc.add(const WalletPersonalizePidRetrieved([]));
      await Future.delayed(const Duration(milliseconds: 10));
      bloc.add(WalletPersonalizeOfferingRejected());
    },
    expect: () => [
      const WalletPersonalizeAuthenticating(),
      const WalletPersonalizeDigidVerified(),
      const WalletPersonalizeConfirmPinToRetrieve(),
      const WalletPersonalizeCheckData(availableAttributes: []),
      isA<WalletPersonalizeLoadInProgress>(),
      const WalletPersonalizeInitial(didGoBack: true),
    ],
  );

  blocTest(
    'ltc1 when accepting the pid fails with a generic error, the bloc transitions to WalletPersonalizeGenericError',
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
    ),
    setUp: () {
      when(mockContinuePidIssuanceUseCase.invoke('auth_url')).thenAnswer(
        (_) async => const Result.success(null),
      );
    },
    act: (bloc) async {
      bloc.add(const WalletPersonalizeContinuePidIssuance('auth_url'));
      await Future.delayed(const Duration(milliseconds: 10));
      bloc.add(const WalletPersonalizeContinueToPinPressed());
      await Future.delayed(const Duration(milliseconds: 10));
      bloc.add(WalletPersonalizePidRetrieved(WalletMockData.card.attributes));
      await Future.delayed(const Duration(milliseconds: 10));
      bloc.add(WalletPersonalizeOfferingAccepted(WalletMockData.card.attributes));
      await Future.delayed(const Duration(milliseconds: 10));
      bloc.add(const WalletPersonalizeAcceptPidFailed(error: GenericError('error', sourceError: 'test')));
    },
    expect: () => [
      const WalletPersonalizeAuthenticating(),
      const WalletPersonalizeDigidVerified(),
      const WalletPersonalizeConfirmPinToRetrieve(),
      WalletPersonalizeCheckData(availableAttributes: WalletMockData.card.attributes),
      WalletPersonalizeConfirmPin(WalletMockData.card.attributes),
      isA<WalletPersonalizeLoadInProgress>(),
      isA<WalletPersonalizeError>(),
    ],
  );

  blocTest(
    'ltc1 emits WalletPersonalizeDigidCancelled when a DeniedPidIssuanceError is received',
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
    ),
    setUp: () {
      when(mockContinuePidIssuanceUseCase.invoke('auth_url')).thenAnswer(
        (_) async => const Result.error(DeniedPidIssuanceError(sourceError: 'test')),
      );
    },
    act: (bloc) async {
      bloc.add(const WalletPersonalizeContinuePidIssuance('auth_url'));
    },
    expect: () => [
      const WalletPersonalizeAuthenticating(),
      isA<WalletPersonalizeLoadInProgress>(),
      isA<WalletPersonalizeDigidCancelled>(),
    ],
  );

  blocTest<WalletPersonalizeBloc, WalletPersonalizeState>(
    'navigates back from the pin to DigidVerified, keeping the session',
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
    ),
    seed: () => const WalletPersonalizeConfirmPinToRetrieve(),
    act: (bloc) => bloc..add(WalletPersonalizeBackPressed()),
    expect: () => [const WalletPersonalizeDigidVerified(didGoBack: true)],
    verify: (_) => verifyNever(mockCancelSessionUseCase.invoke()),
  );

  blocTest<WalletPersonalizeBloc, WalletPersonalizeState>(
    'stopping from DigidVerified cancels the session',
    build: () => WalletPersonalizeBloc(
      mockGetWalletCardsUseCase,
      mockGetPidIssuanceUrlUseCase,
      mockCancelSessionUseCase,
      mockContinuePidIssuanceUseCase,
      mockIsWalletInitializedWithPidUseCase,
    ),
    seed: () => const WalletPersonalizeDigidVerified(),
    act: (bloc) => bloc..add(const WalletPersonalizeStopPressed()),
    expect: () => [isA<WalletPersonalizeLoadInProgress>(), const WalletPersonalizeDigidCancelled()],
    verify: (_) => verify(mockCancelSessionUseCase.invoke()).called(1),
  );
}
