import 'dart:async';

import 'package:bloc_test/bloc_test.dart';
import 'package:cupertino_ui/cupertino_ui.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/data/service/announcement_service.dart';
import 'package:wallet/src/domain/model/pin/pin_validation_error.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/usecase/pin/check_pin_usecase.dart';
import 'package:wallet/src/feature/change_pin/bloc/change_pin_bloc.dart';
import 'package:wallet/src/feature/change_pin/change_pin_screen.dart';
import 'package:wallet/src/feature/pin/bloc/pin_bloc.dart';

import '../../../wallet_app_test_widget.dart';
import '../../mocks/wallet_mocks.mocks.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/pin_validation_test_utils.dart';
import '../../test_util/test_utils.dart';
import '../pin/pin_page_test.dart';

class MockChangePinBloc extends MockBloc<ChangePinEvent, ChangePinState> implements ChangePinBloc {}

void main() {
  group(
    'goldens',
    () {
      testGoldens(
        'ltc45 ChangePinInitial light',
        (tester) async {
          await tester.pumpWidgetWithAppWrapper(
            const ChangePinScreen()
                .withState<ChangePinBloc, ChangePinState>(
                  MockChangePinBloc(),
                  const ChangePinInitial(),
                )
                .withState<PinBloc, PinState>(
                  MockPinBloc(),
                  const PinEntryInProgress(0),
                ),
            providers: [RepositoryProvider<CheckPinUseCase>(create: (c) => MockCheckPinUseCase())],
          );
          await tester.pumpAndSettle();

          await screenMatchesGolden('change_pin/initial.light');
        },
      );

      testGoldens(
        'ltc45 ChangePinInitial dark',
        (tester) async {
          await tester.pumpWidgetWithAppWrapper(
            const ChangePinScreen()
                .withState<ChangePinBloc, ChangePinState>(
                  MockChangePinBloc(),
                  const ChangePinInitial(),
                )
                .withState<PinBloc, PinState>(
                  MockPinBloc(),
                  const PinEntryInProgress(0),
                ),
            providers: [RepositoryProvider<CheckPinUseCase>(create: (c) => MockCheckPinUseCase())],
            brightness: Brightness.dark,
          );
          await tester.pumpAndSettle();

          await screenMatchesGolden('change_pin/initial.dark');
        },
      );

      testGoldens(
        'ltc45 ChangePinSelectNewPinInProgress light',
        (tester) async {
          await tester.pumpWidgetWithAppWrapper(
            const ChangePinScreen().withState<ChangePinBloc, ChangePinState>(
              MockChangePinBloc(),
              const ChangePinSelectNewPinInProgress(3),
            ),
          );
          await tester.pumpAndSettle();

          await screenMatchesGolden('change_pin/select_new_pin.light');
        },
      );

      testGoldens(
        'ltc45 ChangePinSelectNewPinInProgress light - landscape',
        (tester) async {
          await tester.pumpWidgetWithAppWrapper(
            const ChangePinScreen().withState<ChangePinBloc, ChangePinState>(
              MockChangePinBloc(),
              const ChangePinSelectNewPinInProgress(3),
            ),
            surfaceSize: const Size(812, 375),
          );
          await tester.pumpAndSettle();

          await screenMatchesGolden('change_pin/select_new_pin.light.landscape');
        },
      );

      testGoldens(
        'ltc45 ChangePinSelectNewPinFailed - sequential light',
        (tester) async {
          await tester.pumpWidgetWithAppWrapper(
            const ChangePinScreen().withState<ChangePinBloc, ChangePinState>(
              MockChangePinBloc(),
              const ChangePinSelectNewPinFailed(reason: PinValidationError.sequentialDigits),
            ),
          );
          await tester.pumpAndSettle();

          await screenMatchesGolden('change_pin/select_new_pin_failed.light');
        },
      );

      testGoldens(
        'ltc45 ChangePinConfirmNewPinInProgress light',
        (tester) async {
          await tester.pumpWidgetWithAppWrapper(
            const ChangePinScreen().withState<ChangePinBloc, ChangePinState>(
              MockChangePinBloc(),
              const ChangePinConfirmNewPinInProgress(3),
            ),
          );
          await tester.pumpAndSettle();

          await screenMatchesGolden('change_pin/confirm_new_pin.light');
        },
      );

      testGoldens(
        'ltc45 ChangePinConfirmNewPinFailed - retry allowed light',
        (tester) async {
          await tester.pumpWidgetWithAppWrapper(
            const ChangePinScreen().withState<ChangePinBloc, ChangePinState>(
              MockChangePinBloc(),
              const ChangePinConfirmNewPinFailed(retryAllowed: true),
            ),
          );
          await tester.pumpAndSettle();

          await screenMatchesGolden('change_pin/confirm_new_pin_failed.light');
        },
      );

      testGoldens(
        'ltc45 ChangePinConfirmNewPinFailed - retry not allowed light',
        (tester) async {
          await tester.pumpWidgetWithAppWrapper(
            const ChangePinScreen().withState<ChangePinBloc, ChangePinState>(
              MockChangePinBloc(),
              const ChangePinConfirmNewPinFailed(retryAllowed: false),
            ),
          );
          await tester.pumpAndSettle();

          await screenMatchesGolden('change_pin/confirm_new_pin_failed_no_retry.light');
        },
      );

      testGoldens(
        'ltc45 ChangePinUpdating light',
        (tester) async {
          await tester.pumpWidgetWithAppWrapper(
            const ChangePinScreen().withState<ChangePinBloc, ChangePinState>(
              MockChangePinBloc(),
              ChangePinUpdating(),
            ),
          );
          await tester.pumpAndSettle();

          await screenMatchesGolden('change_pin/updating.light');
        },
      );

      testGoldens(
        'ltc45 ChangePinGenericError light',
        (tester) async {
          await tester.pumpWidgetWithAppWrapper(
            const ChangePinScreen().withState<ChangePinBloc, ChangePinState>(
              MockChangePinBloc(),
              const ChangePinError(error: GenericError('generic', sourceError: 'test')),
            ),
          );
          await tester.pumpAndSettle();

          await screenMatchesGolden('change_pin/generic_error.light');
        },
      );

      testGoldens(
        'ltc45 ChangePinError (NetworkError) light',
        (tester) async {
          await tester.pumpWidgetWithAppWrapper(
            const ChangePinScreen().withState<ChangePinBloc, ChangePinState>(
              MockChangePinBloc(),
              const ChangePinError(
                error: NetworkError(hasInternet: true, sourceError: 'test'),
              ),
            ),
          );
          await tester.pumpAndSettle();

          await screenMatchesGolden('change_pin/network_error.light');
        },
      );

      testGoldens(
        'ltc45 ChangePinCompleted light',
        (tester) async {
          await tester.pumpWidgetWithAppWrapper(
            const ChangePinScreen().withState<ChangePinBloc, ChangePinState>(
              MockChangePinBloc(),
              ChangePinCompleted(),
            ),
          );
          await tester.pumpAndSettle();

          await screenMatchesGolden('change_pin/completed.light');
        },
      );

      testGoldens(
        'ltc45 ChangePinCompleted - dark',
        (tester) async {
          await tester.pumpWidgetWithAppWrapper(
            const ChangePinScreen().withState<ChangePinBloc, ChangePinState>(
              MockChangePinBloc(),
              ChangePinCompleted(),
            ),
            brightness: Brightness.dark,
          );
          await tester.pumpAndSettle();

          await screenMatchesGolden('change_pin/completed.dark');
        },
      );
    },
  );

  group(
    'widgets',
    () {
      testWidgets(
        'ltc45 should show correct title for ChangePinInitial state',
        (tester) async {
          await tester.pumpWidgetWithAppWrapper(
            const ChangePinScreen()
                .withState<ChangePinBloc, ChangePinState>(
                  MockChangePinBloc(),
                  const ChangePinInitial(),
                )
                .withState<PinBloc, PinState>(
                  MockPinBloc(),
                  const PinEntryInProgress(0),
                ),
            providers: [RepositoryProvider<CheckPinUseCase>(create: (c) => MockCheckPinUseCase())],
          );
          await tester.pumpAndSettle();

          final l10n = await TestUtils.englishLocalizations;
          final titleFinder = find.text(l10n.changePinScreenEnterCurrentPinTitle);

          expect(titleFinder, findsOneWidget);
        },
      );

      testWidgets(
        'ltc45 should show correct title for ChangePinSelectNewPinInProgress',
        (tester) async {
          await tester.pumpWidgetWithAppWrapper(
            const ChangePinScreen().withState<ChangePinBloc, ChangePinState>(
              MockChangePinBloc(),
              const ChangePinSelectNewPinInProgress(3),
            ),
          );
          await tester.pumpAndSettle();

          final l10n = await TestUtils.englishLocalizations;
          final titleFinder = find.text(l10n.changePinScreenSelectNewPinTitle);

          expect(titleFinder, findsOneWidget);
        },
      );

      testWidgets(
        'ltc45 should show correct title for ChangePinConfirmNewPinInProgress',
        (tester) async {
          await tester.pumpWidgetWithAppWrapper(
            const ChangePinScreen().withState<ChangePinBloc, ChangePinState>(
              MockChangePinBloc(),
              const ChangePinConfirmNewPinInProgress(3),
            ),
          );
          await tester.pumpAndSettle();

          final l10n = await TestUtils.englishLocalizations;
          final titleFinder = find.text(l10n.changePinScreenConfirmNewPinTitle);

          expect(titleFinder, findsOneWidget);
        },
      );

      testWidgets(
        'ltc45 should show correct title & description for ChangePinUpdating',
        (tester) async {
          await tester.pumpWidgetWithAppWrapper(
            const ChangePinScreen().withState<ChangePinBloc, ChangePinState>(
              MockChangePinBloc(),
              ChangePinUpdating(),
            ),
          );
          await tester.pumpAndSettle();

          final l10n = await TestUtils.englishLocalizations;
          final titleFinder = find.text(l10n.changePinScreenUpdatingTitle);
          final descriptionFinder = find.text(l10n.changePinScreenUpdatingDescription);

          expect(titleFinder, findsOneWidget);
          expect(descriptionFinder, findsOneWidget);
        },
      );

      testWidgets(
        'ltc45 should show correct title for ChangePinCompleted',
        (tester) async {
          await tester.pumpWidgetWithAppWrapper(
            const ChangePinScreen().withState<ChangePinBloc, ChangePinState>(
              MockChangePinBloc(),
              ChangePinCompleted(),
            ),
          );
          await tester.pumpAndSettle();

          final l10n = await TestUtils.englishLocalizations;
          final titleFinder = find.text(l10n.changePinScreenSuccessTitle);
          final descriptionFinder = find.text(l10n.changePinScreenSuccessDescription);

          expect(titleFinder, findsOneWidget);
          expect(descriptionFinder, findsOneWidget);
        },
      );

      testWidgets(
        'ltc45 should announce entered digits when selecting new pin',
        (tester) async {
          final mock = MockAnnouncementService();
          when(mock.announcementsEnabled).thenReturn(true);
          await tester.pumpWidgetWithAppWrapper(
            const ChangePinScreen().withState<ChangePinBloc, ChangePinState>(
              MockChangePinBloc(),
              const ChangePinSelectNewPinInProgress(2),
              streamStates: [
                const ChangePinSelectNewPinInProgress(3),
                const ChangePinSelectNewPinInProgress(2, afterBackspacePressed: true),
              ],
            ),
            providers: [RepositoryProvider<AnnouncementService>.value(value: mock)],
          );
          await tester.pumpAndSettle();

          verify(mock.announceEnteredDigits(any, 3));
          verify(mock.announceEnteredDigits(any, 2));
        },
      );

      testWidgets(
        'ltc45 should announce entered digits when confirming new pin',
        (tester) async {
          final mock = MockAnnouncementService();
          when(mock.announcementsEnabled).thenReturn(true);
          await tester.pumpWidgetWithAppWrapper(
            const ChangePinScreen().withState<ChangePinBloc, ChangePinState>(
              MockChangePinBloc(),
              const ChangePinConfirmNewPinInProgress(1),
              streamStates: [
                const ChangePinConfirmNewPinInProgress(2),
                const ChangePinConfirmNewPinInProgress(1, afterBackspacePressed: true),
                const ChangePinConfirmNewPinInProgress(0),
              ],
            ),
            providers: [RepositoryProvider<AnnouncementService>.value(value: mock)],
          );
          await tester.pumpAndSettle();

          final l10n = await TestUtils.englishLocalizations;

          verify(mock.announceEnteredDigits(any, 2));
          verify(mock.announceEnteredDigits(any, 1));
          verify(mock.announce(l10n.setupSecurityScreenWCAGPinChosenAnnouncement));
        },
      );
    },
  );

  group('pin validation', () {
    testWidgets('should prevent closing the screen while the current pin is being checked', (tester) async {
      provideDummy<Result<dynamic>>(const Result.success(null));
      final useCase = MockCheckPinUseCase();
      final completer = Completer<Result<dynamic>>();
      when(useCase.invoke(any)).thenAnswer((_) => completer.future);
      await pumpScreenOnTopOfRoute(
        tester,
        const ChangePinScreen().withState<ChangePinBloc, ChangePinState>(MockChangePinBloc(), const ChangePinInitial()),
        providers: [RepositoryProvider<CheckPinUseCase>.value(value: useCase)],
      );

      await verifyCanNotLeaveScreenDuringPinValidation(
        tester,
        completeValidation: () async => completer.complete(const Result.success(null)),
      );
    });
  });
}
