/// Demo settings, persisted so they survive an app restart (e.g. halfway through onboarding).
abstract class DemoSettingsStore {
  /// Whether the wallet transfer option is offered after the personalization flow.
  ///
  /// Defaults to false, can be enabled from the demo settings screen. Cleared when the wallet is reset.
  Future<bool> getEnableTransfer();

  Future<void> setEnableTransfer({required bool enabled});
}
