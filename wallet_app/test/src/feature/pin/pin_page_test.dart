import 'package:bloc_test/bloc_test.dart';
import 'package:clock/clock.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/feature/common/widget/pin_header.dart';
import 'package:wallet/src/feature/pin/bloc/pin_bloc.dart';
import 'package:wallet/src/feature/pin/pin_page.dart';
import 'package:wallet/src/navigation/wallet_routes.dart';

import '../../../wallet_app_test_widget.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/test_utils.dart';

class MockPinBloc extends MockBloc<PinEvent, PinState> implements PinBloc {}

void main() {
  group('goldens', () {
    testGoldens('PinEntryInProgress - 0 - Initial light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        PinPage(onPinValidated: (_) {}).withState<PinBloc, PinState>(
          MockPinBloc(),
          const PinEntryInProgress(0),
        ),
      );
      await tester.pumpAndSettle();

      await screenMatchesGolden('pin_page/pin_initial.light');
    });

    testGoldens('PinEntryInProgress - 0 - Initial - 3.25x light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        PinPage(onPinValidated: (_) {}).withState<PinBloc, PinState>(
          MockPinBloc(),
          const PinEntryInProgress(0),
        ),
        textScaleSize: 3.25,
      );
      await tester.pumpAndSettle();

      await screenMatchesGolden('pin_page/pin_initial.light.3_25x');
    });

    testGoldens('PinEntryInProgress - 3 light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        PinPage(onPinValidated: (_) {}).withState<PinBloc, PinState>(
          MockPinBloc(),
          const PinEntryInProgress(3),
        ),
      );
      await tester.pumpAndSettle();

      await screenMatchesGolden('pin_page/pin_entry_in_progress.light');
    });

    testGoldens('PinValidateInProgress light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        PinPage(onPinValidated: (_) {}).withState<PinBloc, PinState>(
          MockPinBloc(),
          const PinValidateInProgress(),
        ),
      );
      await screenMatchesGolden('pin_page/pin_validating.light');
    });

    testGoldens('PinValidateFailure light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        PinPage(onPinValidated: (_) {}).withState<PinBloc, PinState>(
          MockPinBloc(),
          const PinValidateFailure(attemptsLeftInRound: 3, isFinalRound: false),
        ),
      );
      await screenMatchesGolden('pin_page/pin_validate_failure.light');
    });

    testGoldens('PinValidateFailure - final attempt light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        PinPage(onPinValidated: (_) {}).withState<PinBloc, PinState>(
          MockPinBloc(),
          const PinValidateFailure(attemptsLeftInRound: 1, isFinalRound: true),
        ),
      );
      await screenMatchesGolden('pin_page/pin_validate_final_chance.light');
    });

    testGoldens('PinValidateGenericError light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        PinPage(onPinValidated: (_) {}).withState<PinBloc, PinState>(
          MockPinBloc(),
          const PinValidateError(error: GenericError('', sourceError: 'test')),
        ),
      );
      await tester.pumpAndSettle();

      await screenMatchesGolden('pin_page/pin_validate_generic_error.light');
    });

    testGoldens('PinValidateNetworkError light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        PinPage(onPinValidated: (_) {}).withState<PinBloc, PinState>(
          MockPinBloc(),
          const PinValidateError(error: NetworkError(hasInternet: true, sourceError: 'test')),
        ),
      );
      await tester.pumpAndSettle();

      await screenMatchesGolden('pin_page/pin_validate_network_error.light');
    });
  });

  group('widgets', () {
    testWidgets('should render the correct header in PinPage', (tester) async {
      final l10n = await TestUtils.englishLocalizations;
      await tester.pumpWidgetWithAppWrapper(
        PinPage(onPinValidated: (_) {}).withState<PinBloc, PinState>(
          MockPinBloc(),
          const PinEntryInProgress(3),
        ),
      );

      // Wait for widget to settle (triggered by announcement delay)
      await tester.pumpAndSettle();

      // Setup finders
      final headerFinder = find.text(l10n.pinScreenHeader, findRichText: true);

      // Verify all expected widgets show up once
      expect(headerFinder, findsOneWidget);
    });

    testWidgets('should render the correct header in portrait in PinPage', (tester) async {
      tester.view.physicalSize = tester.view.physicalSize.flipped;
      addTearDown(() => tester.view.resetPhysicalSize());

      final l10n = await TestUtils.englishLocalizations;
      await tester.pumpWidgetWithAppWrapper(
        PinPage(onPinValidated: (_) {}).withState<PinBloc, PinState>(
          MockPinBloc(),
          const PinEntryInProgress(3),
        ),
      );

      // Wait for widget to settle (triggered by announcement delay)
      await tester.pumpAndSettle();

      // Setup finders
      final headerFinder = find.text(l10n.pinScreenHeader, findRichText: true);

      // Verify all expected widgets show up once
      expect(headerFinder, findsOneWidget);
    });

    testWidgets('should expose the header title as a heading of its own in PinPage', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        PinPage(
          headerBuilder: (context, _, _) => const PinHeader(title: 'Title', description: 'Description'),
          onPinValidated: (_) {},
        ).withState<PinBloc, PinState>(MockPinBloc(), const PinEntryInProgress(0)),
      );
      await tester.pumpAndSettle();

      TestUtils.expectHeading(tester, 'Title');

      expect(tester.getSemantics(find.text('Description')), isNot(isSemantics(isHeader: true)));
    });

    testWidgets('should render the default error with the correct amount of leftover attempts in PinPage', (
      tester,
    ) async {
      final l10n = await TestUtils.englishLocalizations;
      await tester.pumpWidgetWithAppWrapper(
        PinPage(onPinValidated: (_) {}).withState<PinBloc, PinState>(
          MockPinBloc(),
          const PinValidateFailure(attemptsLeftInRound: 2, isFinalRound: false),
        ),
      );

      // Wait for the dialog to be shown
      await tester.pumpAndSettle();

      // Setup finders
      final headerFinder = find.text(l10n.pinErrorDialogTitle);
      final attemptsLeftFinder = find.text(l10n.pinErrorDialogNonFinalRoundNonFinalAttempt(2));

      // Verify all expected widgets show up once
      expect(headerFinder, findsOneWidget);
      expect(attemptsLeftFinder, findsOneWidget);
    });

    testWidgets('should expose the error dialog title of PinPage as heading', (tester) async {
      final l10n = await TestUtils.englishLocalizations;
      await tester.pumpWidgetWithAppWrapper(
        PinPage(onPinValidated: (_) {}).withState<PinBloc, PinState>(
          MockPinBloc(),
          const PinValidateFailure(attemptsLeftInRound: 2, isFinalRound: false),
        ),
      );
      await tester.pumpAndSettle();

      TestUtils.expectHeading(tester, l10n.pinErrorDialogTitle);
    });

    testWidgets('should execute navigation when blocked in PinPage', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        PinPage(onPinValidated: (_) {}).withState<PinBloc, PinState>(
          MockPinBloc(),
          const PinValidateBlocked(),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text(WalletRoutes.pinBlockedRoute), findsOneWidget);
    });

    testWidgets('should trigger PinPage executes navigation when timeout', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        PinPage(onPinValidated: (_) {}).withState<PinBloc, PinState>(
          MockPinBloc(),
          PinValidateTimeout(clock.now().add(const Duration(hours: 3))),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text(WalletRoutes.pinTimeoutRoute), findsOneWidget);
    });
  });
}
