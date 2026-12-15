import 'dart:async';

import 'package:equatable/equatable.dart';
import 'package:fimber/fimber.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../../data/repository/pid/pid_repository.dart';
import '../../../../domain/model/attribute/attribute.dart';
import '../../../../domain/model/bloc/error_state.dart';
import '../../../../domain/model/card/wallet_card.dart';
import '../../../../domain/model/flow_progress.dart';
import '../../../../domain/model/result/application_error.dart';
import '../../../../domain/usecase/card/get_wallet_cards_usecase.dart';
import '../../../../domain/usecase/demo/is_demo_transfer_enabled_usecase.dart';
import '../../../../domain/usecase/pid/continue_pid_issuance_usecase.dart';
import '../../../../domain/usecase/pid/get_pid_issuance_url_usecase.dart';
import '../../../../domain/usecase/session/cancel_session_usecase.dart';
import '../../../../domain/usecase/transfer/skip_wallet_transfer_usecase.dart';
import '../../../../domain/usecase/wallet/is_wallet_initialized_with_pid_usecase.dart';
import '../../../../util/helper/onboarding_helper.dart';
import '../../../../wallet_core/error/core_error.dart';

part 'wallet_personalize_event.dart';
part 'wallet_personalize_state.dart';

class WalletPersonalizeBloc extends Bloc<WalletPersonalizeEvent, WalletPersonalizeState> {
  final GetWalletCardsUseCase getWalletCardsUseCase;
  final GetPidIssuanceUrlUseCase getPidIssuanceUrlUseCase;
  final CancelSessionUseCase cancelSessionUseCase;
  final ContinuePidIssuanceUseCase continuePidIssuanceUseCase;
  final IsWalletInitializedWithPidUseCase isWalletInitializedWithPidUseCase;
  final SkipWalletTransferUseCase skipWalletTransferUseCase;
  final IsDemoTransferEnabledUseCase isDemoTransferEnabledUseCase;

  WalletPersonalizeBloc(
    this.getWalletCardsUseCase,
    this.getPidIssuanceUrlUseCase,
    this.cancelSessionUseCase,
    this.continuePidIssuanceUseCase,
    this.isWalletInitializedWithPidUseCase,
    this.skipWalletTransferUseCase,
    this.isDemoTransferEnabledUseCase, {
    bool continueFromDigiD = false,
  }) : super(continueFromDigiD ? const WalletPersonalizeAuthenticating() : const WalletPersonalizeInitial()) {
    on<WalletPersonalizeLoginWithDigidClicked>(_onLoginWithDigidClicked);
    on<WalletPersonalizeLoginWithDigidFailed>(_onLoginWithDigidFailed);
    on<WalletPersonalizeAcceptPidFailed>(_onAcceptPidFailed);
    on<WalletPersonalizeOfferingAccepted>(_onOfferingVerified);
    on<WalletPersonalizeOfferingRejected>(_onOfferingRejected);
    on<WalletPersonalizePinConfirmed>(_onPinConfirmed);
    on<WalletPersonalizeBackPressed>(_onBackPressed);
    on<WalletPersonalizeRetryPressed>(_onRetryPressed);
    on<WalletPersonalizeUpdateState>(_onStateUpdate);
    on<WalletPersonalizeContinuePidIssuance>(_continuePidIssuance);
    on<WalletPersonalizeContinueToPinPressed>(_onContinueToPinPressed);
    on<WalletPersonalizeStopPressed>(_onStopPressed);
    on<WalletPersonalizePidRetrieved>(_onPidRetrieved);

    // PID sanity check (PVW-2742)
    isWalletInitializedWithPidUseCase.invoke().then((initialized) async {
      if (initialized) await _loadCardsAndEmitSuccessState();
    });
  }

  Future<void> _continuePidIssuance(
    WalletPersonalizeContinuePidIssuance event,
    Emitter<WalletPersonalizeState> emit,
  ) async {
    emit(const WalletPersonalizeAuthenticating());
    final continueResult = await continuePidIssuanceUseCase.invoke(event.authUrl);
    await continueResult.process(
      // There is nothing to check yet, the PID is retrieved after entering the PIN.
      onSuccess: (_) => emit(const WalletPersonalizeDigidVerified()),
      onError: (error) {
        switch (error) {
          case AuthorizationDeniedError():
            add(WalletPersonalizeLoginWithDigidFailed(cancelledByUser: true, error: error));
          case RedirectUriError():
            // Currently seeing 'accessDenied/loginRequired' when pressing cancel in the digid connector. Verify on prod. (PVW-2352)
            final cancelled = [RedirectError.accessDenied, RedirectError.loginRequired].contains(error.redirectError);
            add(WalletPersonalizeLoginWithDigidFailed(cancelledByUser: cancelled, error: error));
          case NetworkError():
          case RelyingPartyError():
            emit(WalletPersonalizeError(error: error));
          default:
            add(WalletPersonalizeLoginWithDigidFailed(error: error));
        }
      },
    );
  }

  Future<void> _onLoginWithDigidClicked(
    WalletPersonalizeLoginWithDigidClicked event,
    Emitter<WalletPersonalizeState> emit,
  ) async {
    emit(const WalletPersonalizeLoadingIssuanceUrl());
    // Fixes PVW-2171 (lock during WalletPersonalizeCheckData)
    await cancelSessionUseCase.invoke();

    final urlResult = await getPidIssuanceUrlUseCase.invoke();
    await urlResult.process(
      onSuccess: (url) => emit(WalletPersonalizeConnectDigid(url)),
      onError: (error) {
        switch (error) {
          case NetworkError():
          case RelyingPartyError():
            emit(WalletPersonalizeError(error: error));
          default:
            emit(WalletPersonalizeDigidFailure(error: error));
        }
      },
    );
  }

