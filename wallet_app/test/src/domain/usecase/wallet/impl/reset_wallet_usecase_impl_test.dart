import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:wallet/src/domain/usecase/wallet/impl/reset_wallet_usecase_impl.dart';

import '../../../../mocks/wallet_mocks.mocks.dart';

void main() {
  late MockWalletRepository mockWalletRepository;
  late ResetWalletUseCaseImpl resetWalletUseCase;

  setUp(() async {
    mockWalletRepository = MockWalletRepository();
    resetWalletUseCase = ResetWalletUseCaseImpl(mockWalletRepository, SharedPreferences.getInstance);
  });

  tearDown(() async {
    SharedPreferences.resetStatic();
  });

  test('should call walletRepository.reset', () async {
    // Setup
    SharedPreferences.setMockInitialValues({'test': true});
    final prefs = await SharedPreferences.getInstance();

    expect(prefs.containsKey('test'), isTrue); // Verify setup succeeded

    await resetWalletUseCase.invoke();

    // Verify
    // Reset method on the repositories was called exactly once.
    verify(mockWalletRepository.resetWallet()).called(1);
    // Shared preferences are reset
    expect(prefs.containsKey('test'), isFalse);
  });

  test('should complete successfully when walletRepository.reset completes', () async {
    final future = resetWalletUseCase.invoke();

    // Expect that the future returned by invoke() completes without an error.
    await expectLater(future, completes);
  });

  test('should throw StateError when walletRepository.reset throws', () async {
    when(mockWalletRepository.resetWallet()).thenThrow(Exception('Failed to reset wallet'));

    final future = resetWalletUseCase.invoke();

    // Assert a StateError (which crashes the app) is thrown. As resetting is crucial and not allowed to fail.
    await expectLater(future, throwsA(isA<StateError>()));
  });
}
