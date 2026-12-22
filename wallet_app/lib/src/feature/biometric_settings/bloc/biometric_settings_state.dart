part of 'biometric_settings_bloc.dart';

sealed class BiometricSettingsState extends Equatable {
  const BiometricSettingsState();

  @override
  List<Object?> get props => [];
}

class BiometricSettingsInitial extends BiometricSettingsState {}

class BiometricSettingsError extends BiometricSettingsState {
  const BiometricSettingsError();
}

class BiometricSettingsConfirmPin extends BiometricSettingsState {
  const BiometricSettingsConfirmPin();
}

class BiometricSettingsSetupRequired extends BiometricSettingsState {
  const BiometricSettingsSetupRequired();
}

class BiometricSettingsLockedOut extends BiometricSettingsState {
  const BiometricSettingsLockedOut();
}

class BiometricSettingsEnabled extends BiometricSettingsState {
  const BiometricSettingsEnabled();
}

class BiometricSettingsEnableFailed extends BiometricSettingsState {
  final ApplicationError error;

  const BiometricSettingsEnableFailed({required this.error});

  @override
  List<Object> get props => [error];
}

class BiometricSettingsLoaded extends BiometricSettingsState {
  final bool biometricLoginEnabled;

  const BiometricSettingsLoaded({required this.biometricLoginEnabled});

  BiometricSettingsLoaded toggled() => BiometricSettingsLoaded(biometricLoginEnabled: !biometricLoginEnabled);

  @override
  List<Object> get props => [biometricLoginEnabled];
}
