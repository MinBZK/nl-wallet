import 'dart:async';

import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:mockito/mockito.dart';
import 'package:rxdart/rxdart.dart';
import 'package:wallet/src/data/service/event/app_event_coordinator.dart';
import 'package:wallet/src/data/service/navigation_service.dart';
import 'package:wallet/src/domain/usecase/update/observe_version_state_usecase.dart';
import 'package:wallet/src/domain/usecase/wallet/observe_wallet_locked_usecase.dart';
import 'package:wallet/src/feature/banner/cubit/banner_cubit.dart';
import 'package:wallet/src/feature/common/widget/button/icon/help_icon_button.dart';
import 'package:wallet/src/feature/dashboard/bloc/dashboard_bloc.dart';
import 'package:wallet/src/feature/dashboard/dashboard_screen.dart';
import 'package:wallet/src/navigation/wallet_routes.dart';
import 'package:wallet/src/util/extension/localized_text_extension.dart';

import '../../../wallet_app_test_widget.dart';
import '../../mocks/wallet_mock_data.dart';
import '../../mocks/wallet_mocks.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/test_utils.dart';

class MockDashboardBloc extends MockBloc<DashboardEvent, DashboardState> implements DashboardBloc {}

void main() {
  group('goldens', () {
    testGoldens('ltc24 DashboardLoadSuccess light', (tester) async {
      await _pumpSuccessWithVersionState(tester, state: VersionStateOk());
      await screenMatchesGolden('success.light');
    });

    testGoldens('ltc24 DashboardLoadSuccess light - landscape', (tester) async {
      await _pumpSuccessWithVersionState(
        tester,
        state: VersionStateOk(),
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('success.light.landscape');
    });

    testGoldens('ltc24 DashboardLoadSuccess - scrolled light - landscape', (tester) async {
      await _pumpSuccessWithVersionState(
        tester,
        state: VersionStateOk(),
        surfaceSize: iphoneXSizeLandscape,
      );
      await tester.fling(find.byType(Scrollable).first, const Offset(0, -1000), 5000);
      await tester.pumpAndSettle();

      await screenMatchesGolden('success.light.landscape.scrolled');
    });

    testGoldens('ltc24 DashboardLoadSuccess dark', (tester) async {
      await _pumpSuccessWithVersionState(tester, state: VersionStateOk(), brightness: Brightness.dark);
      await screenMatchesGolden('success.dark');
    });

    testGoldens('ltc24 DashboardLoadInProgress light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DashboardScreen().withState<DashboardBloc, DashboardState>(
          MockDashboardBloc(),
          const DashboardLoadInProgress(),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (c) => MockObserveWalletLockedUseCase()),
          RepositoryProvider<AppEventCoordinator>(create: (c) => MockAppEventCoordinator()),
          RepositoryProvider<NavigationService>(create: (c) => MockNavigationService()),
        ],
      );
      await screenMatchesGolden('loading.light');
    });

    testGoldens('ltc24 DashboardLoadFailure light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DashboardScreen().withState<DashboardBloc, DashboardState>(
          MockDashboardBloc(),
          const DashboardLoadFailure(),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (c) => MockObserveWalletLockedUseCase()),
          RepositoryProvider<AppEventCoordinator>(create: (c) => MockAppEventCoordinator()),
          RepositoryProvider<NavigationService>(create: (c) => MockNavigationService()),
        ],
      );
      await screenMatchesGolden('error.light');
    });

    group('VersionState goldens', () {
      testGoldens('ltc24 DashboardLoadSuccess - VersionStateNotify light', (tester) async {
        await _pumpSuccessWithVersionState(tester, state: VersionStateNotify());
        await screenMatchesGolden('success.notify.light');
      });

      testGoldens('ltc24 DashboardLoadSuccess - VersionStateNotify dark', (tester) async {
        await _pumpSuccessWithVersionState(tester, state: VersionStateNotify(), brightness: Brightness.dark);
        await screenMatchesGolden('success.notify.dark');
      });

      testGoldens('ltc24 DashboardLoadSuccess - VersionStateRecommend light', (tester) async {
        await _pumpSuccessWithVersionState(tester, state: VersionStateRecommend());
        await screenMatchesGolden('success.recommend.light');
      });

      testGoldens('ltc24 DashboardLoadSuccess - VersionStateRecommend dark', (tester) async {
        await _pumpSuccessWithVersionState(tester, state: VersionStateRecommend(), brightness: Brightness.dark);
        await screenMatchesGolden('success.recommend.dark');
      });

      testGoldens('ltc24 DashboardLoadSuccess - VersionStateWarn (10 days) light', (tester) async {
        await _pumpSuccessWithVersionState(tester, state: VersionStateWarn(timeUntilBlocked: const Duration(days: 10)));
        await screenMatchesGolden('success.warn.10days.light');
      });

      testGoldens('ltc24 DashboardLoadSuccess - VersionStateWarn (10 days) dark', (tester) async {
        await _pumpSuccessWithVersionState(
          tester,
          state: VersionStateWarn(timeUntilBlocked: const Duration(days: 10)),
          brightness: Brightness.dark,
        );
        await screenMatchesGolden('success.warn.10days.dark');
      });

      testGoldens('ltc24 DashboardLoadSuccess - VersionStateWarn (10 hours) light', (tester) async {
        await _pumpSuccessWithVersionState(
          tester,
          state: VersionStateWarn(timeUntilBlocked: const Duration(hours: 10)),
        );
        await screenMatchesGolden('success.warn.10hours.light');
      });

      testGoldens('ltc24 DashboardLoadSuccess - VersionStateWarn (10 hours) dark', (tester) async {
        await _pumpSuccessWithVersionState(
          tester,
          state: VersionStateWarn(timeUntilBlocked: const Duration(hours: 10)),
          brightness: Brightness.dark,
        );
        await screenMatchesGolden('success.warn.10hours.dark');
      });

      testGoldens('ltc24 DashboardLoadSuccess - VersionStateWarn (10 minutes) light', (tester) async {
        await _pumpSuccessWithVersionState(
          tester,
          state: VersionStateWarn(timeUntilBlocked: const Duration(minutes: 10)),
        );
        await screenMatchesGolden('success.warn.10minutes.light');
      });

      testGoldens('ltc24 DashboardLoadSuccess - VersionStateWarn (10 minutes) - 2x light', (tester) async {
        await _pumpSuccessWithVersionState(
          tester,
          state: VersionStateWarn(timeUntilBlocked: const Duration(minutes: 10)),
          textScaleSize: 2,
        );
        await screenMatchesGolden('success.warn.10minutes.light.2x');
      });

      testGoldens('ltc24 DashboardLoadSuccess - Cards light', (tester) async {
        await _pumpSuccessWithVersionState(
          tester,
          state: VersionStateOk(),
          textScaleSize: 2,
        );
        final scrollableFinder = find.byType(Scrollable);
        await tester.scrollUntilVisible(
          find.text(WalletMockData.altCard.title.testValue),
          500,
          scrollable: scrollableFinder.first,
        );

        await screenMatchesGolden('success.ok.cards.light.2x');
      });

      testGoldens('ltc24 DashboardLoadSuccess - 3x light', (tester) async {
        await _pumpSuccessWithVersionState(
          tester,
          state: VersionStateOk(),
          textScaleSize: 3,
        );
        await screenMatchesGolden('success.ok.light.3x');
      });

      testGoldens('ltc24 DashboardLoadSuccess - VersionStateWarn (10 minutes) dark', (tester) async {
        await _pumpSuccessWithVersionState(
          tester,
          state: VersionStateWarn(timeUntilBlocked: const Duration(minutes: 10)),
          brightness: Brightness.dark,
        );
        await screenMatchesGolden('success.warn.10minutes.dark');
      });

      // Note: Not testing block as that is not rendered here, blocked state would simply lead to a non-functioning app.
    });
  });

  group('widgets', () {
    testWidgets('ltc24 should show the cards', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DashboardScreen().withState<DashboardBloc, DashboardState>(
          MockDashboardBloc(),
          DashboardLoadSuccess(cards: [WalletMockData.card, WalletMockData.altCard], history: const []),
        ),
        providers: [
          RepositoryProvider<AppEventCoordinator>(create: (c) => MockAppEventCoordinator()),
          RepositoryProvider<NavigationService>(create: (c) => MockNavigationService()),
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (c) => MockObserveWalletLockedUseCase()),
          RepositoryProvider<ObserveVersionStateUsecase>(create: (c) => MockObserveVersionStateUsecase()),
          RepositoryProvider<BannerCubit>(
            create: (c) => BannerCubit(
              MockObserveShowTourBannerUseCase(),
              MockObserveVersionStateUsecase(),
              MockObserveDashboardNotificationsUseCase(),
            ),
          ),
        ],
      );

      // Validate that the widget exists
      final cardTitleFinder = find.text(WalletMockData.card.title.testValue);
      final altCardTitleFinder = find.text(WalletMockData.altCard.title.testValue);

      expect(cardTitleFinder, findsOneWidget);
      expect(altCardTitleFinder, findsOneWidget);
    });

    testWidgets('ltc24 should navigate to the help overview when clicking the help icon', (tester) async {
      await _pumpSuccessWithVersionState(tester, state: VersionStateOk());

      await tester.tap(find.byType(HelpIconButton));
      await tester.pumpAndSettle();

      expect(find.text(WalletRoutes.helpOverviewRoute), findsOneWidget);
    });

    testWidgets('ltc24 should fit the menu label in the app bar when the text is scaled up', (tester) async {
      await _pumpSuccessWithVersionState(tester, state: VersionStateOk(), textScaleSize: 3);

      final l10n = await TestUtils.englishLocalizations;
      final label = tester.renderObject<RenderBox>(find.text(l10n.dashboardScreenTitle));

      expect(label.size, label.getDryLayout(const BoxConstraints()));
    });
  });

  group('onDashboardShown', () {
    late MockAppEventCoordinator appEventCoordinator;
    late MockObserveWalletLockedUseCase observeWalletLockedUseCase;
    late BehaviorSubject<bool> isLockedStream;

    setUp(() {
      appEventCoordinator = MockAppEventCoordinator();
      isLockedStream = BehaviorSubject.seeded(false);
      observeWalletLockedUseCase = MockObserveWalletLockedUseCase();
      when(observeWalletLockedUseCase.invoke()).thenAnswer((_) => isLockedStream);
    });

    tearDown(() => isLockedStream.close());

    Future<void> pumpDashboard(WidgetTester tester) => _pumpSuccessWithVersionState(
      tester,
      state: VersionStateOk(),
      appEventCoordinator: appEventCoordinator,
      observeWalletLockedUseCase: observeWalletLockedUseCase,
    );

    testWidgets('should not notify the coordinator again when the layout changes while visible', (tester) async {
      await pumpDashboard(tester);

      // A change to the detector's own geometry (e.g. an orientation change) makes the
      // VisibilityDetector report again, even though the dashboard was fully visible the whole time.
      await tester.binding.setSurfaceSize(iphoneXSizeLandscape);
      tester.view.physicalSize = iphoneXSizeLandscape;
      await tester.pumpAndSettle();

      verify(appEventCoordinator.onDashboardShown()).called(1);
    });

    testWidgets('should notify the coordinator again when the dashboard is shown after a lock', (tester) async {
      await pumpDashboard(tester);

      isLockedStream.add(true);
      isLockedStream.add(false);
      await tester.pumpAndSettle();

      verify(appEventCoordinator.onDashboardShown()).called(2);
    });

    testWidgets('should notify the coordinator that the dashboard is hidden when the wallet locks', (tester) async {
      await pumpDashboard(tester);

      isLockedStream.add(true);
      await tester.pumpAndSettle();

      verify(appEventCoordinator.onDashboardHidden()).called(1);
    });

    testWidgets('should notify the coordinator that the dashboard is hidden when a route is pushed on top', (
      tester,
    ) async {
      await pumpDashboard(tester);

      unawaited(
        Navigator.of(tester.element(find.byType(DashboardScreen))).push(
          MaterialPageRoute(builder: (_) => const SizedBox()),
        ),
      );
      await tester.pumpAndSettle();

      verify(appEventCoordinator.onDashboardHidden()).called(1);
    });

    testWidgets('should notify the coordinator that the dashboard is hidden when it is disposed', (tester) async {
      await pumpDashboard(tester);

      await tester.pumpWidget(const SizedBox());

      verify(appEventCoordinator.onDashboardHidden()).called(1);
    });

    testWidgets('should not notify the coordinator on dispose when the dashboard was never reported visible', (
      tester,
    ) async {
      isLockedStream.add(true);
      await pumpDashboard(tester);
      clearInteractions(appEventCoordinator);

      await tester.pumpWidget(const SizedBox());

      verifyNever(appEventCoordinator.onDashboardHidden());
    });
  });
}

