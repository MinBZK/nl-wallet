import 'dart:async';

import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/data/repository/wallet/wallet_repository.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/usecase/app/check_is_app_initialized_usecase.dart';
import 'package:wallet/src/domain/usecase/biometrics/biometrics.dart';
import 'package:wallet/src/domain/usecase/biometrics/is_biometric_login_enabled_usecase.dart';
import 'package:wallet/src/domain/usecase/pin/unlock_wallet_with_pin_usecase.dart';
import 'package:wallet/src/domain/usecase/wallet/observe_wallet_locked_usecase.dart';
import 'package:wallet/src/feature/biometric_settings/biometric_settings_screen.dart';
import 'package:wallet/src/feature/biometric_settings/bloc/biometric_settings_bloc.dart';
import 'package:wallet/src/feature/common/screen/confirm_with_pin_screen.dart';
import 'package:wallet/src/feature/error/error_screen.dart';
import 'package:wallet/src/util/manager/biometric_unlock_manager.dart';

import '../../../wallet_app_test_widget.dart';
import '../../mocks/wallet_mocks.dart';
import '../../test_util/golden_utils.dart';

class MockBiometricSettingsBloc extends MockBloc<BiometricSettingsEvent, BiometricSettingsState>
    implements BiometricSettingsBloc {
  @override
  Biometrics supportedBiometrics = Biometrics.none;
}

void main() {
  group('goldens', () {
    testGoldens('ltc60 ltc61 Biometrics face loaded light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const BiometricSettingScreen().withState<BiometricSettingsBloc, BiometricSettingsState>(
          MockBiometricSettingsBloc()..supportedBiometrics = Biometrics.face,
          const BiometricSettingsLoaded(biometricLoginEnabled: true),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      await screenMatchesGolden('face_loaded.light');
    });

    testGoldens('ltc60 ltc61 Biometrics finger loaded light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const BiometricSettingScreen().withState<BiometricSettingsBloc, BiometricSettingsState>(
          MockBiometricSettingsBloc()..supportedBiometrics = Biometrics.fingerprint,
          const BiometricSettingsLoaded(biometricLoginEnabled: false),
        ),
        brightness: Brightness.dark,
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      await screenMatchesGolden('finger_loaded.dark');
    });

    testGoldens('ltc60 ltc61 Biometrics initial light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const BiometricSettingScreen().withState<BiometricSettingsBloc, BiometricSettingsState>(
          MockBiometricSettingsBloc()..supportedBiometrics = Biometrics.fingerprint,
          BiometricSettingsInitial(),
        ),
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      await screenMatchesGolden('initial.light');
    });

    testGoldens('ltc60 ltc61 Biometrics some loaded dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const BiometricSettingScreen().withState<BiometricSettingsBloc, BiometricSettingsState>(
          MockBiometricSettingsBloc()..supportedBiometrics = Biometrics.some,
          const BiometricSettingsLoaded(biometricLoginEnabled: true),
        ),
        brightness: Brightness.dark,
        providers: [
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );
      await screenMatchesGolden('some_loaded.dark');
    });

    testGoldens('ltc60 ltc61 Biometrics setup required light', (tester) async {
      final bloc = MockBiometricSettingsBloc()..supportedBiometrics = Biometrics.some;

      whenListen(
        bloc,
        Stream<BiometricSettingsState>.value(const BiometricSettingsSetupRequired()),
        initialState: const BiometricSettingsLoaded(biometricLoginEnabled: false),
      );

      await tester.pumpWidgetWithAppWrapper(
        const BiometricSettingScreen(),
        providers: [
          RepositoryProvider<BiometricSettingsBloc>(create: (c) => bloc),
          RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
        ],
      );

      await screenMatchesGolden('setup_required.light');
    });
  });

  testGoldens('ltc60 ltc61 Biometrics locked out light', (tester) async {
    final bloc = MockBiometricSettingsBloc()..supportedBiometrics = Biometrics.some;

    whenListen(
      bloc,
      Stream<BiometricSettingsState>.value(const BiometricSettingsLockedOut()),
      initialState: const BiometricSettingsLoaded(biometricLoginEnabled: false),
    );

    await tester.pumpWidgetWithAppWrapper(
      const BiometricSettingScreen(),
      providers: [
        RepositoryProvider<BiometricSettingsBloc>(create: (c) => bloc),
        RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
      ],
    );

    await screenMatchesGolden('locked_out.light');
  });

  testGoldens('ltc60 ltc61 Biometrics confirm pin light', (tester) async {
    final bloc = MockBiometricSettingsBloc()..supportedBiometrics = Biometrics.face;
    final mockUnlockUseCase = MockUnlockWalletWithPinUseCase();

    whenListen(
      bloc,
      Stream<BiometricSettingsState>.value(const BiometricSettingsConfirmPin()),
      initialState: const BiometricSettingsLoaded(biometricLoginEnabled: false),
    );

    await tester.pumpWidgetWithAppWrapper(
      const BiometricSettingScreen(),
      providers: _pinConfirmationProviders(bloc, mockUnlockUseCase),
    );

    await screenMatchesGolden('confirm_pin.light');
  });

  testGoldens('ltc60 ltc61 Biometrics pin confirmed light', (tester) async {
    final bloc = MockBiometricSettingsBloc()..supportedBiometrics = Biometrics.fingerprint;
    final mockUnlockUseCase = MockUnlockWalletWithPinUseCase();

    final states = StreamController<BiometricSettingsState>();
    addTearDown(states.close);
    whenListen(bloc, states.stream, initialState: const BiometricSettingsLoaded(biometricLoginEnabled: false));
    states.add(const BiometricSettingsConfirmPin());

    await tester.pumpWidgetWithAppWrapper(
      const BiometricSettingScreen(),
      providers: _pinConfirmationProviders(bloc, mockUnlockUseCase),
    );

    /// Enter a pin to enable biometrics
    await tester.tap(find.byKey(const Key('keyboardDigitKey#1')));
    await tester.tap(find.byKey(const Key('keyboardDigitKey#1')));
    await tester.tap(find.byKey(const Key('keyboardDigitKey#1')));
    await tester.tap(find.byKey(const Key('keyboardDigitKey#3')));
    await tester.tap(find.byKey(const Key('keyboardDigitKey#3')));
    await tester.tap(find.byKey(const Key('keyboardDigitKey#3')));

    await tester.pumpAndSettle();
    states.add(const BiometricSettingsEnabled());
    await tester.pumpAndSettle();

    await screenMatchesGolden('pin_confirmed.light');
  });

  group('widgets', () {
    testWidgets('should close the pin screen and show an error when enabling fails after pin confirmation', (
      tester,
    ) async {
      final bloc = MockBiometricSettingsBloc()..supportedBiometrics = Biometrics.fingerprint;
      final mockUnlockUseCase = MockUnlockWalletWithPinUseCase();

      final states = StreamController<BiometricSettingsState>();
      addTearDown(states.close);
      whenListen(bloc, states.stream, initialState: const BiometricSettingsLoaded(biometricLoginEnabled: false));
      states.add(const BiometricSettingsConfirmPin());

      await tester.pumpWidgetWithAppWrapper(
        const BiometricSettingScreen(),
        providers: _pinConfirmationProviders(bloc, mockUnlockUseCase),
      );

      await tester.tap(find.byKey(const Key('keyboardDigitKey#1')));
      await tester.tap(find.byKey(const Key('keyboardDigitKey#1')));
      await tester.tap(find.byKey(const Key('keyboardDigitKey#1')));
      await tester.tap(find.byKey(const Key('keyboardDigitKey#3')));
      await tester.tap(find.byKey(const Key('keyboardDigitKey#3')));
      await tester.tap(find.byKey(const Key('keyboardDigitKey#3')));

      await tester.pumpAndSettle();
      states.add(const BiometricSettingsEnableFailed(error: GenericError('failed', sourceError: 'test')));
      await tester.pumpAndSettle();

      expect(find.byType(ConfirmWithPinScreen), findsNothing);
      expect(find.byType(ErrorScreen), findsOneWidget);
    });
  });
}

