import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/data/repository/biometric/core/core_biometric_repository.dart';

import '../../../../mocks/wallet_mocks.dart';

void main() {
  late MockTypedWalletCore mockTypedWalletCore;
  late CoreBiometricRepository repository;

  setUp(() {
    mockTypedWalletCore = MockTypedWalletCore();
    repository = CoreBiometricRepository(mockTypedWalletCore);
  });

  test('should enable biometric login on core when calling enableBiometricLogin', () async {
    await repository.enableBiometricLogin();
    verify(mockTypedWalletCore.setBiometricUnlock(enabled: true)).called(1);
  });

  test('should disable biometric login on core when calling disableBiometricLogin', () async {
    await repository.disableBiometricLogin();
    verify(mockTypedWalletCore.setBiometricUnlock(enabled: false)).called(1);
  });

  test('should fetch the biometric state through core', () async {
    when(mockTypedWalletCore.isBiometricLoginEnabled()).thenAnswer((_) async => true);
    final result = await repository.isBiometricLoginEnabled();

    expect(result, isTrue);
  });
}
