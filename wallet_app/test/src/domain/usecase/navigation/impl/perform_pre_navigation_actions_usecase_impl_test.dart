import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/model/navigation/navigation_request.dart';
import 'package:wallet/src/domain/usecase/navigation/impl/perform_pre_navigation_actions_usecase_impl.dart';

import '../../../../mocks/wallet_mocks.dart';

void main() {
  late MockSetupMockedWalletUseCase mockSetupMockedWalletUseCase;

  late PerformPreNavigationActionsUseCaseImpl useCase;

  setUp(() {
    mockSetupMockedWalletUseCase = MockSetupMockedWalletUseCase();
    useCase = PerformPreNavigationActionsUseCaseImpl(mockSetupMockedWalletUseCase);
  });

  test('should not invoke an extra usecase when no pre navigation actions are requested', () async {
    await useCase.invoke([]);
    verifyZeroInteractions(mockSetupMockedWalletUseCase);
  });

  test('should invoke its usecase when the action setupMockedWallet is requested', () async {
    await useCase.invoke([PreNavigationAction.setupMockedWallet]);
    verify(mockSetupMockedWalletUseCase.invoke()).called(1);
  });
}
