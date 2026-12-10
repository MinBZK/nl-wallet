import 'dart:async';

import 'package:app_settings/app_settings_method_channel.dart';
import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:permission_handler/permission_handler.dart';
import 'package:wallet/src/data/service/app_lifecycle_service.dart';
import 'package:wallet/src/domain/model/permission/permission_check_result.dart';
import 'package:wallet/src/feature/notification/bloc/manage_notifications_bloc.dart';

import '../../../mocks/wallet_mocks.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  late MockCheckPermissionUseCase checkPermissionUseCase;
  late MockRequestPermissionUseCase requestPermissionUseCase;
  late MockObservePushNotificationsSettingUseCase observePushNotificationsSettingUseCase;
  late MockSetPushNotificationsSettingUseCase setPushNotificationsSettingUseCase;
  late AppLifecycleService lifecycleService;

  final List<String> methodCallLog = <String>[];

  setUp(() {
    checkPermissionUseCase = MockCheckPermissionUseCase();
    requestPermissionUseCase = MockRequestPermissionUseCase();
    observePushNotificationsSettingUseCase = MockObservePushNotificationsSettingUseCase();
    setPushNotificationsSettingUseCase = MockSetPushNotificationsSettingUseCase();
    lifecycleService = AppLifecycleService();

    when(setPushNotificationsSettingUseCase.invoke(enabled: anyNamed('enabled'))).thenAnswer((_) async {});

    methodCallLog.clear();
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(
      MethodChannelAppSettings().methodChannel,
      (methodCall) async {
        methodCallLog.add(methodCall.method);
        return null;
      },
    );
  });

  blocTest(
    'should have the initial state',
    setUp: () {
      when(observePushNotificationsSettingUseCase.invoke()).thenAnswer((_) => Stream.value(true));
    },
    build: () => ManageNotificationsBloc(
      checkPermissionUseCase,
      requestPermissionUseCase,
      observePushNotificationsSettingUseCase,
      setPushNotificationsSettingUseCase,
      lifecycleService,
    ),
    verify: (bloc) => expect(bloc.state, const ManageNotificationsInitial()),
  );

  group('on load', () {
    blocTest(
      'should emit the loaded state when enabled and permission granted',
      setUp: () {
        when(observePushNotificationsSettingUseCase.invoke()).thenAnswer((_) => Stream.value(true));
        when(
          checkPermissionUseCase.invoke([Permission.notification]),
        ).thenAnswer((_) async => const PermissionCheckResult(isGranted: true, isPermanentlyDenied: false));
      },
      build: () => ManageNotificationsBloc(
        checkPermissionUseCase,
        requestPermissionUseCase,
        observePushNotificationsSettingUseCase,
        setPushNotificationsSettingUseCase,
        lifecycleService,
      ),
      act: (bloc) => bloc.add(const ManageNotificationsLoadTriggered()),
      expect: () => [const ManageNotificationsLoaded(pushEnabled: true)],
    );

    blocTest(
      'should emit the loaded state when enabled and permission denied',
      setUp: () {
        when(observePushNotificationsSettingUseCase.invoke()).thenAnswer((_) => Stream.value(true));
        when(
          checkPermissionUseCase.invoke([Permission.notification]),
        ).thenAnswer((_) async => const PermissionCheckResult(isGranted: false, isPermanentlyDenied: false));
      },
      build: () => ManageNotificationsBloc(
        checkPermissionUseCase,
        requestPermissionUseCase,
        observePushNotificationsSettingUseCase,
        setPushNotificationsSettingUseCase,
        lifecycleService,
      ),
      act: (bloc) => bloc.add(const ManageNotificationsLoadTriggered()),
      expect: () => [const ManageNotificationsLoaded(pushEnabled: false)],
    );

    blocTest(
      'should emit the loaded state when disabled and permission granted',
      setUp: () {
        when(observePushNotificationsSettingUseCase.invoke()).thenAnswer((_) => Stream.value(false));
        when(
          checkPermissionUseCase.invoke([Permission.notification]),
        ).thenAnswer((_) async => const PermissionCheckResult(isGranted: true, isPermanentlyDenied: false));
      },
      build: () => ManageNotificationsBloc(
        checkPermissionUseCase,
        requestPermissionUseCase,
        observePushNotificationsSettingUseCase,
        setPushNotificationsSettingUseCase,
        lifecycleService,
      ),
      act: (bloc) => bloc.add(const ManageNotificationsLoadTriggered()),
      expect: () => [const ManageNotificationsLoaded(pushEnabled: false)],
    );
  });

  group('on toggle', () {
    blocTest(
      'should handle toggling off',
      build: () => ManageNotificationsBloc(
        checkPermissionUseCase,
        requestPermissionUseCase,
        observePushNotificationsSettingUseCase,
        setPushNotificationsSettingUseCase,
        lifecycleService,
      ),
      seed: () => const ManageNotificationsLoaded(pushEnabled: true),
      act: (bloc) => bloc.add(const ManageNotificationsPushNotificationsToggled()),
      expect: () => [const ManageNotificationsLoaded(pushEnabled: false)],
      verify: (_) {
        verify(setPushNotificationsSettingUseCase.invoke(enabled: false));
      },
    );

    blocTest(
      'should handle toggling on (permission already granted)',
      setUp: () {
        when(
          checkPermissionUseCase.invoke([Permission.notification]),
        ).thenAnswer((_) async => const PermissionCheckResult(isGranted: true, isPermanentlyDenied: false));
      },
      build: () => ManageNotificationsBloc(
        checkPermissionUseCase,
        requestPermissionUseCase,
        observePushNotificationsSettingUseCase,
        setPushNotificationsSettingUseCase,
        lifecycleService,
      ),
      seed: () => const ManageNotificationsLoaded(pushEnabled: false),
      act: (bloc) => bloc.add(const ManageNotificationsPushNotificationsToggled()),
      expect: () => [const ManageNotificationsLoaded(pushEnabled: true)],
      verify: (_) {
        verify(setPushNotificationsSettingUseCase.invoke(enabled: true));
      },
    );

    blocTest(
      'should trigger os level settings when toggling on (permission permanently denied)',
      setUp: () {
        when(
          checkPermissionUseCase.invoke([Permission.notification]),
        ).thenAnswer((_) async => const PermissionCheckResult(isGranted: false, isPermanentlyDenied: true));
      },
      build: () => ManageNotificationsBloc(
        checkPermissionUseCase,
        requestPermissionUseCase,
        observePushNotificationsSettingUseCase,
        setPushNotificationsSettingUseCase,
        lifecycleService,
      ),
      seed: () => const ManageNotificationsLoaded(pushEnabled: false),
      act: (bloc) => bloc.add(const ManageNotificationsPushNotificationsToggled()),
      expect: () => [],
      verify: (_) {
        expect(methodCallLog, <String>['openSettings']);
      },
    );

    blocTest(
      'should handle toggling on (request and grant permission)',
      setUp: () {
        when(
          checkPermissionUseCase.invoke([Permission.notification]),
        ).thenAnswer((_) async => const PermissionCheckResult(isGranted: false, isPermanentlyDenied: false));
        when(
          requestPermissionUseCase.invoke([Permission.notification]),
        ).thenAnswer((_) async => const PermissionCheckResult(isGranted: true, isPermanentlyDenied: false));
      },
      build: () => ManageNotificationsBloc(
        checkPermissionUseCase,
        requestPermissionUseCase,
        observePushNotificationsSettingUseCase,
        setPushNotificationsSettingUseCase,
        lifecycleService,
      ),
      seed: () => const ManageNotificationsLoaded(pushEnabled: false),
      act: (bloc) => bloc.add(const ManageNotificationsPushNotificationsToggled()),
      expect: () => [const ManageNotificationsLoaded(pushEnabled: true)],
      verify: (_) {
        verify(requestPermissionUseCase.invoke([Permission.notification]));
        verify(setPushNotificationsSettingUseCase.invoke(enabled: true));
      },
    );

    blocTest(
      'should handle toggling on (request and deny permission)',
      setUp: () {
        when(
          checkPermissionUseCase.invoke([Permission.notification]),
        ).thenAnswer((_) async => const PermissionCheckResult(isGranted: false, isPermanentlyDenied: false));
        when(
          requestPermissionUseCase.invoke([Permission.notification]),
        ).thenAnswer((_) async => const PermissionCheckResult(isGranted: false, isPermanentlyDenied: false));
      },
      build: () => ManageNotificationsBloc(
        checkPermissionUseCase,
        requestPermissionUseCase,
        observePushNotificationsSettingUseCase,
        setPushNotificationsSettingUseCase,
        lifecycleService,
      ),
      seed: () => const ManageNotificationsLoaded(pushEnabled: false),
      act: (bloc) => bloc.add(const ManageNotificationsPushNotificationsToggled()),
      expect: () => [/* no state changer */],
      verify: (_) {
        verify(requestPermissionUseCase.invoke([Permission.notification]));
        verify(setPushNotificationsSettingUseCase.invoke(enabled: false));
      },
    );

    blocTest(
      'should emit result when onResume triggers permission and settings check and',
      setUp: () {
        when(observePushNotificationsSettingUseCase.invoke()).thenAnswer((_) => Stream.value(true));
        when(
          checkPermissionUseCase.invoke([Permission.notification]),
        ).thenAnswer((_) async => const PermissionCheckResult(isGranted: true, isPermanentlyDenied: false));
        when(
          requestPermissionUseCase.invoke([Permission.notification]),
        ).thenAnswer((_) async => const PermissionCheckResult(isGranted: true, isPermanentlyDenied: false));
      },
      build: () => ManageNotificationsBloc(
        checkPermissionUseCase,
        requestPermissionUseCase,
        observePushNotificationsSettingUseCase,
        setPushNotificationsSettingUseCase,
        lifecycleService,
      ),
      seed: () => const ManageNotificationsLoaded(pushEnabled: false),
      act: (bloc) => lifecycleService.notifyStateChanged(.resumed),
      expect: () => [const ManageNotificationsLoaded(pushEnabled: true)],
      verify: (_) {
        verify(observePushNotificationsSettingUseCase.invoke());
        verify(checkPermissionUseCase.invoke([Permission.notification]));
      },
    );
  });
}