List<RepositoryProvider> _pinConfirmationProviders(
  BiometricSettingsBloc bloc,
  UnlockWalletWithPinUseCase unlockUseCase,
) => [
  RepositoryProvider<BiometricSettingsBloc>(create: (c) => bloc),
  RepositoryProvider<WalletRepository>(
    create: (c) {
      final mock = MockWalletRepository();
      when(mock.isLockedStream).thenAnswer((_) => Stream.value(false));
      return mock;
    },
  ),
  RepositoryProvider<IsWalletInitializedUseCase>(
    create: (c) {
      final mock = MockIsWalletInitializedUseCase();
      when(mock.invoke()).thenAnswer((_) async => true);
      return mock;
    },
  ),
  RepositoryProvider<IsBiometricLoginEnabledUseCase>(
    create: (c) {
      final mock = MockIsBiometricLoginEnabledUseCase();
      when(mock.invoke()).thenAnswer((_) async => true);
      return mock;
    },
  ),
  RepositoryProvider<BiometricUnlockManager>(create: (c) => MockBiometricUnlockManager()),
  RepositoryProvider<UnlockWalletWithPinUseCase>(create: (c) => unlockUseCase),
  RepositoryProvider<CheckPinUseCase>(create: (c) => unlockUseCase),
  RepositoryProvider<ObserveWalletLockedUseCase>(create: (_) => MockObserveWalletLockedUseCase()),
];
