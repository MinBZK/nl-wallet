import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/domain/model/wallet_state.dart';
import 'package:wallet/src/domain/usecase/wallet/reset_wallet_usecase.dart';
import 'package:wallet/src/feature/blocked/app_blocked_screen.dart';
import 'package:wallet/src/feature/blocked/argument/app_blocked_screen_argument.dart';
import 'package:wallet/src/feature/blocked/bloc/app_blocked_bloc.dart';
import 'package:wallet/src/wallet_core/error/core_error.dart';

import '../../../wallet_app_test_widget.dart';
import '../../mocks/wallet_mocks.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/test_utils.dart';

class MockAppBlockedBloc extends MockBloc<AppBlockedEvent, AppBlockedState> implements AppBlockedBloc {}

void main() {
  group('AppBlockedScreen Goldens', () {
    late AppBlockedBloc bloc;

    setUp(() {
      bloc = MockAppBlockedBloc();
    });

    testGoldens('AppBlockedInitial state light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const AppBlockedScreen().withState<AppBlockedBloc, AppBlockedState>(
          bloc,
          AppBlockedInitial(),
        ),
      );
      await screenMatchesGolden('app_blocked_initial.light');
    });

    testGoldens('AppBlockedError state light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const AppBlockedScreen().withState<AppBlockedBloc, AppBlockedState>(
          bloc,
          const AppBlockedError(),
        ),
      );
      await screenMatchesGolden('app_blocked_error.light');
    });

    testGoldens('AppBlockedSolutionCompromised state light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const AppBlockedScreen().withState<AppBlockedBloc, AppBlockedState>(
          bloc,
          const AppBlockedSolutionCompromised(),
        ),
      );
      await screenMatchesGolden('app_blocked_permanently.light');
    });

    testGoldens('AppBlockedByUser state light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const AppBlockedScreen().withState<AppBlockedBloc, AppBlockedState>(
          bloc,
          const AppBlockedByUser(),
        ),
      );
      await screenMatchesGolden('app_blocked_by_user.light');
    });

    testGoldens('AppBlockedByAdmin state - can register new account light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const AppBlockedScreen().withState<AppBlockedBloc, AppBlockedState>(
          bloc,
          const AppBlockedByAdmin(
            WalletStateBlocked(
              BlockedReason.blockedByWalletProvider,
              canRegisterNewAccount: true,
            ),
          ),
        ),
        providers: [
          RepositoryProvider<ResetWalletUseCase>(create: (_) => MockResetWalletUseCase()),
        ],
      );
      await screenMatchesGolden('app_blocked_by_admin_can_register.light');
    });

    testGoldens('AppBlockedByAdmin state - cannot register new account light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const AppBlockedScreen().withState<AppBlockedBloc, AppBlockedState>(
          bloc,
          const AppBlockedByAdmin(
            WalletStateBlocked(
              BlockedReason.blockedByWalletProvider,
              canRegisterNewAccount: false,
            ),
          ),
        ),
      );
      await screenMatchesGolden('app_blocked_by_admin_cannot_register.light');
    });

    testGoldens('AppBlockedByAdmin state dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const AppBlockedScreen().withState<AppBlockedBloc, AppBlockedState>(
          bloc,
          const AppBlockedByAdmin(
            WalletStateBlocked(
              BlockedReason.blockedByWalletProvider,
              canRegisterNewAccount: true,
            ),
          ),
        ),
        brightness: Brightness.dark,
        providers: [
          RepositoryProvider<ResetWalletUseCase>(create: (_) => MockResetWalletUseCase()),
        ],
      );
      await screenMatchesGolden('app_blocked_by_admin.dark');
    });
  });

  group('widgets', () {
    testWidgets('should show the reinstall steps when blocked by admin without new account', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const AppBlockedScreen().withState<AppBlockedBloc, AppBlockedState>(
          MockAppBlockedBloc(),
          const AppBlockedByAdmin(
            WalletStateBlocked(
              BlockedReason.blockedByWalletProvider,
              canRegisterNewAccount: false,
            ),
          ),
        ),
      );

      final l10n = await TestUtils.englishLocalizations;
      for (final step in l10n.appBlockedScreenPermanentSteps.split('\n')) {
        expect(find.text(step), findsOneWidget);
      }
    });

    testWidgets('should not show the reinstall steps when blocked by admin with new account', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const AppBlockedScreen().withState<AppBlockedBloc, AppBlockedState>(
          MockAppBlockedBloc(),
          const AppBlockedByAdmin(
            WalletStateBlocked(
              BlockedReason.blockedByWalletProvider,
              canRegisterNewAccount: true,
            ),
          ),
        ),
        providers: [
          RepositoryProvider<ResetWalletUseCase>(create: (_) => MockResetWalletUseCase()),
        ],
      );

      final l10n = await TestUtils.englishLocalizations;
      for (final step in l10n.appBlockedScreenPermanentSteps.split('\n')) {
        expect(find.text(step), findsNothing);
      }
    });
  });

  group('getArgument', () {
    test('should return argument when valid map with admin_request is provided', () {
      const settings = RouteSettings(arguments: {'reason': 'admin_request'});
      final result = AppBlockedScreen.getArgument(settings);

      expect(result, const AppBlockedScreenArgument(reason: RevocationReason.adminRequest));
    });

    test('should return argument when valid map with user_request is provided', () {
      const settings = RouteSettings(arguments: {'reason': 'user_request'});
      final result = AppBlockedScreen.getArgument(settings);

      expect(result, const AppBlockedScreenArgument(reason: RevocationReason.userRequest));
    });

    test('should return argument with unknown reason when reason is missing', () {
      const settings = RouteSettings(arguments: <String, dynamic>{});
      final result = AppBlockedScreen.getArgument(settings);

      expect(result, const AppBlockedScreenArgument(reason: RevocationReason.unknown));
    });

    test('should return null when arguments are null', () {
      const settings = RouteSettings(arguments: null);
      final result = AppBlockedScreen.getArgument(settings);

      expect(result, isNull);
    });

    test('should return null when reason is invalid', () {
      const settings = RouteSettings(arguments: {'reason': '_invalid_reason_'});

      final result = AppBlockedScreen.getArgument(settings);

      expect(result, isNull);
    });
  });
}
