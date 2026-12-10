import '../demo_settings_store.dart';
import '../shared_preferences_provider.dart';

const _kEnableTransferKey = 'demo_settings_enable_transfer';
const _kDefaultEnableTransfer = false;

class DemoSettingsStoreImpl extends DemoSettingsStore {
  final PreferenceProvider _preferences;

  DemoSettingsStoreImpl(this._preferences);

  @override
  Future<bool> getEnableTransfer() async {
    final prefs = await _preferences.call();
    return prefs.getBool(_kEnableTransferKey) ?? _kDefaultEnableTransfer;
  }

  @override
  Future<void> setEnableTransfer({required bool enabled}) async {
    final prefs = await _preferences.call();
    await prefs.setBool(_kEnableTransferKey, enabled);
  }
}
