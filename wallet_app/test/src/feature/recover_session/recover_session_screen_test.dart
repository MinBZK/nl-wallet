import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:mockito/mockito.dart';
import 'package:provider/single_child_widget.dart';
import 'package:rxdart/rxdart.dart';
import 'package:wallet/src/data/service/navigation_service.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/domain/usecase/session/cancel_session_usecase.dart';
import 'package:wallet/src/domain/usecase/wallet/observe_wallet_locked_usecase.dart';
import 'package:wallet/src/feature/recover_session/recover_session_screen.dart';

import '../../../wallet_app_test_widget.dart';
import '../../mocks/wallet_mocks.mocks.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/test_utils.dart';

void main() {
  late MockCancelSessionUseCase cancelSessionUseCase;
  late MockNavigationService navigationService;
  late MockObserveWalletLockedUseCase observeWalletLockedUseCase;
  late BehaviorSubject<bool> isLockedStream;

  setUp(() {
    cancelSessionUseCase = MockCancelSessionUseCase();
    when(cancelSessionUseCase.invoke()).thenAnswer((_) async => const Result.success(null));

    navigationService = MockNavigationService();
    when(navigationService.hasQueuedRequest).thenReturn(false);
    when(navigationService.processQueue()).thenAnswer((_) async {});

    isLockedStream = BehaviorSubject.seeded(false);
    observeWalletLockedUseCase = MockObserveWalletLockedUseCase();
    when(observeWalletLockedUseCase.invoke()).thenAnswer((_) => isLockedStream);
  });

  List<SingleChildWidget> providers() => [
    RepositoryProvider<CancelSessionUseCase>.value(value: cancelSessionUseCase),
    RepositoryProvider<NavigationService>.value(value: navigationService),
    RepositoryProvider<ObserveWalletLockedUseCase>.value(value: observeWalletLockedUseCase),
  ];

  group('goldens', () {
    testGoldens('RecoverSessionScreen light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverSessionScreen(),
        providers: providers(),
      );
      await screenMatchesGolden('recover_session.light');
    });

    testGoldens('RecoverSessionScreen dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverSessionScreen(),
        brightness: Brightness.dark,
        providers: providers(),
      );
      await screenMatchesGolden('recover_session.dark');
    });
  });

  group('widgets', () {
    testWidgets('should show the title and description', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverSessionScreen(),
        providers: providers(),
      );
      final l10n = await TestUtils.englishLocalizations;
      final l10nFinder = find.text(l10n.recoverSessionScreenTitle);

      expect(l10nFinder, findsWidgets);
    });

    testWidgets('should cancel the session when pressing stop', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverSessionScreen(),
        providers: providers(),
      );

      final l10n = await TestUtils.englishLocalizations;
      await tester.tap(find.text(l10n.generalStop));
      await tester.pumpAndSettle();

      verify(cancelSessionUseCase.invoke()).called(1);
    });

    testWidgets('should cancel the session when unlocking without a queued request', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverSessionScreen(),
        providers: providers(),
      );

      isLockedStream.add(true);
      await tester.pumpAndSettle();
      isLockedStream.add(false);
      await tester.pumpAndSettle();

      verify(cancelSessionUseCase.invoke()).called(1);
      verifyNever(navigationService.processQueue());
    });

    testWidgets('should process the queue instead of cancelling when unlocking with a queued request', (tester) async {
      when(navigationService.hasQueuedRequest).thenReturn(true);

      await tester.pumpWidgetWithAppWrapper(
        const RecoverSessionScreen(),
        providers: providers(),
      );

      isLockedStream.add(true);
      await tester.pumpAndSettle();
      isLockedStream.add(false);
      await tester.pumpAndSettle();

      verify(navigationService.processQueue()).called(1);
      verifyNever(cancelSessionUseCase.invoke());
    });

    testWidgets('should not cancel the session or navigate when locking the app', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RecoverSessionScreen(),
        providers: providers(),
      );

      isLockedStream.add(true);
      await tester.pumpAndSettle();

      verifyNever(cancelSessionUseCase.invoke());
      verifyNever(navigationService.processQueue());
    });
  });
}
