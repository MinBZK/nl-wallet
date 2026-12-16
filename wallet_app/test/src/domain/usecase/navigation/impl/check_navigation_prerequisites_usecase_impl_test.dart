import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/model/navigation/navigation_request.dart';
import 'package:wallet/src/domain/model/wallet_state.dart';
import 'package:wallet/src/domain/usecase/navigation/impl/check_navigation_prerequisites_usecase_impl.dart';

import '../../../../mocks/wallet_mocks.dart';

void main() {
  late MockWalletRepository mockWalletRepository;

  late CheckNavigationPrerequisitesUseCaseImpl usecase;

  setUp(() {
    mockWalletRepository = MockWalletRepository();
    usecase = CheckNavigationPrerequisitesUseCaseImpl(mockWalletRepository);
  });

  test('should NOT meet conditions when walletUnlocked is required and wallet is currently locked', () async {
    when(mockWalletRepository.isLockedStream).thenAnswer((_) => Stream.value(true));
    final result = await usecase.invoke([NavigationPrerequisite.walletUnlocked]);

    expect(result, isFalse);
  });

  test('should meet conditions when walletUnlocked is required and wallet is currently unlocked', () async {
    when(mockWalletRepository.isLockedStream).thenAnswer((_) => Stream.value(false));
    final result = await usecase.invoke([NavigationPrerequisite.walletUnlocked]);

    expect(result, isTrue);
  });

  test(
    'should NOT meet conditions when walletInitialized is required and wallet is currently not initialized',
    () async {
      when(mockWalletRepository.isRegistered()).thenAnswer((_) async => false);
      final result = await usecase.invoke([NavigationPrerequisite.walletInitialized]);

      expect(result, isFalse);
    },
  );

  test('should meet conditions when walletInitialized is required and wallet is currently initialized', () async {
    when(mockWalletRepository.isRegistered()).thenAnswer((_) async => true);
    final result = await usecase.invoke([NavigationPrerequisite.walletInitialized]);

    expect(result, isTrue);
  });

  test('should NOT meet conditions when pidInitialized is required and wallet does not contain pid', () async {
    when(mockWalletRepository.containsPid()).thenAnswer((_) async => false);
    final result = await usecase.invoke([NavigationPrerequisite.pidInitialized]);

    expect(result, isFalse);
  });

  test('should meet conditions when pidInitialized is required and wallet contains pid', () async {
    when(mockWalletRepository.containsPid()).thenAnswer((_) async => true);
    final result = await usecase.invoke([NavigationPrerequisite.pidInitialized]);

    expect(result, isTrue);
  });

  test('should NOT meet conditions when walletInReadyState is required and wallet is NOT in ready state', () async {
    when(mockWalletRepository.getWalletState()).thenAnswer((_) async => const WalletStateEmpty());
    final result = await usecase.invoke([NavigationPrerequisite.walletInReadyState]);

    expect(result, isFalse);
  });

  test('should meet conditions when walletInReadyState is required and wallet is in ready state', () async {
    when(mockWalletRepository.getWalletState()).thenAnswer((_) async => const WalletStateReady());
    final result = await usecase.invoke([NavigationPrerequisite.walletInReadyState]);

    expect(result, isTrue);
  });

  test(
    'should NOT meet conditions when walletInIssuanceState is required and wallet is NOT in issuance state',
    () async {
      when(mockWalletRepository.getWalletState()).thenAnswer((_) async => const WalletStateReady());
      final result = await usecase.invoke([NavigationPrerequisite.walletInIssuanceState]);

      expect(result, isFalse);
    },
  );

  test('should meet conditions when walletInIssuanceState is required and wallet is in issuance state', () async {
    when(mockWalletRepository.getWalletState()).thenAnswer((_) async => const WalletStateInIssuanceFlow());
    final result = await usecase.invoke([NavigationPrerequisite.walletInIssuanceState]);

    expect(result, isTrue);
  });

  test('should return true when no prerequisites are specified', () async {
    when(mockWalletRepository.containsPid()).thenAnswer((_) async => true);
    final result = await usecase.invoke([]);

    expect(result, isTrue);
  });
}
