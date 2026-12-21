import 'dart:async';

import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/usecase/pin/check_pin_usecase.dart';
import 'package:wallet/src/feature/common/screen/confirm_with_pin_screen.dart';

import '../../../mocks/wallet_mocks.mocks.dart';
import '../../../test_util/pin_validation_test_utils.dart';

void main() {
  testWidgets('should prevent closing the screen while the pin is being checked', (tester) async {
    provideDummy<Result<dynamic>>(const Result.success(null));
    final useCase = MockCheckPinUseCase();
    final completer = Completer<Result<dynamic>>();
    when(useCase.invoke(any)).thenAnswer((_) => completer.future);
    await pumpScreenOnTopOfRoute(
      tester,
      ConfirmWithPinScreen(onPinValidated: (_) {}),
      providers: [RepositoryProvider<CheckPinUseCase>.value(value: useCase)],
    );

    await verifyCanNotLeaveScreenDuringPinValidation(
      tester,
      completeValidation: () async => completer.complete(const Result.success(null)),
    );
  });
}
