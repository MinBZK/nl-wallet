import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/usecase/demo/impl/set_demo_transfer_enabled_usecase_impl.dart';
import 'package:wallet/src/domain/usecase/demo/set_demo_transfer_enabled_usecase.dart';

import '../../../../mocks/wallet_mocks.mocks.dart';

void main() {
  late MockDemoSettingsStore mockDemoSettingsStore;

  late SetDemoTransferEnabledUseCase usecase;

  setUp(() {
    mockDemoSettingsStore = MockDemoSettingsStore();

    usecase = SetDemoTransferEnabledUseCaseImpl(mockDemoSettingsStore);
  });

  test('should persist the value in the store', () async {
    final result = await usecase.invoke(enabled: true);

    expect(result.hasError, isFalse);
    verify(mockDemoSettingsStore.setEnableTransfer(enabled: true)).called(1);
  });

  test('should return an error when the store throws', () async {
    when(mockDemoSettingsStore.setEnableTransfer(enabled: anyNamed('enabled'))).thenThrow(StateError('failed'));

    final result = await usecase.invoke(enabled: false);

    expect(result.hasError, isTrue);
  });
}