  void _onContinueToPinPressed(WalletPersonalizeContinueToPinPressed event, Emitter<WalletPersonalizeState> emit) {
    if (state is! WalletPersonalizeDigidVerified) return;
    emit(const WalletPersonalizeConfirmPinToRetrieve());
  }

  Future<void> _onStopPressed(WalletPersonalizeStopPressed event, Emitter<WalletPersonalizeState> emit) async {
    if (state is! WalletPersonalizeDigidVerified) return;
    emit(WalletPersonalizeLoadInProgress(state.stepperProgress));
    final result = await cancelSessionUseCase.invoke();
    await result.process(
      onSuccess: (_) => emit(const WalletPersonalizeDigidCancelled()),
      onError: (error) => emit(WalletPersonalizeError(error: error)),
    );
  }

  Future<void> _onPidRetrieved(WalletPersonalizePidRetrieved event, Emitter<WalletPersonalizeState> emit) async {
    emit(WalletPersonalizeCheckData(availableAttributes: event.attributes));
  }

  Future<void> _onLoginWithDigidFailed(
    WalletPersonalizeLoginWithDigidFailed event,
    Emitter<WalletPersonalizeState> emit,
  ) async {
    emit(WalletPersonalizeLoadInProgress(state.stepperProgress));
    await cancelSessionUseCase.invoke(); // Confirm cancellation to the server

    if (event.cancelledByUser) {
      emit(const WalletPersonalizeDigidCancelled());
    } else {
      emit(WalletPersonalizeDigidFailure(error: event.error));
    }
  }

  Future<void> _onAcceptPidFailed(WalletPersonalizeAcceptPidFailed event, Emitter<WalletPersonalizeState> emit) async {
    emit(WalletPersonalizeLoadInProgress(state.stepperProgress));
    await cancelSessionUseCase.invoke(); // Confirm cancellation to the server
    emit(WalletPersonalizeError(error: event.error));
  }

  Future<void> _onOfferingVerified(
    WalletPersonalizeOfferingAccepted event,
    Emitter<WalletPersonalizeState> emit,
  ) async {
    emit(WalletPersonalizeConfirmPin(event.attributes));
  }

  Future<void> _onOfferingRejected(
    WalletPersonalizeOfferingRejected event,
    Emitter<WalletPersonalizeState> emit,
  ) async {
    emit(WalletPersonalizeLoadInProgress(state.stepperProgress));
    final cancelResult = await cancelSessionUseCase.invoke();
    if (cancelResult.hasError) Fimber.e('Failed to explicitly reject pid', ex: cancelResult.error);
    emit(const WalletPersonalizeInitial(didGoBack: true));
  }

  Future<void> _onRetryPressed(WalletPersonalizeRetryPressed event, Emitter<WalletPersonalizeState> emit) async =>
      emit(const WalletPersonalizeInitial());

  void _onStateUpdate(WalletPersonalizeUpdateState event, Emitter<WalletPersonalizeState> emit) => emit(event.state);

  Future<void> _onBackPressed(WalletPersonalizeBackPressed event, Emitter<WalletPersonalizeState> emit) async {
    final state = this.state;
    if (state.canGoBack) {
      if (state is WalletPersonalizeConfirmPinToRetrieve) {
        emit(const WalletPersonalizeDigidVerified(didGoBack: true));
      }
      if (state is WalletPersonalizeConfirmPin) {
        emit(WalletPersonalizeCheckData(didGoBack: true, availableAttributes: state.attributes));
      }
    }
  }

  Future<void> _onPinConfirmed(WalletPersonalizePinConfirmed event, Emitter<WalletPersonalizeState> emit) async {
    final state = this.state;
    if (state is WalletPersonalizeConfirmPin) {
      emit(WalletPersonalizeAddingCards(state.stepperProgress));
      final transferAvailable = event.transferState == TransferState.available;

      // Auto skip transfer if DemoSettings & state demand it
      bool transferSkipped = false;
      if (transferAvailable && !await _isDemoTransferEnabled()) {
        transferSkipped = !(await skipWalletTransferUseCase.invoke()).hasError;
      }
      await _loadCardsAndEmitSuccessState(userCanTransfer: transferAvailable && !transferSkipped);
    } else {
      Fimber.e('Pin confirmed from unexpected screen');
      emit(WalletPersonalizeError(error: GenericError('Unexpected state', sourceError: Exception())));
    }
  }

  /// Falls back to the default (disabled) when the demo setting can't be read, so the flow can continue.
  Future<bool> _isDemoTransferEnabled() async => (await isDemoTransferEnabledUseCase.invoke()).value ?? false;

  Future<void> _loadCardsAndEmitSuccessState({bool userCanTransfer = false}) async {
    final result = await getWalletCardsUseCase.invoke();
    await result.process(
      onSuccess: (cards) {
        add(
          WalletPersonalizeUpdateState(
            WalletPersonalizeSuccess(
              addedCards: cards,
              userCanTransfer: userCanTransfer,
            ),
          ),
        );
      },
      onError: (error) {
        Fimber.e('Failed to fetch cards', ex: error);
        add(WalletPersonalizeUpdateState(WalletPersonalizeError(error: error)));
      },
    );
  }
}
