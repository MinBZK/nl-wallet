import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/close_proximity/ble_connection_event.dart';
import 'package:wallet/src/wallet_core/error/core_error.dart';

void main() {
  test('should compare BleAdvertising events as expected', () {
    final a = const BleAdvertising('a');
    final a2 = const BleAdvertising('a');
    final b = const BleAdvertising('b');

    expect(a, isNot(equals(b)));
    expect(a, equals(a2));
  });

  test('should compare BleConnected events as expected', () {
    final a = const BleConnected();
    final a2 = const BleConnected();

    expect(a, equals(a2));
  });

  test('should compare BleDeviceRequestReceived events as expected', () {
    final a = const BleDeviceRequestReceived();
    final a2 = const BleDeviceRequestReceived();

    expect(a, equals(a2));
  });

  test('should compare BleDisconnected events as expected', () {
    final a = const BleDisconnected();
    final a2 = const BleDisconnected();

    expect(a, equals(a2));
  });

  test('should compare BleError events as expected', () {
    const error = CoreGenericError('test');
    final a = const BleError(error);
    final a2 = const BleError(error);
    final b = const BleError(CoreCancelledSessionError('test'));

    expect(a, isNot(equals(b)));
    expect(a, equals(a2));
  });
}
