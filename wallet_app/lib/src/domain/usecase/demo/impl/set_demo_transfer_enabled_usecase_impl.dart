import '../../../../data/store/demo_settings_store.dart';
import '../../../model/result/result.dart';
import '../set_demo_transfer_enabled_usecase.dart';

class SetDemoTransferEnabledUseCaseImpl extends SetDemoTransferEnabledUseCase {
  final DemoSettingsStore _demoSettingsStore;

  SetDemoTransferEnabledUseCaseImpl(this._demoSettingsStore);

  @override
  Future<Result<void>> invoke({required bool enabled}) => tryCatch(
    () async => _demoSettingsStore.setEnableTransfer(enabled: enabled),
    'Failed to persist demo transfer setting',
  );
}
