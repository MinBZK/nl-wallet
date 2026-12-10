import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/usecase/demo/impl/is_demo_transfer_enabled_usecase_impl.dart';
import 'package:wallet/src/domain/usecase/demo/is_demo_transfer_enabled_usecase.dart';

import '../../../../mocks/wallet_mocks.mocks.dart';

void main() {
  late MockDemoSettingsStore mockDemoSettingsStore;

  late IsDemoTransferEnabledUseCase usecase;

  setUp(() {
    mockDemoSettingsStore = MockDemoSettingsStore();

    usecase = IsDemoTransferEnabledUseCaseImpl(mockDemoSettingsStore);
  });

  test('should return the stored value', () async {
    when(mockDemoSettingsStore.getEnableTransfer()).thenAnswer((_) async => true);

    final result = await usecase.invoke();

    expect(result.value, isTrue);
  });

  test('should return an error when the store throws', () async {
    when(mockDemoSettingsStore.getEnableTransfer()).thenThrow(StateError('failed'));

    final result = await usecase.invoke();

    expect(result.hasError, isTrue);
  });
}
