import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:wallet/src/data/store/impl/notification_settings_store_impl.dart';
import 'package:wallet/src/data/store/notification_settings_store.dart';

const kInitialPushNotificationsEnabledValue = false;

void main() {
  late NotificationSettingsStore notificationSettingsStore;
  late SharedPreferences mockSharedPreferences;

  setUp(() async {
    SharedPreferences.setMockInitialValues({});
    mockSharedPreferences = await SharedPreferences.getInstance();

    notificationSettingsStore = NotificationSettingsStoreImpl(() async => mockSharedPreferences);
  });

  tearDown(() async {
    await mockSharedPreferences.clear();
    SharedPreferences.resetStatic();
  });

  test('should return null initially from getShowNotificationRequestFlag', () async {
    final result = await notificationSettingsStore.getShowNotificationRequestFlag();
    expect(result, isNull);
  });

  test(
    'should store and return the flag with setShowNotificationRequestFlag and getShowNotificationRequestFlag',
    () async {
      await notificationSettingsStore.setShowNotificationRequestFlag(showNotificationRequest: true);
      var result = await notificationSettingsStore.getShowNotificationRequestFlag();

      expect(result, true);

      await notificationSettingsStore.setShowNotificationRequestFlag(showNotificationRequest: false);
      result = await notificationSettingsStore.getShowNotificationRequestFlag();
      expect(result, false);
    },
  );

  test('should remove the flag on setShowNotificationRequestFlag with null', () async {
    await notificationSettingsStore.setShowNotificationRequestFlag(showNotificationRequest: true);
    await notificationSettingsStore.setShowNotificationRequestFlag(showNotificationRequest: null);
    final result = await notificationSettingsStore.getShowNotificationRequestFlag();

    expect(result, isNull);
  });

  test('should return false by default from getPushNotificationsEnabled', () async {
    final result = await notificationSettingsStore.getPushNotificationsEnabled();
    expect(result, kInitialPushNotificationsEnabledValue);
  });

  test('should store and return the value with setPushNotificationsEnabled and getPushNotificationsEnabled', () async {
    await notificationSettingsStore.setPushNotificationsEnabled(enabled: false);
    var result = await notificationSettingsStore.getPushNotificationsEnabled();

    expect(result, false);

    await notificationSettingsStore.setPushNotificationsEnabled(enabled: true);
    result = await notificationSettingsStore.getPushNotificationsEnabled();
    expect(result, true);
  });

  test('should emit changes on observePushNotificationsEnabled', () async {
    final completer = Completer<void>();
    final stream = notificationSettingsStore.observePushNotificationsEnabled();

    // Expect initial value
    expect(stream, emits(kInitialPushNotificationsEnabledValue));

    // Set new value and expect it to be emitted
    final subscription = stream.skip(1).listen((event) {
      expect(event, true);
      completer.complete();
    });

    await notificationSettingsStore.setPushNotificationsEnabled(enabled: true);
    await completer.future;
    await subscription.cancel();
  });

  test('should not emit duplicates on observePushNotificationsEnabled', () async {
    final completer = Completer<void>();
    final stream = notificationSettingsStore.observePushNotificationsEnabled();
    int emissionCount = 0;

    final subscription = stream.listen((event) {
      emissionCount++;
      if (emissionCount == 2) {
        // After the initial emission and one change
        completer.complete();
      }
    });

    await notificationSettingsStore.setPushNotificationsEnabled(
      enabled: kInitialPushNotificationsEnabledValue,
    ); // Set the same (initial) value again
    await notificationSettingsStore.setPushNotificationsEnabled(
      enabled: kInitialPushNotificationsEnabledValue,
    ); // Set the same (initial) value again
    await notificationSettingsStore.setPushNotificationsEnabled(
      enabled: kInitialPushNotificationsEnabledValue,
    ); // Set the same (initial) value again
    await notificationSettingsStore.setPushNotificationsEnabled(enabled: true);
    await completer.future;

    expect(emissionCount, 2); // Should only have emitted twice (initial and the change)
    await subscription.cancel();
  });
}
