import 'dart:async';

import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/feature/renew_pid/bloc/renew_pid_bloc.dart';
import 'package:wallet/src/wallet_core/error/core_error.dart';

import '../../../mocks/wallet_mock_data.dart';
import '../../../mocks/wallet_mocks.dart';

void main() {
  late MockGetPidRenewalUrlUseCase getPidRenewalUrlUseCase;
  late MockContinuePidIssuanceUseCase continuePidIssuanceUseCase;
  late MockCancelSessionUseCase cancelActiveSessionUseCase;
  late MockGetPidCardsUseCase getPidCardsUseCase;

  setUp(() {
    // Create mock usecases
    getPidRenewalUrlUseCase = MockGetPidRenewalUrlUseCase();
    continuePidIssuanceUseCase = MockContinuePidIssuanceUseCase();
    cancelActiveSessionUseCase = MockCancelSessionUseCase();
    getPidCardsUseCase = MockGetPidCardsUseCase();
  });

  group('RenewPidBloc', () {
    test('ltc66 initial state is RenewPidInitial when continueFromDigiD is false', () {
      final bloc = RenewPidBloc(
        getPidRenewalUrlUseCase,
        continuePidIssuanceUseCase,
        cancelActiveSessionUseCase,
        getPidCardsUseCase,
        continueFromDigiD: false,
      );

      expect(bloc.state, const RenewPidInitial());
    });

    test('ltc66 initial state is RenewPidVerifyingDigidAuthentication when continueFromDigiD is true', () {
      final bloc = RenewPidBloc(
        getPidRenewalUrlUseCase,
        continuePidIssuanceUseCase,
        cancelActiveSessionUseCase,
        getPidCardsUseCase,
        continueFromDigiD: true,
      );

      expect(bloc.state, const RenewPidVerifyingDigidAuthentication());
    });

    blocTest<RenewPidBloc, RenewPidState>(
      'ltc66 happy path: login with DigiD, DigiD verified, pin to retrieve, review, pin to commit, succeed',
      build: () {
        when(getPidRenewalUrlUseCase.invoke()).thenAnswer((_) async => const Result.success('mock_auth_url'));
        when(
          continuePidIssuanceUseCase.invoke('mock_auth_url'),
        ).thenAnswer((_) async => const Result.success(null));
        when(getPidCardsUseCase.invoke()).thenAnswer((_) async => Result.success([WalletMockData.card]));
        when(cancelActiveSessionUseCase.invoke()).thenAnswer((_) async => const Result.success(null));
        return RenewPidBloc(
          getPidRenewalUrlUseCase,
          continuePidIssuanceUseCase,
          cancelActiveSessionUseCase,
          getPidCardsUseCase,
          continueFromDigiD: false,
        );
      },
      act: (bloc) async {
        bloc.add(const RenewPidLoginWithDigidClicked());
        await Future.delayed(const Duration(milliseconds: 10));
        bloc.add(const RenewPidContinuePidRenewal('mock_auth_url'));
        await Future.delayed(const Duration(milliseconds: 10));
        bloc.add(const RenewPidContinueToPinPressed());
        await Future.delayed(const Duration(milliseconds: 10));
        bloc.add(RenewPidPidRetrieved([WalletMockData.textDataAttribute]));
        await Future.delayed(const Duration(milliseconds: 10));
        bloc.add(RenewPidAttributesConfirmed([WalletMockData.textDataAttribute]));
        await Future.delayed(const Duration(milliseconds: 10));
        bloc.add(RenewPidPinConfirmed());
      },
      expect: () => [
        const RenewPidLoadingDigidUrl(),
        const RenewPidAwaitingDigidAuthentication('mock_auth_url'),
        const RenewPidVerifyingDigidAuthentication(),
        const RenewPidDigidVerified(),
        const RenewPidConfirmPinToRetrieve(),
        RenewPidCheckData(availableAttributes: [WalletMockData.textDataAttribute]),
        RenewPidConfirmPin([WalletMockData.textDataAttribute]),
        const RenewPidUpdatingCards(),
        RenewPidSuccess([WalletMockData.card]),
      ],
    );

    test(
      'ltc66 cancels the session before emitting RenewPidInitial when RenewPidAttributesRejected is added',
      () async {
        final cancelCompleter = Completer<Result<String?>>();
        when(cancelActiveSessionUseCase.invoke()).thenAnswer((_) => cancelCompleter.future);
        final bloc = RenewPidBloc(
          getPidRenewalUrlUseCase,
          continuePidIssuanceUseCase,
          cancelActiveSessionUseCase,
          getPidCardsUseCase,
          continueFromDigiD: false,
        );
        addTearDown(bloc.close);

        final checkData = RenewPidCheckData(availableAttributes: [WalletMockData.textDataAttribute]);
        bloc.add(RenewPidPidRetrieved([WalletMockData.textDataAttribute]));
        await pumpEventQueue();
        expect(bloc.state, checkData);

        // While the session is being cancelled the user should not be able to leave the flow
        bloc.add(const RenewPidAttributesRejected());
        await pumpEventQueue();
        verify(cancelActiveSessionUseCase.invoke()).called(1);
        expect(bloc.state, checkData);

        cancelCompleter.complete(const Result.success(null));
        await pumpEventQueue();
        expect(bloc.state, const RenewPidInitial(didGoBack: true));
      },
    );

    blocTest<RenewPidBloc, RenewPidState>(
      'ltc66 emits RenewPidError when RenewPidAttributesRejected is added and cancelling the session fails',
      build: () {
        when(
          cancelActiveSessionUseCase.invoke(),
        ).thenAnswer((_) async => const Result.error(GenericError('cancel failed', sourceError: 'test')));
        return RenewPidBloc(
          getPidRenewalUrlUseCase,
          continuePidIssuanceUseCase,
          cancelActiveSessionUseCase,
          getPidCardsUseCase,
          continueFromDigiD: false,
        );
      },
      seed: () => RenewPidCheckData(availableAttributes: [WalletMockData.textDataAttribute]),
      act: (bloc) => bloc.add(const RenewPidAttributesRejected()),
      expect: () => [
        isA<RenewPidError>().having((it) => it.error.sourceError, 'Source error should match', 'test'),
      ],
    );

    blocTest<RenewPidBloc, RenewPidState>(
      'ltc66 handles back navigation from RenewPidConfirmPin',
      build: () => RenewPidBloc(
        getPidRenewalUrlUseCase,
        continuePidIssuanceUseCase,
        cancelActiveSessionUseCase,
        getPidCardsUseCase,
        continueFromDigiD: false,
      ),
      seed: () => RenewPidConfirmPin([WalletMockData.textDataAttribute, WalletMockData.textDataAttribute]),
      act: (bloc) => bloc.add(const RenewPidBackPressed()),
      expect: () => [
        RenewPidCheckData(
          availableAttributes: [WalletMockData.textDataAttribute, WalletMockData.textDataAttribute],
          didGoBack: true,
        ),
      ],
    );

    blocTest<RenewPidBloc, RenewPidState>(
      'ltc66 handles network error when getting DigiD URL',
      build: () {
        when(
          getPidRenewalUrlUseCase.invoke(),
        ).thenAnswer((_) async => const Result.error(NetworkError(hasInternet: false, sourceError: 'test')));
        when(cancelActiveSessionUseCase.invoke()).thenAnswer((_) async => const Result.success(null));
        return RenewPidBloc(
          getPidRenewalUrlUseCase,
          continuePidIssuanceUseCase,
          cancelActiveSessionUseCase,
          getPidCardsUseCase,
          continueFromDigiD: false,
        );
      },
      act: (bloc) => bloc.add(const RenewPidLoginWithDigidClicked()),
      expect: () => [
        const RenewPidLoadingDigidUrl(),
        isA<RenewPidError>().having((it) => it.error, 'network', isA<NetworkError>()),
      ],
    );

    blocTest<RenewPidBloc, RenewPidState>(
      'ltc66 handles generic error when getting DigiD URL',
      build: () {
        when(
          getPidRenewalUrlUseCase.invoke(),
        ).thenAnswer((_) async => const Result.error(GenericError('some error', sourceError: 'ex')));
        when(cancelActiveSessionUseCase.invoke()).thenAnswer((_) async => const Result.success(null));
        return RenewPidBloc(
          getPidRenewalUrlUseCase,
          continuePidIssuanceUseCase,
          cancelActiveSessionUseCase,
          getPidCardsUseCase,
          continueFromDigiD: false,
        );
      },
      act: (bloc) => bloc.add(const RenewPidLoginWithDigidClicked()),
      expect: () => [
        const RenewPidLoadingDigidUrl(),
        isA<RenewPidError>(),
      ],
    );

    blocTest<RenewPidBloc, RenewPidState>(
      'ltc66 handles RenewPidPinConfirmationFailed by exposing the contained error and cancelling the session',
      build: () {
        when(cancelActiveSessionUseCase.invoke()).thenAnswer((_) async => const Result.success(null));
        return RenewPidBloc(
          getPidRenewalUrlUseCase,
          continuePidIssuanceUseCase,
          cancelActiveSessionUseCase,
          getPidCardsUseCase,
          continueFromDigiD: false,
        );
      },
      act: (bloc) => bloc.add(const RenewPidPinConfirmationFailed(error: GenericError('fail', sourceError: 'fail'))),
      expect: () => [
        isA<RenewPidError>().having((it) => it.error.sourceError, 'Source error should match', 'fail'),
      ],
      verify: (_) => verify(cancelActiveSessionUseCase.invoke()).called(1),
    );

    blocTest<RenewPidBloc, RenewPidState>(
      'ltc66 emits RenewPidDigidLoginCancelled when DigiD reports user cancellation through RedirectUriError',
      build: () {
        when(cancelActiveSessionUseCase.invoke()).thenAnswer((_) async => const Result.success(null));
        return RenewPidBloc(
          getPidRenewalUrlUseCase,
          continuePidIssuanceUseCase,
          cancelActiveSessionUseCase,
          getPidCardsUseCase,
          continueFromDigiD: false,
        );
      },
      act: (bloc) => bloc.add(
        const RenewPidLoginWithDigidFailed(
          error: RedirectUriError(redirectError: RedirectError.loginRequired, sourceError: 'mock'),
        ),
      ),
      expect: () => [isA<RenewPidDigidLoginCancelled>()],
    );

    blocTest<RenewPidBloc, RenewPidState>(
      'ltc66 emits RenewPidDigidLoginCancelled when RenewPidLoginWithDigidFailed event is added with cancelledByUser = true',
      build: () {
        when(cancelActiveSessionUseCase.invoke()).thenAnswer((_) async => const Result.success(null));
        return RenewPidBloc(
          getPidRenewalUrlUseCase,
          continuePidIssuanceUseCase,
          cancelActiveSessionUseCase,
          getPidCardsUseCase,
          continueFromDigiD: false,
        );
      },
      act: (bloc) => bloc.add(
        const RenewPidLoginWithDigidFailed(
          cancelledByUser: true,
          error: GenericError('cancelled', sourceError: 'test'),
        ),
      ),
      expect: () => [isA<RenewPidDigidLoginCancelled>()],
    );

    test('ltc66 cancels the session before emitting RenewPidDigidLoginCancelled when the user cancels', () async {
      final cancelCompleter = Completer<Result<String?>>();
      when(getPidRenewalUrlUseCase.invoke()).thenAnswer((_) async => const Result.success('mock_auth_url'));
      when(cancelActiveSessionUseCase.invoke()).thenAnswer((_) async => const Result.success(null));
      final bloc = RenewPidBloc(
        getPidRenewalUrlUseCase,
        continuePidIssuanceUseCase,
        cancelActiveSessionUseCase,
        getPidCardsUseCase,
        continueFromDigiD: false,
      );
      addTearDown(bloc.close);

      const awaitingDigid = RenewPidAwaitingDigidAuthentication('mock_auth_url');
      bloc.add(const RenewPidLoginWithDigidClicked());
      await pumpEventQueue();
      expect(bloc.state, awaitingDigid);
      clearInteractions(cancelActiveSessionUseCase); // Ignore the cancellation of any stale session

      when(cancelActiveSessionUseCase.invoke()).thenAnswer((_) => cancelCompleter.future);
      bloc.add(
        const RenewPidLoginWithDigidFailed(
          cancelledByUser: true,
          error: GenericError('cancelled', sourceError: 'test'),
        ),
      );
      await pumpEventQueue();
      verify(cancelActiveSessionUseCase.invoke()).called(1);
      expect(bloc.state, awaitingDigid);

      cancelCompleter.complete(const Result.success(null));
      await pumpEventQueue();
      expect(bloc.state, const RenewPidDigidLoginCancelled());
    });

    blocTest<RenewPidBloc, RenewPidState>(
      'ltc66 emits RenewPidError when the user cancels the DigiD login and cancelling the session fails',
      build: () {
        when(
          cancelActiveSessionUseCase.invoke(),
        ).thenAnswer((_) async => const Result.error(GenericError('cancel failed', sourceError: 'cancel_error')));
        return RenewPidBloc(
          getPidRenewalUrlUseCase,
          continuePidIssuanceUseCase,
          cancelActiveSessionUseCase,
          getPidCardsUseCase,
          continueFromDigiD: false,
        );
      },
      act: (bloc) => bloc.add(
        const RenewPidLoginWithDigidFailed(
          cancelledByUser: true,
          error: GenericError('cancelled', sourceError: 'test'),
        ),
      ),
      expect: () => [
        isA<RenewPidError>().having((it) => it.error.sourceError, 'Source error should match', 'cancel_error'),
      ],
    );

    blocTest<RenewPidBloc, RenewPidState>(
      'ltc66 emits RenewPidDigidMismatch when a WrongIdentityError is received',
      build: () {
        when(
          continuePidIssuanceUseCase.invoke(any),
        ).thenAnswer((_) async => const Result.error(WrongIdentityError(sourceError: 'test')));
        when(cancelActiveSessionUseCase.invoke()).thenAnswer((_) async => const Result.success(null));
        return RenewPidBloc(
          getPidRenewalUrlUseCase,
          continuePidIssuanceUseCase,
          cancelActiveSessionUseCase,
          getPidCardsUseCase,
          continueFromDigiD: false,
        );
      },
      act: (bloc) => bloc.add(const RenewPidContinuePidRenewal('mock_auth_url')),
      expect: () => [
        const RenewPidVerifyingDigidAuthentication(),
        isA<RenewPidDigidMismatch>(),
      ],
    );

    blocTest<RenewPidBloc, RenewPidState>(
      'ltc66 emits RenewPidDigidLoginCancelled when a DeniedPidIssuanceError is received',
      build: () {
        when(
          continuePidIssuanceUseCase.invoke(any),
        ).thenAnswer((_) async => const Result.error(DeniedPidIssuanceError(sourceError: 'test')));
        when(cancelActiveSessionUseCase.invoke()).thenAnswer((_) async => const Result.success(null));
        return RenewPidBloc(
          getPidRenewalUrlUseCase,
          continuePidIssuanceUseCase,
          cancelActiveSessionUseCase,
          getPidCardsUseCase,
          continueFromDigiD: false,
        );
      },
      act: (bloc) => bloc.add(const RenewPidContinuePidRenewal('mock_auth_url')),
      expect: () => [
        const RenewPidVerifyingDigidAuthentication(),
        isA<RenewPidDigidLoginCancelled>(),
      ],
    );

    blocTest<RenewPidBloc, RenewPidState>(
      'navigates back from RenewPidConfirmPinToRetrieve to RenewPidDigidVerified, keeping the session',
      build: () {
        return RenewPidBloc(
          getPidRenewalUrlUseCase,
          continuePidIssuanceUseCase,
          cancelActiveSessionUseCase,
          getPidCardsUseCase,
          continueFromDigiD: false,
        );
      },
      seed: () => const RenewPidConfirmPinToRetrieve(),
      act: (bloc) => bloc.add(const RenewPidBackPressed()),
      expect: () => [const RenewPidDigidVerified(didGoBack: true)],
      verify: (_) => verifyNever(cancelActiveSessionUseCase.invoke()),
    );

    blocTest<RenewPidBloc, RenewPidState>(
      'ltc66 ignores RenewPidContinueToPinPressed when RenewPidDigidVerified is not shown',
      build: () => RenewPidBloc(
        getPidRenewalUrlUseCase,
        continuePidIssuanceUseCase,
        cancelActiveSessionUseCase,
        getPidCardsUseCase,
        continueFromDigiD: false,
      ),
      seed: () => const RenewPidStopped(),
      act: (bloc) => bloc.add(const RenewPidContinueToPinPressed()),
      expect: () => [],
    );

    blocTest<RenewPidBloc, RenewPidState>(
      'does not navigate back while the PID is being retrieved',
      build: () {
        return RenewPidBloc(
          getPidRenewalUrlUseCase,
          continuePidIssuanceUseCase,
          cancelActiveSessionUseCase,
          getPidCardsUseCase,
          continueFromDigiD: false,
        );
      },
      seed: () => const RenewPidConfirmPinToRetrieve(isRetrieving: true),
      act: (bloc) => bloc.add(const RenewPidBackPressed()),
      expect: () => [],
    );

    blocTest<RenewPidBloc, RenewPidState>(
      'allows navigating back again when retrieving the PID did not complete',
      build: () {
        return RenewPidBloc(
          getPidRenewalUrlUseCase,
          continuePidIssuanceUseCase,
          cancelActiveSessionUseCase,
          getPidCardsUseCase,
          continueFromDigiD: false,
        );
      },
      seed: () => const RenewPidConfirmPinToRetrieve(),
      act: (bloc) {
        bloc.add(const RenewPidRetrievalStatusChanged(isRetrieving: true));
        bloc.add(const RenewPidRetrievalStatusChanged(isRetrieving: false));
        bloc.add(const RenewPidBackPressed());
      },
      expect: () => [
        const RenewPidConfirmPinToRetrieve(isRetrieving: true),
        const RenewPidConfirmPinToRetrieve(),
        const RenewPidDigidVerified(didGoBack: true),
      ],
    );

    blocTest<RenewPidBloc, RenewPidState>(
      'emits RenewPidStopped and cancels the session on stop',
      build: () {
        when(cancelActiveSessionUseCase.invoke()).thenAnswer((_) async => const Result.success(null));
        return RenewPidBloc(
          getPidRenewalUrlUseCase,
          continuePidIssuanceUseCase,
          cancelActiveSessionUseCase,
          getPidCardsUseCase,
          continueFromDigiD: false,
        );
      },
      seed: () => const RenewPidDigidVerified(),
      act: (bloc) => bloc.add(const RenewPidStopPressed()),
      expect: () => [const RenewPidStopped()],
      verify: (_) => verify(cancelActiveSessionUseCase.invoke()).called(1),
    );

    blocTest<RenewPidBloc, RenewPidState>(
      'ltc66 retry: RenewPidRetryPressed triggers RenewPidLoginWithDigidClicked flow',
      build: () {
        when(getPidRenewalUrlUseCase.invoke()).thenAnswer((_) async => const Result.success('mock_auth_url'));
        when(cancelActiveSessionUseCase.invoke()).thenAnswer((_) async => const Result.success(null));
        return RenewPidBloc(
          getPidRenewalUrlUseCase,
          continuePidIssuanceUseCase,
          cancelActiveSessionUseCase,
          getPidCardsUseCase,
          continueFromDigiD: false,
        );
      },
      act: (bloc) => bloc.add(const RenewPidRetryPressed()),
      expect: () => [const RenewPidLoadingDigidUrl(), const RenewPidAwaitingDigidAuthentication('mock_auth_url')],
    );
  });
}
