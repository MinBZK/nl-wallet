import 'dart:async';

import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/data/repository/card/wallet_card_repository.dart';
import 'package:wallet/src/feature/card/delete/bloc/delete_card_bloc.dart';
import 'package:wallet/src/feature/card/delete/delete_card_screen.dart';
import 'package:wallet/src/feature/common/widget/button/animated_visibility_back_button.dart';
import 'package:wallet/src/feature/common/widget/button/icon/back_icon_button.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../mocks/wallet_mocks.mocks.dart';
import '../../../test_util/golden_utils.dart';
import '../../../test_util/pin_validation_test_utils.dart';

class MockDeleteCardBloc extends MockBloc<DeleteCardEvent, DeleteCardState> implements DeleteCardBloc {}

void main() {
  late MockDeleteCardBloc mockBloc;

  setUp(() {
    mockBloc = MockDeleteCardBloc();
  });

  group('widgets', () {
    testWidgets('should show the back button while providing the pin', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DeleteCardScreen().withState<DeleteCardBloc, DeleteCardState>(
          mockBloc,
          const DeleteCardProvidePin(attestationId: 'card-123', cardTitle: 'Driving License'),
        ),
        providers: [
          RepositoryProvider<WalletCardRepository>(create: (c) => MockWalletCardRepository()),
        ],
      );

      expect(find.byType(BackIconButton), findsOneWidget);
    });

    testWidgets('should hide the back button after the card is deleted', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DeleteCardScreen().withState<DeleteCardBloc, DeleteCardState>(
          mockBloc,
          const DeleteCardSuccess(cardTitle: 'Driving License'),
        ),
      );

      final backButton = tester.widget<AnimatedVisibilityBackButton>(find.byType(AnimatedVisibilityBackButton));

      expect(backButton.visible, isFalse);
    });
  });

  group('goldens', () {
    testGoldens('DeleteCardProvidePin light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DeleteCardScreen().withState<DeleteCardBloc, DeleteCardState>(
          mockBloc,
          const DeleteCardProvidePin(attestationId: 'card-123', cardTitle: 'Driving License'),
        ),
        providers: [
          RepositoryProvider<WalletCardRepository>(create: (c) => MockWalletCardRepository()),
        ],
      );
      await screenMatchesGolden('delete_card_provide_pin.light');
    });

    testGoldens('DeleteCardSuccess light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DeleteCardScreen().withState<DeleteCardBloc, DeleteCardState>(
          mockBloc,
          const DeleteCardSuccess(cardTitle: 'Driving License'),
        ),
      );
      await screenMatchesGolden('delete_card_success.light');
    });

    testGoldens('DeleteCardSuccess - dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DeleteCardScreen().withState<DeleteCardBloc, DeleteCardState>(
          mockBloc,
          const DeleteCardSuccess(cardTitle: 'Driving License'),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('delete_card_success.dark');
    });

    testGoldens('DeleteCardSuccess light - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DeleteCardScreen().withState<DeleteCardBloc, DeleteCardState>(
          mockBloc,
          const DeleteCardSuccess(cardTitle: 'Driving License'),
        ),
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('delete_card_success.light.landscape');
    });
  });

  group('pin validation', () {
    testWidgets('should prevent closing the screen while the card is being deleted', (tester) async {
      final repository = MockWalletCardRepository();
      final completer = Completer<void>();
      when(repository.delete(any, any)).thenAnswer((_) => completer.future);
      await pumpScreenOnTopOfRoute(
        tester,
        const DeleteCardScreen().withState<DeleteCardBloc, DeleteCardState>(
          MockDeleteCardBloc(),
          const DeleteCardProvidePin(attestationId: 'card-123', cardTitle: 'Driving License'),
        ),
        providers: [RepositoryProvider<WalletCardRepository>.value(value: repository)],
      );

      await verifyCanNotLeaveScreenDuringPinValidation(tester, completeValidation: () async => completer.complete());
    });
  });
}
