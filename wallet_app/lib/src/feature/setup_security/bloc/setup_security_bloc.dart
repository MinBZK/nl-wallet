import 'dart:async';

import 'package:equatable/equatable.dart';
import 'package:fimber/fimber.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../domain/model/bloc/error_state.dart';
import '../../../domain/model/flow_progress.dart';
import '../../../domain/model/pin/pin_validation_error.dart';
import '../../../domain/model/result/application_error.dart';
import '../../../domain/usecase/biometrics/biometric_authentication_result.dart';
import '../../../domain/usecase/biometrics/get_enrolled_biometrics_usecase.dart';
import '../../../domain/usecase/biometrics/request_biometrics_usecase.dart';
import '../../../domain/usecase/biometrics/set_biometrics_usecase.dart';
import '../../../domain/usecase/pin/check_is_valid_pin_usecase.dart';
import '../../../domain/usecase/wallet/create_wallet_usecase.dart';
import '../../../util/cast_util.dart';
import '../../../util/extension/string_extension.dart';
import '../../../util/helper/onboarding_helper.dart';
import '../../../wallet_constants.dart';

part 'setup_security_event.dart';
part 'setup_security_state.dart';

const int _kMaxConfirmAttempts = 1;

class SetupSecurityBloc extends Bloc<SetupSecurityEvent, SetupSecurityState> {
  final CheckIsValidPinUseCase checkIsValidPinUseCase;
  final CreateWalletUseCase createWalletUseCase;
  final GetEnrolledBiometricsUseCase getEnrolledBiometricsUseCase;
  final SetBiometricsUseCase setBiometricsUseCase;
  final RequestBiometricsUseCase requestBiometricsUseCase;

  String _newPin = '';
  String _confirmPin = '';
  int _confirmAttempt = 0;

  SetupSecurityBloc(
    this.checkIsValidPinUseCase,
    this.createWalletUseCase,
    this.getEnrolledBiometricsUseCase,
    this.setBiometricsUseCase,
    this.requestBiometricsUseCase,
  ) : super(const SetupSecuritySelectPinInProgress(0)) {
    on<SetupSecurityBackPressed>(_onSetupSecurityBackPressedEvent);
    on<PinDigitPressed>(_onPinDigitPressedEvent);
    on<PinBackspacePressed>(_onPinBackspacePressedEvent);
    on<PinClearPressed>(_onPinClearPressedEvent);
    on<SetupSecurityRetryPressed>(_onRetryPressed);
    on<EnableBiometricsPressed>(_onEnableBiometricsPressed);
    on<SkipBiometricsPressed>(_onSkipBiometricsPressed);
  }

  Future<void> _onSetupSecurityBackPressedEvent(
    SetupSecurityBackPressed event,
    Emitter<SetupSecurityState> emit,
  ) async {
    if (state.canGoBack) {
      if (state is SetupSecurityPinConfirmationInProgress) await _resetFlow(emit);
      if (state is SetupSecurityPinConfirmationFailed) await _resetFlow(emit);
    }
  }

  Future<void> _onPinDigitPressedEvent(PinDigitPressed event, Emitter<SetupSecurityState> emit) async {
    final state = this.state;
    if (state is SetupSecuritySelectPinInProgress || state is SetupSecuritySelectPinFailed) {
      await _onSelectPinDigitEvent(event, emit);
    }
    if (state is SetupSecurityPinConfirmationInProgress || state is SetupSecurityPinConfirmationFailed) {
      await _onConfirmPinDigitEvent(event, emit);
    }
  }

  Future<void> _onSelectPinDigitEvent(PinDigitPressed event, Emitter<SetupSecurityState> emit) async {
    _newPin += event.digit.toString();
    if (_newPin.length < kPinDigits) {
      emit(SetupSecuritySelectPinInProgress(_newPin.length));
      return; // User is still entering pin
    }
    assert(_newPin.length == kPinDigits, 'Unexpected pin length');

    final checkPinResult = await checkIsValidPinUseCase.invoke(_newPin);
    await checkPinResult.process(
      onSuccess: (_) => emit(const SetupSecurityPinConfirmationInProgress(0)),
      onError: (error) {
        _newPin = '';
        final reason = tryCast<ValidatePinError>(error)?.error ?? PinValidationError.other;
        emit(SetupSecuritySelectPinFailed(reason: reason));
      },
    );
  }

  Future<void> _onConfirmPinDigitEvent(PinDigitPressed event, Emitter<SetupSecurityState> emit) async {
    _confirmPin += event.digit.toString();
    if (_confirmPin.length != kPinDigits) {
      emit(SetupSecurityPinConfirmationInProgress(_confirmPin.length));
    } else {
      if (_newPin == _confirmPin) {
        emit(const SetupSecurityCreatingWallet());
        await _createAndUnlockWallet(_newPin, emit);
      } else {
        _confirmPin = '';
        emit(SetupSecurityPinConfirmationFailed(retryAllowed: _confirmAttempt < _kMaxConfirmAttempts));
        _confirmAttempt++;
      }
    }
  }

