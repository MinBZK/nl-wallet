import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:rxdart/rxdart.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/domain/model/transfer/transfer_session_state.dart';
import 'package:wallet/src/feature/wallet_transfer_source/bloc/wallet_transfer_source_bloc.dart';

import '../../../mocks/wallet_mocks.dart';

void main() {
  late MockPairWalletTransferUseCase mockPairWalletTransferUseCase;
  late MockObserveTransferSessionStateUseCase mockObserveTransferSessionStateUseCase;
  late MockCancelWalletTransferUseCase mockCancelWalletTransferUseCase;
  late MockStartWalletTransferUseCase mockStartWalletTransferUseCase;
  late MockAutoLockService mockAutoLockService;

  setUp(() {
    mockPairWalletTransferUseCase = MockPairWalletTransferUseCase();
    mockObserveTransferSessionStateUseCase = MockObserveTransferSessionStateUseCase();
    mockCancelWalletTransferUseCase = MockCancelWalletTransferUseCase();
    mockStartWalletTransferUseCase = MockStartWalletTransferUseCase();
    mockAutoLockService = MockAutoLockService();
  });

  WalletTransferSourceBloc createBloc() {
    return WalletTransferSourceBloc(
      mockPairWalletTransferUseCase,
      mockObserveTransferSessionStateUseCase,
      mockCancelWalletTransferUseCase,
      mockStartWalletTransferUseCase,
      mockAutoLockService,
    );
  }

  blocTest(
    'should have the initial state',
    build: createBloc,
    verify: (bloc) => expect(bloc.state, const WalletTransferInitial()),
  );

  blocTest(
    'should emit WalletTransferGenericError when transfer can not be acknowledged',
    setUp: () => when(
      mockPairWalletTransferUseCase.invoke(any),
    ).thenAnswer((_) async => const Result.error(GenericError('', sourceError: 'test'))),
    build: createBloc,
    act: (bloc) => bloc.add(const WalletTransferAcknowledgeTransferEvent('https://example.org/transfer')),
    expect: () => [
      isA<WalletTransferLoading>(),
      isA<WalletTransferError>(),
    ],
  );

  blocTest(
    'should complete the happy path',
    setUp: () {
      when(mockPairWalletTransferUseCase.invoke(any)).thenAnswer((_) async => const Result.success(null));
      when(mockObserveTransferSessionStateUseCase.invoke()).thenAnswer(
        (_) => Stream.fromIterable([
          TransferSessionState.confirmed,
          TransferSessionState.uploaded,
          TransferSessionState.success,
        ]).delay(const Duration(milliseconds: 10)),
      );
    },
    build: createBloc,
    act: (bloc) async {
      bloc.add(const WalletTransferAcknowledgeTransferEvent('https://example.org/transfer'));
      await pumpEventQueue();
      bloc.add(const WalletTransferAgreeEvent());
      await pumpEventQueue();
      bloc.add(const WalletTransferPinConfirmedEvent());
      await bloc.stream.firstWhere((state) => state is WalletTransferSuccess);
    },
    expect: () => [
      // Initial state
      isA<WalletTransferLoading>(),
      // State once [WalletTransferAcknowledgeTransferEvent] is processed
      isA<WalletTransferIntroduction>(),
      // State once [WalletTransferAgreeEvent] is processed
      isA<WalletTransferConfirmPin>(),
      // State once [WalletTransferPinConfirmedEvent] is processed
      isA<WalletTransferTransferring>(),
      // State after [readyForTransferConfirmed] is processed (which calls StartWalletTransferUseCase)
      isA<WalletTransferSuccess>(),
    ],
    verify: (bloc) => verify(mockStartWalletTransferUseCase.invoke()).called(1),
  );

  blocTest(
    'should handle a network error that occurs during transfer',
    setUp: () {
      when(mockPairWalletTransferUseCase.invoke(any)).thenAnswer((_) async => const Result.success(null));
      when(mockObserveTransferSessionStateUseCase.invoke()).thenAnswer(
        (_) => Stream.fromIterable([
          TransferSessionState.confirmed,
        ]).delay(const Duration(milliseconds: 10)),
      );
      when(
        mockStartWalletTransferUseCase.invoke(),
      ).thenAnswer((_) async => const Result.error(NetworkError(hasInternet: false, sourceError: 'test')));
    },
    build: createBloc,
    act: (bloc) async {
      bloc.add(const WalletTransferAcknowledgeTransferEvent('https://example.org/transfer'));
      await pumpEventQueue();
      bloc.add(const WalletTransferAgreeEvent());
      await pumpEventQueue();
      bloc.add(const WalletTransferPinConfirmedEvent());
      await bloc.stream.firstWhere((state) => state is WalletTransferError);
    },
    expect: () => [
      // Initial state
      isA<WalletTransferLoading>(),
      // State once [WalletTransferAcknowledgeTransferEvent] is processed
      isA<WalletTransferIntroduction>(),
      // State once [WalletTransferAgreeEvent] is processed
      isA<WalletTransferConfirmPin>(),
      // State once [WalletTransferPinConfirmedEvent] is processed
      isA<WalletTransferTransferring>(),
      // State after [readyForTransferConfirmed] is processed (which calls StartWalletTransferUseCase)
      isA<WalletTransferError>().having((it) => it.error, 'network', isA<NetworkError>()),
    ],
    verify: (bloc) => verify(mockStartWalletTransferUseCase.invoke()).called(1),
  );

  blocTest(
    'should handle the stop requested event',
    setUp: () => when(mockCancelWalletTransferUseCase.invoke()).thenAnswer((_) async => const Result.success(null)),
    build: createBloc,
    act: (bloc) => bloc.add(const WalletTransferStopRequestedEvent()),
    expect: () => [isA<WalletTransferCancelling>(), isA<WalletTransferStopped>()],
    verify: (_) => verify(mockCancelWalletTransferUseCase.invoke()).called(1),
  );

  blocTest(
    'should handle the back pressed event from confirm pin',
    build: createBloc,
    act: (bloc) async {
      bloc.add(const WalletTransferAcknowledgeTransferEvent('https://example.org/transfer'));
      await pumpEventQueue();
      bloc.add(const WalletTransferAgreeEvent());
      await pumpEventQueue();
      bloc.add(const WalletTransferBackPressedEvent());
    },
    expect: () => [
      isA<WalletTransferLoading>(),
      isA<WalletTransferIntroduction>(),
      isA<WalletTransferConfirmPin>(),
      isA<WalletTransferIntroduction>().having((it) => it.didGoBack, 'didGoBack is true', true),
    ],
  );

  blocTest(
    'should handle a transfer that failed with a generic error',
    setUp: () {
      when(mockPairWalletTransferUseCase.invoke(any)).thenAnswer((_) async => const Result.success(null));
      when(
        mockObserveTransferSessionStateUseCase.invoke(),
      ).thenAnswer((_) => Stream.value(TransferSessionState.error).delay(const Duration(milliseconds: 10)));
    },
    build: createBloc,
    act: (bloc) async {
      bloc.add(const WalletTransferAcknowledgeTransferEvent('https://example.org/transfer'));
      await pumpEventQueue();
      bloc.add(const WalletTransferAgreeEvent());
      await pumpEventQueue();
      bloc.add(const WalletTransferPinConfirmedEvent());
      await bloc.stream.firstWhere((state) => state is WalletTransferFailed);
    },
    expect: () => [
      isA<WalletTransferLoading>(),
      isA<WalletTransferIntroduction>(),
      isA<WalletTransferConfirmPin>(),
      isA<WalletTransferTransferring>(),
      isA<WalletTransferFailed>(),
    ],
  );

  blocTest(
    'should allow the transfer to be cancelled by the destination',
    setUp: () {
      when(mockPairWalletTransferUseCase.invoke(any)).thenAnswer((_) async => const Result.success(null));
      when(
        mockObserveTransferSessionStateUseCase.invoke(),
      ).thenAnswer((_) => Stream.value(TransferSessionState.cancelled).delay(const Duration(milliseconds: 10)));
    },
    build: createBloc,
    act: (bloc) async {
      bloc.add(const WalletTransferAcknowledgeTransferEvent('https://example.org/transfer'));
      await bloc.stream.firstWhere((state) => state is WalletTransferStopped);
    },
    expect: () => [
      isA<WalletTransferLoading>(),
      isA<WalletTransferIntroduction>(),
      isA<WalletTransferStopped>(),
    ],
  );

  blocTest(
    'should emit WalletTransferNetworkError when the get status throws a NetworkError when bloc',
    setUp: () {
      when(mockPairWalletTransferUseCase.invoke(any)).thenAnswer((_) async => const Result.success(null));
      when(
        mockObserveTransferSessionStateUseCase.invoke(),
      ).thenAnswer(
        (_) async* {
          await untilCalled(mockStartWalletTransferUseCase.invoke());
          throw const NetworkError(hasInternet: false, sourceError: 'network_error');
        },
      );
    },
    build: createBloc,
    act: (bloc) async {
      bloc.add(const WalletTransferAcknowledgeTransferEvent('https://example.org/transfer'));
      await pumpEventQueue();
      bloc.add(const WalletTransferAgreeEvent());
      await pumpEventQueue();
      bloc.add(const WalletTransferPinConfirmedEvent());
      await bloc.stream.firstWhere((state) => state is WalletTransferError);
    },
    expect: () => [
      isA<WalletTransferLoading>(),
      isA<WalletTransferIntroduction>(),
      isA<WalletTransferConfirmPin>(),
      isA<WalletTransferTransferring>(),
      isA<WalletTransferError>().having((it) => it.error, 'network', isA<NetworkError>()),
    ],
  );

  blocTest(
    'should end up in the stopped state when _startWalletTransferUseCase throws an error after being cancelled',
    setUp: () {
      when(mockPairWalletTransferUseCase.invoke(any)).thenAnswer((_) async => const Result.success(null));
      when(
        mockObserveTransferSessionStateUseCase.invoke(),
      ).thenAnswer((_) => Stream.value(TransferSessionState.cancelled));
    },
    build: createBloc,
    act: (bloc) {
      // Arrange _startWalletTransferUseCase to throw an error
      when(mockStartWalletTransferUseCase.invoke()).thenAnswer(
        (_) async => const Result.error(GenericError('test_error', sourceError: 'test')),
      );
      // Simulate the PinConfirmed, which moves state to [WalletTransferTransferring] and calls _startWalletTransferUseCase
      bloc.add(const WalletTransferPinConfirmedEvent());
    },
    expect: () => [
      isA<WalletTransferTransferring>(),
      isA<WalletTransferStopped>(),
    ],
    verify: (bloc) {
      // Verify transfer session state is queried
      verify(mockObserveTransferSessionStateUseCase.invoke()).called(1);
    },
  );

  blocTest(
    'should re-enable autolock when the bloc is closed',
    setUp: () => reset(mockAutoLockService),
    build: createBloc,
    verify: (bloc) {
      expect(bloc.isClosed, isTrue, reason: 'BLoC should (automatically) be closed');
      verify(mockAutoLockService.setAutoLock(enabled: true)).called(1);
    },
  );

  group('WalletStopRequestReason', () {
    blocTest(
      'should be propagated when event contains a reason',
      setUp: () => when(mockCancelWalletTransferUseCase.invoke()).thenAnswer((_) async => const Result.success(null)),
      build: createBloc,
      act: (bloc) => bloc.add(const WalletTransferStopRequestedEvent(reason: WalletStopRequestReason.pinRecovery)),
      expect: () => [
        isA<WalletTransferCancelling>(),
        isA<WalletTransferStopped>().having((state) => state.reason, 'reason', WalletStopRequestReason.pinRecovery),
      ],
      verify: (_) => verify(mockCancelWalletTransferUseCase.invoke()).called(1),
    );

    blocTest(
      'should default to .generic when the event does not contain an explicit reason',
      setUp: () => when(mockCancelWalletTransferUseCase.invoke()).thenAnswer((_) async => const Result.success(null)),
      build: createBloc,
      act: (bloc) => bloc.add(const WalletTransferStopRequestedEvent()),
      expect: () => [
        isA<WalletTransferCancelling>(),
        isA<WalletTransferStopped>().having((s) => s.reason, 'reason', WalletStopRequestReason.generic),
      ],
      verify: (_) => verify(mockCancelWalletTransferUseCase.invoke()).called(1),
    );
  });
}
