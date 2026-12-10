import 'package:flutter_test/flutter_test.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:wallet/src/data/store/impl/demo_settings_store_impl.dart';

void main() {
  setUp(() => SharedPreferences.setMockInitialValues({}));

  test('should default enableTransfer to false', () async {
    expect(await DemoSettingsStoreImpl(SharedPreferences.getInstance).getEnableTransfer(), isFalse);
  });

  test('should persist enableTransfer', () async {
    await DemoSettingsStoreImpl(SharedPreferences.getInstance).setEnableTransfer(enabled: true);

    expect(await DemoSettingsStoreImpl(SharedPreferences.getInstance).getEnableTransfer(), isTrue);
  });
}
