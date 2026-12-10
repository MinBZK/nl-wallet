import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/usecase/wallet/impl/is_wallet_registered_and_unlocked_usecase_impl.dart';

import '../../../../mocks/wallet_mocks.mocks.dart';

void main() {
  test('should return false when the wallet is not registered and locked', () async {
    final mockWalletRepository = MockWalletRepository();
    when(mockWalletRepository.isRegistered()).thenAnswer((_) async => false);
    when(mockWalletRepository.isLockedStream).thenAnswer((_) => Stream.value(true));
    final usecase = IsWalletRegisteredAndUnlockedUseCaseImpl(mockWalletRepository);
    final result = await usecase.invoke();

    expect(result, isFalse);
  });

  test('should return false when the wallet is registered and locked', () async {
    final mockWalletRepository = MockWalletRepository();
    when(mockWalletRepository.isRegistered()).thenAnswer((_) async => true);
    when(mockWalletRepository.isLockedStream).thenAnswer((_) => Stream.value(true));
    final usecase = IsWalletRegisteredAndUnlockedUseCaseImpl(mockWalletRepository);
    final result = await usecase.invoke();

    expect(result, isFalse);
  });

  test('should return true when the wallet is registered and unlocked', () async {
    final mockWalletRepository = MockWalletRepository();
    when(mockWalletRepository.isRegistered()).thenAnswer((_) async => true);
    when(mockWalletRepository.isLockedStream).thenAnswer((_) => Stream.value(false));
    final usecase = IsWalletRegisteredAndUnlockedUseCaseImpl(mockWalletRepository);
    final result = await usecase.invoke();

    expect(result, isTrue);
  });

  test(
    'should return false when the wallet is not registered and unlocked (this state should not occur in practice)',
    () async {
      final mockWalletRepository = MockWalletRepository();
      when(mockWalletRepository.isRegistered()).thenAnswer((_) async => false);
      when(mockWalletRepository.isLockedStream).thenAnswer((_) => Stream.value(false));
      final usecase = IsWalletRegisteredAndUnlockedUseCaseImpl(mockWalletRepository);
      final result = await usecase.invoke();

      expect(result, isFalse);
    },
  );

  test('should throw a StateError when the check fails', () async {
    final mockWalletRepository = MockWalletRepository();
    when(mockWalletRepository.isRegistered()).thenAnswer((_) async => throw Exception());
    final usecase = IsWalletRegisteredAndUnlockedUseCaseImpl(mockWalletRepository);

    await expectLater(usecase.invoke, throwsA(isA<StateError>()));
  });
}
