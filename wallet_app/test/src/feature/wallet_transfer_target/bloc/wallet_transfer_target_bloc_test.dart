import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/domain/model/transfer/transfer_session_state.dart';
import 'package:wallet/src/feature/wallet_transfer_target/bloc/wallet_transfer_target_bloc.dart';
import 'package:wallet/src/wallet_core/error/core_error.dart';

import '../../../mocks/wallet_mocks.dart';

void main() {
  late MockInitWalletTransferUseCase mockInitWalletTransferUseCase;
  late MockObserveTransferSessionStateUseCase mockObserveTransferSessionStateUseCase;
  late MockCancelWalletTransferUseCase mockCancelWalletTransferUseCase;
  late MockSkipWalletTransferUseCase mockSkipWalletTransferUseCase;
  late MockReceiveWalletTransferUseCase mockReceiveWalletTransferUseCase;
  late MockAutoLockService mockAutoLockService;

  setUp(() {
    mockInitWalletTransferUseCase = MockInitWalletTransferUseCase();
    mockObserveTransferSessionStateUseCase = MockObserveTransferSessionStateUseCase();
    mockCancelWalletTransferUseCase = MockCancelWalletTransferUseCase();
    mockSkipWalletTransferUseCase = MockSkipWalletTransferUseCase();
    mockReceiveWalletTransferUseCase = MockReceiveWalletTransferUseCase();
    mockAutoLockService = MockAutoLockService();
  });

  WalletTransferTargetBloc createBloc() => WalletTransferTargetBloc(
    mockInitWalletTransferUseCase,
    mockObserveTransferSessionStateUseCase,
    mockCancelWalletTransferUseCase,
    mockSkipWalletTransferUseCase,
    mockReceiveWalletTransferUseCase,
    mockAutoLockService,
  );

  blocTest<WalletTransferTargetBloc, WalletTransferTargetState>(
    'ltc61 ltc64 should have the initial state',
    build: createBloc,
    verify: (bloc) => expect(bloc.state, const WalletTransferIntroduction()),
  );

  group('WalletTransferOptInEvent', () {
    const qrData = 'test_qr_data';

    blocTest<WalletTransferTargetBloc, WalletTransferTargetState>(
      'ltc61 ltc64 should complete the happy path',
      setUp: () {
        when(mockInitWalletTransferUseCase.invoke()).thenAnswer((_) async => const Result.success(qrData));
        when(mockObserveTransferSessionStateUseCase.invoke()).thenAnswer(
          (_) => Stream.fromIterable([
            TransferSessionState.created,
            TransferSessionState.paired,
            TransferSessionState.confirmed,
            TransferSessionState.uploaded,
            TransferSessionState.success,
          ]),
        );
      },
      build: createBloc,
      act: (bloc) => bloc.add(const WalletTransferOptInEvent()),
      expect: () => [
        const WalletTransferLoadingQrData(),
        const WalletTransferAwaitingQrScan(qrData),
        const WalletTransferAwaitingConfirmation(),
        const WalletTransferTransferring(isReceiving: false),
        const WalletTransferTransferring(isReceiving: true),
        const WalletTransferSuccess(),
      ],
    );

    blocTest<WalletTransferTargetBloc, WalletTransferTargetState>(
      'ltc61 ltc64 should handle prepare transfer failing with GenericError',
      setUp: () => when(
        mockInitWalletTransferUseCase.invoke(),
      ).thenAnswer((_) async => const Result.error(GenericError('prepare_fail', sourceError: 'prepare'))),
      build: createBloc,
      act: (bloc) => bloc.add(const WalletTransferOptInEvent()),
      expect: () => [
        const WalletTransferLoadingQrData(),
        isA<WalletTransferError>().having((e) => e.error, 'error', isA<GenericError>()),
      ],
    );

    blocTest<WalletTransferTargetBloc, WalletTransferTargetState>(
      'ltc61 ltc64 should handle prepare transfer failing with NetworkError',
      setUp: () => when(mockInitWalletTransferUseCase.invoke()).thenAnswer(
        (_) async => const Result.error(NetworkError(hasInternet: false, sourceError: 'prepare_fail_network')),
      ),
      build: createBloc,
      act: (bloc) => bloc.add(const WalletTransferOptInEvent()),
      expect: () => [
        const WalletTransferLoadingQrData(),
        isA<WalletTransferError>()
            .having((it) => it.error, 'network', isA<NetworkError>())
            .having((it) => (it.error as NetworkError).hasInternet, 'no internet', isFalse),
      ],
    );

    blocTest<WalletTransferTargetBloc, WalletTransferTargetState>(
      'ltc61 ltc64 should handle the status stream emitting WalletTransferStatus.error after scan',
      setUp: () {
        when(mockInitWalletTransferUseCase.invoke()).thenAnswer((_) async => const Result.success(qrData));
        when(mockObserveTransferSessionStateUseCase.invoke()).thenAnswer(
          (_) => Stream.fromIterable([
            TransferSessionState.created,
            TransferSessionState.error,
          ]),
        );
      },
      build: createBloc,
      act: (bloc) => bloc.add(const WalletTransferOptInEvent()),
      expect: () => [
        const WalletTransferLoadingQrData(),
        const WalletTransferAwaitingQrScan(qrData),
        isA<WalletTransferFailed>(),
      ],
    );

    blocTest<WalletTransferTargetBloc, WalletTransferTargetState>(
      'ltc61 ltc64 should handle the status stream itself throwing an exception after scan',
      setUp: () {
        when(mockInitWalletTransferUseCase.invoke()).thenAnswer((_) async => const Result.success(qrData));
        when(
          mockObserveTransferSessionStateUseCase.invoke(),
        ).thenAnswer((_) => Stream.error(Exception('Stream failed')));
      },
      build: createBloc,
      act: (bloc) => bloc.add(const WalletTransferOptInEvent()),
      expect: () => [
        const WalletTransferLoadingQrData(),
        const WalletTransferAwaitingQrScan(qrData),
        isA<WalletTransferError>().having((e) => e.error.sourceError, 'sourceError', isA<Exception>()),
      ],
    );

    blocTest<WalletTransferTargetBloc, WalletTransferTargetState>(
      'ltc61 ltc64 should emit WalletTransferNetworkError when the status stream throws NetworkError',
      setUp: () {
        when(mockInitWalletTransferUseCase.invoke()).thenAnswer((_) async => const Result.success(qrData));
        when(
          mockObserveTransferSessionStateUseCase.invoke(),
        ).thenAnswer(
          (_) => Stream.error(const NetworkError(hasInternet: false, sourceError: CoreNetworkError('network error'))),
        );
      },
      build: createBloc,
      act: (bloc) => bloc.add(const WalletTransferOptInEvent()),
      expect: () => [
        const WalletTransferLoadingQrData(),
        const WalletTransferAwaitingQrScan(qrData),
        isA<WalletTransferError>().having((it) => it.error, 'network', isA<NetworkError>()),
      ],
    );
  });

  blocTest<WalletTransferTargetBloc, WalletTransferTargetState>(
    'ltc61 ltc64 should call the skip use case and emit nothing on WalletTransferOptOutEvent',
    build: createBloc,
    act: (bloc) => bloc.add(const WalletTransferOptOutEvent()),
    expect: () => [],
    verify: (_) {
      verify(mockSkipWalletTransferUseCase.invoke()).called(1);
    },
  );

  group('WalletTransferStopRequestedEvent', () {
    const qrData = 'test_qr_data_for_stop';
    blocTest<WalletTransferTargetBloc, WalletTransferTargetState>(
      'ltc61 ltc64 should handle events from the WalletTransferAwaitingQrScan state',
      setUp: () {
        when(mockInitWalletTransferUseCase.invoke()).thenAnswer((_) async => const Result.success(qrData));
        // Let status stream emit waitingForScan to reach the desired state
        when(
          mockObserveTransferSessionStateUseCase.invoke(),
        ).thenAnswer((_) => Stream.value(TransferSessionState.created).asBroadcastStream());
        when(mockCancelWalletTransferUseCase.invoke()).thenAnswer((_) async => const Result.success(null));
      },
      build: createBloc,
      act: (bloc) async {
        bloc.add(const WalletTransferOptInEvent());
        await untilCalled(mockObserveTransferSessionStateUseCase.invoke()); // Ensure OptIn processing starts
        await pumpEventQueue(); // Allow stream to emit and bloc to process
        bloc.add(const WalletTransferStopRequestedEvent());
      },
      expect: () => [
        const WalletTransferLoadingQrData(),
        const WalletTransferAwaitingQrScan(qrData),
        const WalletTransferStopped(),
      ],
      verify: (_) {
        verify(mockCancelWalletTransferUseCase.invoke()).called(1);
      },
    );
  });

  blocTest<WalletTransferTargetBloc, WalletTransferTargetState>(
    'ltc61 ltc64 should emit WalletTransferIntroduction with didGoBack true on WalletTransferRestartEvent',
    build: createBloc,
    act: (bloc) => bloc.add(const WalletTransferRestartEvent()),
    expect: () => [const WalletTransferIntroduction(didGoBack: true)],
  );

  group('WalletTransferBackPressedEvent', () {
    const qrData = 'test_qr_data_for_back';
    blocTest<WalletTransferTargetBloc, WalletTransferTargetState>(
      'ltc61 ltc64 should navigate from WalletTransferAwaitingQrScan state (canGoBack is true)',
      setUp: () {
        when(mockInitWalletTransferUseCase.invoke()).thenAnswer((_) async => const Result.success(qrData));
        when(
          mockObserveTransferSessionStateUseCase.invoke(),
        ).thenAnswer((_) => Stream.value(TransferSessionState.created).asBroadcastStream());
      },
      build: createBloc,
      act: (bloc) async {
        bloc.add(const WalletTransferOptInEvent());
        await untilCalled(mockObserveTransferSessionStateUseCase.invoke());
        await pumpEventQueue();
        bloc.add(const WalletTransferBackPressedEvent());
      },
      expect: () => [
        const WalletTransferLoadingQrData(),
        const WalletTransferAwaitingQrScan(qrData),
        const WalletTransferIntroduction(didGoBack: true),
      ],
    );

    blocTest<WalletTransferTargetBloc, WalletTransferTargetState>(
      'ltc61 ltc64 should not navigate from WalletTransferTransferring state (canGoBack is false)',
      setUp: () {
        when(mockInitWalletTransferUseCase.invoke()).thenAnswer((_) async => const Result.success(qrData));
        when(mockObserveTransferSessionStateUseCase.invoke()).thenAnswer(
          (_) => Stream.fromIterable([
            TransferSessionState.created,
            TransferSessionState.confirmed,
            TransferSessionState.uploaded,
          ]).asBroadcastStream(),
        );
        when(
          mockReceiveWalletTransferUseCase.invoke(),
        ).thenAnswer((_) async {
          await pumpEventQueue();
          return const Result.success(null);
        });
      },
      build: createBloc,
      act: (bloc) async {
        bloc.add(const WalletTransferOptInEvent());
        await untilCalled(mockObserveTransferSessionStateUseCase.invoke());
        await pumpEventQueue(); // ensure transferring state is reached
        bloc.add(const WalletTransferBackPressedEvent());
        await pumpEventQueue(); // ensure success state is reached
      },
      expect: () => [
        // only initial opt-in states, no change from back press
        const WalletTransferLoadingQrData(),
        const WalletTransferAwaitingQrScan(qrData),
        const WalletTransferTransferring(isReceiving: false),
        const WalletTransferTransferring(isReceiving: true),
        const WalletTransferSuccess(),
      ],
    );
  });

  blocTest(
    'ltc61 ltc64 should re-enable autolock when the bloc is closed',
    setUp: () => reset(mockAutoLockService),
    build: createBloc,
    verify: (bloc) {
      expect(bloc.isClosed, isTrue, reason: 'BLoC should (automatically) be closed');
      verify(mockAutoLockService.setAutoLock(enabled: true)).called(1);
    },
  );
}
