import 'dart:async';

import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/domain/usecase/revocation/get_revocation_code_usecase.dart';
import 'package:wallet/src/feature/review_revocation_code_screen/bloc/review_revocation_code_bloc.dart';
import 'package:wallet/src/feature/review_revocation_code_screen/review_revocation_code_screen.dart';

import '../../../wallet_app_test_widget.dart';
import '../../mocks/wallet_mocks.mocks.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/pin_validation_test_utils.dart';

class MockReviewRevocationCodeBloc extends MockBloc<ReviewRevocationCodeEvent, ReviewRevocationCodeState>
    implements ReviewRevocationCodeBloc {}

const sampleRevocationCode = 'AB12CD34EF56GH78IJ';

void main() {
  late MockReviewRevocationCodeBloc mockBloc;
  late MockGetRevocationCodeUseCase mockGetRevocationCodeUseCase;

  setUp(() {
    mockBloc = MockReviewRevocationCodeBloc();
    mockGetRevocationCodeUseCase = MockGetRevocationCodeUseCase();
  });

  testGoldens('ltc73 ReviewRevocationCodeInitial light', (tester) async {
    await tester.pumpWidgetWithAppWrapper(
      const ReviewRevocationCodeScreen().withState<ReviewRevocationCodeBloc, ReviewRevocationCodeState>(
        mockBloc,
        const ReviewRevocationCodeInitial(),
      ),
    );
    await screenMatchesGolden('review_revocation_code_initial.light');
  });

  testGoldens('ltc73 ReviewRevocationCodeProvidePin light', (tester) async {
    await tester.pumpWidgetWithAppWrapper(
      RepositoryProvider<GetRevocationCodeUseCase>.value(
        value: mockGetRevocationCodeUseCase,
        child: const ReviewRevocationCodeScreen().withState<ReviewRevocationCodeBloc, ReviewRevocationCodeState>(
          mockBloc,
          const ReviewRevocationCodeProvidePin(),
        ),
      ),
    );
    await screenMatchesGolden('review_revocation_code_provide_pin.light');
  });

  testGoldens('ltc73 ReviewRevocationCodeSuccess light', (tester) async {
    await tester.pumpWidgetWithAppWrapper(
      const ReviewRevocationCodeScreen().withState<ReviewRevocationCodeBloc, ReviewRevocationCodeState>(
        mockBloc,
        const ReviewRevocationCodeSuccess(sampleRevocationCode),
      ),
    );
    await screenMatchesGolden('review_revocation_code_success.light');
  });

  testGoldens('ltc73 ReviewRevocationCodeSuccess light - landscape', (tester) async {
    await tester.pumpWidgetWithAppWrapper(
      const ReviewRevocationCodeScreen().withState<ReviewRevocationCodeBloc, ReviewRevocationCodeState>(
        mockBloc,
        const ReviewRevocationCodeSuccess(sampleRevocationCode),
      ),
      surfaceSize: iphoneXSizeLandscape,
    );
    await screenMatchesGolden('review_revocation_code_success.light.landscape');
  });

  testGoldens('ltc73 ReviewRevocationCodeSuccess - dark', (tester) async {
    await tester.pumpWidgetWithAppWrapper(
      const ReviewRevocationCodeScreen().withState<ReviewRevocationCodeBloc, ReviewRevocationCodeState>(
        mockBloc,
        const ReviewRevocationCodeSuccess(sampleRevocationCode),
      ),
      brightness: Brightness.dark,
    );
    await screenMatchesGolden('review_revocation_code_success.dark');
  });

  group('pin validation', () {
    // Pumps the screen with a revocation code (i.e. PIN) validation that completes with [completer].
    Future<MockReviewRevocationCodeBloc> pumpScreen(WidgetTester tester, Completer<Result<String>> completer) async {
      provideDummy<Result<String>>(const Result.success(sampleRevocationCode));
      final useCase = MockGetRevocationCodeUseCase();
      when(useCase.invoke(any)).thenAnswer((_) => completer.future);
      final bloc = MockReviewRevocationCodeBloc();
      final screen = const ReviewRevocationCodeScreen().withState<ReviewRevocationCodeBloc, ReviewRevocationCodeState>(
        bloc,
        const ReviewRevocationCodeProvidePin(),
      );
      await pumpScreenOnTopOfRoute(
        tester,
        screen,
        providers: [RepositoryProvider<GetRevocationCodeUseCase>.value(value: useCase)],
      );
      return bloc;
    }

    testWidgets('should prevent navigating back while the revocation code is being retrieved', (tester) async {
      final completer = Completer<Result<String>>();
      final bloc = await pumpScreen(tester, completer);

      await verifyCanNotLeaveFlowDuringPinValidation(
        tester,
        bloc: bloc,
        backEvent: const ReviewRevocationCodeRestartFlow(),
        completeValidation: () async => completer.complete(const Result.success(sampleRevocationCode)),
      );
    });

    testWidgets('should prevent closing the screen while the revocation code is being retrieved', (tester) async {
      final completer = Completer<Result<String>>();
      await pumpScreen(tester, completer);

      await verifyCanNotLeaveScreenDuringPinValidation(
        tester,
        completeValidation: () async => completer.complete(const Result.success(sampleRevocationCode)),
      );
    });
  });
}
