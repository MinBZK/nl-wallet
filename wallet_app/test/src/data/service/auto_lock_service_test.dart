import 'package:flutter_test/flutter_test.dart';
import 'package:rxdart/rxdart.dart';
import 'package:wallet/src/data/service/auto_lock_service.dart';

void main() {
  late AutoLockService service;

  setUp(() {
    service = AutoLockService();
  });

  tearDown(() {
    service.dispose();
  });

  test('should have autoLockEnabled true initially', () {
    expect(service.autoLockEnabled, isTrue);
  });

  test('should add an event to the activityStream on resetIdleTimeout', () {
    expectLater(service.activityStream, emits(null));
    service.resetIdleTimeout();
  });

  test('should update autoLockEnabled and emit on autoLockStream on setAutoLock', () {
    expect(service.autoLockEnabled, isTrue);
    expectLater(service.autoLockStream, emitsInOrder([true, false]));

    service.setAutoLock(enabled: false);

    expect(service.autoLockEnabled, isFalse);
  });

  test('should not emit on setAutoLock if the value is the same', () {
    expectLater(service.autoLockStream, emitsInOrder([true, false]));

    // Setting AutoLock multiple times does not cause autoLockStream to emit multiple times
    service.setAutoLock(enabled: false);
    service.setAutoLock(enabled: false);
    service.setAutoLock(enabled: false);
  });

  test('should reset the idle timeout when enabling autoLock', () {
    // Set to false first
    service.setAutoLock(enabled: false);

    // Expect an event on activity stream when we enable it
    expectLater(service.activityStream, emits(null));
    service.setAutoLock(enabled: true);
  });

  test('should close streams on dispose', () {
    final activityController = PublishSubject<void>();
    final autoLockController = BehaviorSubject<bool>();
    final customService = AutoLockService(
      activityStream: activityController,
      autoLockStream: autoLockController,
    );

    customService.dispose();

    expect(activityController.isClosed, isTrue);
    expect(autoLockController.isClosed, isTrue);
  });
}
