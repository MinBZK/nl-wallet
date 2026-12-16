import 'dart:async';

import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/usecase/app/check_is_app_initialized_usecase.dart';
import 'package:wallet/src/domain/usecase/biometrics/is_biometric_login_enabled_usecase.dart';
import 'package:wallet/src/feature/common/widget/wallet_logo.dart';
import 'package:wallet/src/feature/pin/bloc/pin_bloc.dart';
import 'package:wallet/src/feature/pin/pin_overlay.dart';
import 'package:wallet/src/util/manager/biometric_unlock_manager.dart';

import '../../../wallet_app_test_widget.dart';
import '../../mocks/wallet_mocks.dart';
import '../../test_util/golden_utils.dart';

void main() {
  late IsWalletInitializedUseCase isWalletInitializedUseCase;

  setUp(() {
    isWalletInitializedUseCase = Mocks.create();
    when(isWalletInitializedUseCase.invoke()).thenAnswer((realInvocation) async => true);
  });

  testWidgets('should show child when status is unlocked & registered for PinOverlay', (tester) async {
    await tester.pumpWidgetWithAppWrapper(
      PinOverlay(
        bloc: PinBloc(Mocks.create()),
        isLockedStream: Stream.value(false),
        child: const Text('child'),
      ),
      providers: [
        RepositoryProvider<IsWalletInitializedUseCase>(create: (context) => isWalletInitializedUseCase),
        RepositoryProvider<IsBiometricLoginEnabledUseCase>(create: (_) => MockIsBiometricLoginEnabledUseCase()),
        RepositoryProvider<BiometricUnlockManager>(create: (c) => MockBiometricUnlockManager()),
      ],
    );

    // Make sure stream is processed
    await tester.pumpAndSettle();

    // Setup finders
    final titleFinder = find.text('child', findRichText: true);

    // Verify all expected widgets show up once
    expect(titleFinder, findsOneWidget);
  });

  testWidgets('should still render the child below PinOverlay when the app is locked', (tester) async {
    await tester.pumpWidgetWithAppWrapper(
      PinOverlay(
        bloc: PinBloc(Mocks.create()),
        isLockedStream: Stream.value(true),
        child: const Text('child'),
      ),
      providers: [
        RepositoryProvider<IsWalletInitializedUseCase>(create: (context) => isWalletInitializedUseCase),
        RepositoryProvider<IsBiometricLoginEnabledUseCase>(create: (_) => MockIsBiometricLoginEnabledUseCase()),
        RepositoryProvider<BiometricUnlockManager>(create: (c) => MockBiometricUnlockManager()),
      ],
    );

    // Make sure stream is processed
    await tester.pumpAndSettle();

    // Setup finders
    final titleFinder = find.text('child', findRichText: true);
    final pinOverlayFinder = find.byType(PinOverlay);

    // Verify title widget is in the tree (so potential state is kept)
    expect(titleFinder, findsOneWidget);

    // Verify the pinOverlay is rendered to block the UI below
    expect(pinOverlayFinder, findsOneWidget);
  });

  testGoldens('PinOverlay obscures content when locked light', (tester) async {
    await tester.pumpWidgetWithAppWrapper(
      PinOverlay(
        bloc: PinBloc(Mocks.create()),
        isLockedStream: Stream.value(true),
        child: const Center(child: WalletLogo(size: 50)),
      ),
      providers: [
        RepositoryProvider<IsWalletInitializedUseCase>(create: (context) => isWalletInitializedUseCase),
        RepositoryProvider<IsBiometricLoginEnabledUseCase>(create: (_) => MockIsBiometricLoginEnabledUseCase()),
        RepositoryProvider<BiometricUnlockManager>(create: (c) => MockBiometricUnlockManager()),
      ],
    );
    await tester.pumpAndSettle();

    await screenMatchesGolden('pin_overlay/locked.light');
  });

  testGoldens('PinOverlay should NOT obscure content when unlocked light', (tester) async {
    await tester.pumpWidgetWithAppWrapper(
      PinOverlay(
        bloc: PinBloc(Mocks.create()),
        isLockedStream: Stream.value(false),
        child: const Center(child: WalletLogo(size: 50)),
      ),
      providers: [
        RepositoryProvider<IsWalletInitializedUseCase>(create: (context) => isWalletInitializedUseCase),
        RepositoryProvider<IsBiometricLoginEnabledUseCase>(create: (_) => MockIsBiometricLoginEnabledUseCase()),
        RepositoryProvider<BiometricUnlockManager>(create: (c) => MockBiometricUnlockManager()),
      ],
    );
    await tester.pumpAndSettle();

    await screenMatchesGolden('pin_overlay/unlocked.light');
  });

  group('system back', () {
    Future<void> pushPinOverlay(WidgetTester tester, {required bool locked}) async {
      final navigatorKey = GlobalKey<NavigatorState>();
      await tester.pumpWidgetWithAppWrapper(
        const Text('previous'),
        navigatorKey: navigatorKey,
        providers: [
          RepositoryProvider<IsWalletInitializedUseCase>(create: (context) => isWalletInitializedUseCase),
          RepositoryProvider<IsBiometricLoginEnabledUseCase>(create: (_) => MockIsBiometricLoginEnabledUseCase()),
          RepositoryProvider<BiometricUnlockManager>(create: (c) => MockBiometricUnlockManager()),
        ],
      );
      unawaited(
        navigatorKey.currentState!.push(
          MaterialPageRoute<void>(
            builder: (_) => PinOverlay(
              bloc: PinBloc(Mocks.create()),
              isLockedStream: Stream.value(locked),
              child: const Text('child'),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
    }

    testWidgets('should not close the screen below the overlay while locked', (tester) async {
      await pushPinOverlay(tester, locked: true);

      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();

      expect(find.text('child'), findsOneWidget);
      expect(find.text('previous'), findsNothing);
    });

    testWidgets('should close the screen when unlocked', (tester) async {
      await pushPinOverlay(tester, locked: false);

      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();

      expect(find.text('child'), findsNothing);
      expect(find.text('previous'), findsOneWidget);
    });
  });

  testWidgets('should show child when status is locked & NOT registered for PinOverlay', (tester) async {
    when(isWalletInitializedUseCase.invoke()).thenAnswer((realInvocation) async => false);

    await tester.pumpWidgetWithAppWrapper(
      PinOverlay(
        bloc: PinBloc(Mocks.create()),
        isLockedStream: Stream.value(true),
        child: const Text('child'),
      ),
      providers: [
        RepositoryProvider<IsWalletInitializedUseCase>(create: (context) => isWalletInitializedUseCase),
        RepositoryProvider<IsBiometricLoginEnabledUseCase>(create: (_) => MockIsBiometricLoginEnabledUseCase()),
        RepositoryProvider<BiometricUnlockManager>(create: (c) => MockBiometricUnlockManager()),
      ],
    );

    // Make sure stream is processed
    await tester.pumpAndSettle();

    // Setup finders
    final titleFinder = find.text('child', findRichText: true);

    // Verify all expected widgets show up once
    expect(titleFinder, findsOneWidget);
  });
}
