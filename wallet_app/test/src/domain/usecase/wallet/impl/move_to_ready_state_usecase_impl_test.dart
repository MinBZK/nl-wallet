import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/model/wallet_state.dart';
import 'package:wallet/src/domain/usecase/wallet/impl/move_to_ready_state_usecase_impl.dart';
import 'package:wallet/src/domain/usecase/wallet/move_to_ready_state_usecase.dart';

import '../../../../mocks/wallet_mocks.mocks.dart';

void main() {
  late MoveToReadyStateUseCase usecase;
  late MockWalletRepository mockWalletRepository;
  late MockPinRepository mockPinRepository;
  late MockTransferRepository mockTransferRepository;

  setUp(() {
    mockWalletRepository = MockWalletRepository();
    mockPinRepository = MockPinRepository();
    mockTransferRepository = MockTransferRepository();

    usecase = MoveToReadyStateUseCaseImpl(
      mockWalletRepository,
      mockPinRepository,
      mockTransferRepository,
    );
  });

  group('Given wallet is in a state that cannot be moved from', () {
    test('should return true when in WalletStateReady', () async {
      when(mockWalletRepository.getWalletState()).thenAnswer((_) async => const WalletStateReady());
      final result = await usecase.invoke();

      expect(result.value, isTrue);
    });

    for (final state in [
      const WalletStateUnregistered(),
      const WalletStateEmpty(),
      const WalletStateBlocked(BlockedReason.blockedByWalletProvider, canRegisterNewAccount: false),
      const WalletStateInPinChangeFlow(),
    ]) {
      test('should return false when in ${state.runtimeType}', () async {
        when(mockWalletRepository.getWalletState()).thenAnswer((_) async => state);
        final result = await usecase.invoke();

        expect(result.value, isFalse);
      });
    }

    test('should return true when in WalletStateLocked and substate is ready', () async {
      when(mockWalletRepository.getWalletState()).thenAnswer((_) async => const WalletStateLocked(WalletStateReady()));
      final result = await usecase.invoke();

      expect(result.value, isTrue);
    });

    test('should return false when in WalletStateLocked and substate is not ready', () async {
      when(mockWalletRepository.getWalletState()).thenAnswer((_) async => const WalletStateLocked(WalletStateEmpty()));
      final result = await usecase.invoke();

      expect(result.value, isFalse);
    });
  });

  group('Given wallet is in a state that should throw an error', () {
    for (final state in [
      const WalletStateTransferPossible(),
      const WalletStateTransferring(TransferRole.destination),
    ]) {
      test('should throw an exception when in ${state.runtimeType}', () async {
        when(mockWalletRepository.getWalletState()).thenAnswer((_) async => state);
        final result = await usecase.invoke();

        expect(result.hasError, isTrue);
      });
    }
  });

  group('Given wallet is in a flow that needs to be cancelled', () {
    test('should cancel disclosure when in WalletStateInDisclosureFlow', () async {
      when(mockWalletRepository.getWalletState()).thenAnswer((_) async => const WalletStateInDisclosureFlow());
      await usecase.invoke();

      verify(mockWalletRepository.cancelSession()).called(1);
    });

    test('should cancel issuance when in WalletStateInIssuanceFlow', () async {
      when(
        mockWalletRepository.getWalletState(),
      ).thenAnswer((_) async => const WalletStateInIssuanceFlow());
      await usecase.invoke();

      verify(mockWalletRepository.cancelSession()).called(1);
    });

    test('should cancel pin recovery when in WalletStateInPinRecoveryFlow', () async {
      when(
        mockWalletRepository.getWalletState(),
      ).thenAnswer(
        (_) async => const WalletStateInPinRecoveryFlow(),
      );
      await usecase.invoke();

      verify(mockPinRepository.cancelPinRecovery()).called(1);
    });

    test('should cancel transfer when in WalletStateTransferring(source)', () async {
      when(
        mockWalletRepository.getWalletState(),
      ).thenAnswer(
        (_) async => const WalletStateTransferring(TransferRole.source),
      );
      await usecase.invoke();

      verify(mockTransferRepository.cancelWalletTransfer()).called(1);
    });
  });
}