  Future<void> _createAndUnlockWallet(String pin, Emitter<SetupSecurityState> emit) async {
    final result = await createWalletUseCase.invoke(pin);
    await result.process(
      onSuccess: (_) async {
        final biometrics = await getEnrolledBiometricsUseCase.invoke();
        switch (biometrics) {
          case Biometrics.none:
            emit(const SetupSecurityCompleted());
          case Biometrics.face:
          case Biometrics.fingerprint:
          case Biometrics.some:
            emit(SetupSecurityConfigureBiometrics(biometrics: biometrics));
        }
      },
      onError: (error) async {
        emit(SetupSecurityError(error: error));
        await _resetFlow(emit);
      },
    );
  }

  Future<void> _onPinBackspacePressedEvent(PinBackspacePressed event, Emitter<SetupSecurityState> emit) async {
    final state = this.state;
    if (state is SetupSecuritySelectPinInProgress || state is SetupSecuritySelectPinFailed) {
      await _onSelectPinBackspaceEvent(event, emit);
    }
    if (state is SetupSecurityPinConfirmationInProgress || state is SetupSecurityPinConfirmationFailed) {
      await _onConfirmPinBackspaceEvent(event, emit);
    }
  }

  Future<void> _onPinClearPressedEvent(PinClearPressed event, Emitter<SetupSecurityState> emit) async {
    final state = this.state;
    if (state is SetupSecuritySelectPinInProgress || state is SetupSecuritySelectPinFailed) {
      _newPin = '';
      emit(const SetupSecuritySelectPinInProgress(0, afterBackspacePressed: true));
    }
    if (state is SetupSecurityPinConfirmationInProgress || state is SetupSecurityPinConfirmationFailed) {
      _confirmPin = '';
      emit(const SetupSecurityPinConfirmationInProgress(0, afterBackspacePressed: true));
    }
  }

  Future<void> _onSelectPinBackspaceEvent(PinBackspacePressed event, Emitter<SetupSecurityState> emit) async {
    _newPin = _newPin.removeLastChar;
    emit(SetupSecuritySelectPinInProgress(_newPin.length, afterBackspacePressed: true));
  }

  Future<void> _onConfirmPinBackspaceEvent(PinBackspacePressed event, Emitter<SetupSecurityState> emit) async {
    _confirmPin = _confirmPin.removeLastChar;
    emit(SetupSecurityPinConfirmationInProgress(_confirmPin.length, afterBackspacePressed: true));
  }

  Future<void> _onRetryPressed(SetupSecurityRetryPressed event, Emitter<SetupSecurityState> emit) => _resetFlow(emit);

  Future<void> _onEnableBiometricsPressed(EnableBiometricsPressed event, Emitter<SetupSecurityState> emit) async {
    final currentState = state;
    assert(currentState is SetupSecurityConfigureBiometrics, 'Can only enable biometrics from the configuration state');
    final biometrics = tryCast<SetupSecurityConfigureBiometrics>(currentState)?.biometrics ?? Biometrics.some;

    final authResult = await requestBiometricsUseCase.invoke();
    await authResult.process(
      onSuccess: (result) async {
        switch (result) {
          case BiometricAuthenticationResult.success:
            await _enableBiometrics(biometrics, emit);
          case BiometricAuthenticationResult.setupRequired:
            emit(SetupSecurityBiometricsSetupRequired(biometrics: biometrics));
            emit(SetupSecurityConfigureBiometrics(biometrics: biometrics));
          case BiometricAuthenticationResult.lockedOut:
            emit(SetupSecurityBiometricsLockedOut(biometrics: biometrics));
            emit(SetupSecurityConfigureBiometrics(biometrics: biometrics));
        }
      },
      onError: (error) => Fimber.e('Failed to authenticate with biometrics', ex: error),
    );
  }

  Future<void> _enableBiometrics(Biometrics biometrics, Emitter<SetupSecurityState> emit) async {
    final result = await setBiometricsUseCase.invoke(enable: true);
    await result.process(
      onSuccess: (_) => emit(SetupSecurityCompleted(enabledBiometrics: biometrics)),
      onError: (error) => Fimber.e('Failed to enable biometrics', ex: error),
    );
  }

  Future<void> _onSkipBiometricsPressed(SkipBiometricsPressed event, Emitter<SetupSecurityState> emit) async {
    assert(state is SetupSecurityConfigureBiometrics, 'Can only skip from the configuration state');
    emit(const SetupSecurityCompleted());
  }

  Future<void> _resetFlow(Emitter<SetupSecurityState> emit) async {
    _newPin = '';
    _confirmPin = '';
    _confirmAttempt = 0;
    emit(const SetupSecuritySelectPinInProgress(0, afterBackPressed: true));
  }
}
