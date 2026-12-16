import 'dart:ui';

import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/usecase/biometrics/get_available_biometrics_usecase.dart';
import 'package:wallet/src/feature/splash/bloc/splash_bloc.dart';
import 'package:wallet/src/feature/splash/splash_screen.dart';
import 'package:wallet/src/navigation/wallet_routes.dart';

import '../../../wallet_app_test_widget.dart';
import '../../mocks/wallet_mocks.dart';
import '../../test_util/golden_utils.dart';

class MockSplashBloc extends MockBloc<SplashEvent, SplashState> implements SplashBloc {}

void main() {
  group('goldens', () {
    testGoldens('SplashScreen initial light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SplashScreen().withState<SplashBloc, SplashState>(
          MockSplashBloc(),
          SplashInitial(),
        ),
        providers: [
          RepositoryProvider<GetAvailableBiometricsUseCase>(create: (context) => MockGetAvailableBiometricsUseCase()),
        ],
      );
      await screenMatchesGolden('initial.light');
    });

    testGoldens('SplashScreen initial dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SplashScreen().withState<SplashBloc, SplashState>(
          MockSplashBloc(),
          SplashInitial(),
        ),
        brightness: Brightness.dark,
        providers: [
          RepositoryProvider<GetAvailableBiometricsUseCase>(create: (context) => MockGetAvailableBiometricsUseCase()),
        ],
      );
      await screenMatchesGolden('initial.dark');
    });
  });

  group('widgets', () {
    testWidgets('should navigate to the demo screen when NOT registered', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SplashScreen().withState<SplashBloc, SplashState>(
          MockSplashBloc(),
          const SplashLoaded(.onboarding),
        ),
        providers: [
          RepositoryProvider<GetAvailableBiometricsUseCase>(create: (context) => MockGetAvailableBiometricsUseCase()),
        ],
      );
      await tester.pumpAndSettle();

      expect(find.text(WalletRoutes.demoRoute), findsOneWidget);
    });

    testWidgets('should navigate to personalization when registered and pid is NOT available', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SplashScreen().withState<SplashBloc, SplashState>(
          MockSplashBloc(),
          const SplashLoaded(.pidRetrieval),
        ),
        providers: [
          RepositoryProvider<GetAvailableBiometricsUseCase>(create: (context) => MockGetAvailableBiometricsUseCase()),
        ],
      );
      await tester.pumpAndSettle();

      expect(find.text(WalletRoutes.walletPersonalizeRoute), findsOneWidget);
    });

    testWidgets('should navigate to home when registered and pid is available', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SplashScreen().withState<SplashBloc, SplashState>(
          MockSplashBloc(),
          const SplashLoaded(.dashboard),
        ),
        providers: [
          RepositoryProvider<GetAvailableBiometricsUseCase>(create: (context) => MockGetAvailableBiometricsUseCase()),
        ],
      );
      await tester.pumpAndSettle();

      expect(find.text(WalletRoutes.dashboardRoute), findsOneWidget);
    });

    testWidgets('should navigate to recover session when an issuance/disclosure session was left stuck', (
      tester,
    ) async {
      await tester.pumpWidgetWithAppWrapper(
        const SplashScreen().withState<SplashBloc, SplashState>(
          MockSplashBloc(),
          const SplashLoaded(.recoverSession),
        ),
        providers: [
          RepositoryProvider<GetAvailableBiometricsUseCase>(create: (context) => MockGetAvailableBiometricsUseCase()),
        ],
      );
      await tester.pumpAndSettle();

      expect(find.text(WalletRoutes.recoverSessionRoute), findsOneWidget);
    });
  });
}