/// Helper method that pumps the dashboard with the DashboardLoadSuccess state and the provided VersionState
Future<void> _pumpSuccessWithVersionState(
  WidgetTester tester, {
  required VersionState state,
  Brightness brightness = Brightness.light,
  double textScaleSize = 1,
  Size surfaceSize = iphoneXSize,
  AppEventCoordinator? appEventCoordinator,
  ObserveWalletLockedUseCase? observeWalletLockedUseCase,
}) async {
  await tester.pumpWidgetWithAppWrapper(
    const DashboardScreen().withState<DashboardBloc, DashboardState>(
      MockDashboardBloc(),
      DashboardLoadSuccess(cards: [WalletMockData.card, WalletMockData.altCard], history: const []),
    ),
    brightness: brightness,
    textScaleSize: textScaleSize,
    surfaceSize: surfaceSize,
    providers: [
      RepositoryProvider<AppEventCoordinator>(create: (c) => appEventCoordinator ?? MockAppEventCoordinator()),
      RepositoryProvider<ObserveWalletLockedUseCase>(
        create: (c) => observeWalletLockedUseCase ?? MockObserveWalletLockedUseCase(),
      ),
      RepositoryProvider<NavigationService>(create: (c) => MockNavigationService()),
      RepositoryProvider<ObserveVersionStateUsecase>(
        create: (c) {
          final mockObserveVersionStateUsecase = MockObserveVersionStateUsecase();
          when(mockObserveVersionStateUsecase.invoke()).thenAnswer((_) => Stream.value(state));
          return mockObserveVersionStateUsecase;
        },
      ),
      RepositoryProvider<BannerCubit>(
        create: (c) {
          final versionStateUseCase = MockObserveVersionStateUsecase();
          when(versionStateUseCase.invoke()).thenAnswer((_) => Stream.value(state));
          final mockShowBannerUseCase = MockObserveShowTourBannerUseCase();
          when(mockShowBannerUseCase.invoke()).thenAnswer((_) => Stream.value(false));
          final mockObserveDashboardNotificationsUseCase = MockObserveDashboardNotificationsUseCase();
          when(mockObserveDashboardNotificationsUseCase.invoke()).thenAnswer((_) => Stream.value([]));
          return BannerCubit(
            mockShowBannerUseCase,
            versionStateUseCase,
            mockObserveDashboardNotificationsUseCase,
          );
        },
      ),
    ],
  );
}
