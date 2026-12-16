import '../../../../data/store/demo_settings_store.dart';
import '../../../model/result/result.dart';
import '../is_demo_transfer_enabled_usecase.dart';

class IsDemoTransferEnabledUseCaseImpl extends IsDemoTransferEnabledUseCase {
  final DemoSettingsStore _demoSettingsStore;

  IsDemoTransferEnabledUseCaseImpl(this._demoSettingsStore);

  @override
  Future<Result<bool>> invoke() => tryCatch(
    _demoSettingsStore.getEnableTransfer,
    'Failed to read demo transfer setting',
  );
}
