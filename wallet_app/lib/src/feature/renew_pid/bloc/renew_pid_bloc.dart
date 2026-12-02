import 'dart:async';

import 'package:equatable/equatable.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../domain/model/attribute/attribute.dart';
import '../../../domain/model/bloc/error_state.dart';
import '../../../domain/model/card/wallet_card.dart';
import '../../../domain/model/flow_progress.dart';
import '../../../domain/model/result/application_error.dart';
import '../../../domain/usecase/card/get_pid_cards_usecase.dart';
import '../../../domain/usecase/pid/continue_pid_issuance_usecase.dart';
import '../../../domain/usecase/pid/get_pid_renewal_url_usecase.dart';
import '../../../domain/usecase/session/cancel_session_usecase.dart';
import '../../../wallet_core/error/core_error.dart';

part 'renew_pid_event.dart';
part 'renew_pid_state.dart';

class RenewPidBloc extends Bloc<RenewPidEvent, RenewPidState> {
  final GetPidRenewalUrlUseCase _getPidRenewalUrlUseCase;
  final ContinuePidIssuanceUseCase _continuePidIssuanceUseCase;
  final CancelSessionUseCase _cancelSessionUseCase;
  final GetPidCardsUseCase _getPidCardsUseCase;

  RenewPidBloc(
    this._getPidRenewalUrlUseCase,
    this._continuePidIssuanceUseCase,
    this._cancelSessionUseCase,
    this._getPidCardsUseCase, {
    required bool continueFromDigiD,
  }) : super(continueFromDigiD ? const RenewPidVerifyingDigidAuthentication() : const RenewPidInitial()) {
    on<RenewPidLoginWithDigidClicked>(_onDigidLoginClicked);
    on<RenewPidLoginWithDigidFailed>(_onDigidLoginFailed);
    on<RenewPidContinuePidRenewal>(_onContinuePidRenewal);
    on<RenewPidContinueToPinPressed>(_onContinueToPinPressed);
    on<RenewPidRetrievalStatusChanged>(_onRetrievalStatusChanged);
    on<RenewPidPidRetrieved>(_onPidRetrieved);
    on<RenewPidAttributesConfirmed>(_onAttributesConfirmed);
    on<RenewPidAttributesRejected>(_onAttributesRejected);
    on<RenewPidPinConfirmed>(_onPinConfirmed);
    on<RenewPidPinConfirmationFailed>(_onPinConfirmationFailed);
    on<RenewPidBackPressed>(_onBackPressed);
    on<RenewPidRetryPressed>(_onRetryPressed);
    on<RenewPidStopPressed>(_onStopPressed);
  }

  FutureOr<void> _onDigidLoginClicked(RenewPidLoginWithDigidClicked event, Emitter<RenewPidState> emit) async {
    emit(const RenewPidLoadingDigidUrl());
    await _cancelSessionUseCase.invoke(); // Cancel any potential stale session
    final result = await _getPidRenewalUrlUseCase.invoke();
    await result.process(
      onSuccess: (url) => emit(RenewPidAwaitingDigidAuthentication(url)),
      onError: (error) => _handleApplicationError(error, emit),
    );
  }

  FutureOr<void> _onContinuePidRenewal(RenewPidContinuePidRenewal event, Emitter<RenewPidState> emit) async {
    emit(const RenewPidVerifyingDigidAuthentication());
    final result = await _continuePidIssuanceUseCase.invoke(event.authUrl);
    await result.process(
      // There is nothing to check yet, the PID is retrieved after entering the PIN.
      onSuccess: (_) => emit(const RenewPidDigidVerified()),
      onError: (error) => _handleApplicationError(error, emit),
    );
  }

  Future<void> _handleApplicationError(ApplicationError error, Emitter<RenewPidState> emit) async {
    unawaited(_cancelSessionUseCase.invoke()); // Attempt to cancel the session, then render the specific error
    switch (error) {
      case WrongIdentityError():
        emit(const RenewPidDigidMismatch());
      case DeniedPidIssuanceError():
        emit(const RenewPidDigidLoginCancelled());
      case RedirectUriError():
        if ([RedirectError.accessDenied, RedirectError.loginRequired].contains(error.redirectError)) {
          emit(const RenewPidDigidLoginCancelled());
        } else {
          emit(RenewPidError(error: error));
        }
      default:
        emit(RenewPidError(error: error));
    }
  }

  void _onContinueToPinPressed(RenewPidContinueToPinPressed event, Emitter<RenewPidState> emit) {
    if (state is! RenewPidDigidVerified) return;
    emit(const RenewPidConfirmPinToRetrieve());
  }

  void _onRetrievalStatusChanged(RenewPidRetrievalStatusChanged event, Emitter<RenewPidState> emit) {
    if (state is! RenewPidConfirmPinToRetrieve) return;
    emit(RenewPidConfirmPinToRetrieve(isRetrieving: event.isRetrieving));
  }

  FutureOr<void> _onPidRetrieved(RenewPidPidRetrieved event, Emitter<RenewPidState> emit) {
    emit(RenewPidCheckData(availableAttributes: event.attributes));
  }

  FutureOr<void> _onAttributesConfirmed(RenewPidAttributesConfirmed event, Emitter<RenewPidState> emit) {
    emit(RenewPidConfirmPin(event.attributes));
  }

  FutureOr<void> _onAttributesRejected(RenewPidAttributesRejected event, Emitter<RenewPidState> emit) async {
    final cancelResult = await _cancelSessionUseCase.invoke();
    await cancelResult.process(
      onSuccess: (_) => emit(const RenewPidInitial(didGoBack: true)),
      onError: (error) => _handleApplicationError(error, emit),
    );
  }

  FutureOr<void> _onPinConfirmed(RenewPidPinConfirmed event, Emitter<RenewPidState> emit) async {
    emit(const RenewPidUpdatingCards());
    final result = await _getPidCardsUseCase.invoke();
    await result.process(
      onSuccess: (cards) => emit(RenewPidSuccess(cards)),
      onError: (error) => _handleApplicationError(error, emit),
    );
  }

  FutureOr<void> _onPinConfirmationFailed(RenewPidPinConfirmationFailed event, Emitter<RenewPidState> emit) async {
    await _handleApplicationError(event.error, emit);
  }

  FutureOr<void> _onBackPressed(RenewPidBackPressed event, Emitter<RenewPidState> emit) async {
    final state = this.state;
    if (!state.canGoBack) return;
    if (state is RenewPidConfirmPinToRetrieve) emit(const RenewPidDigidVerified(didGoBack: true));
    if (state is RenewPidConfirmPin) emit(RenewPidCheckData(availableAttributes: state.attributes, didGoBack: true));
  }

  FutureOr<void> _onDigidLoginFailed(RenewPidLoginWithDigidFailed event, Emitter<RenewPidState> emit) async {
    if (event.cancelledByUser) {
      final cancelResult = await _cancelSessionUseCase.invoke();
      await cancelResult.process(
        onSuccess: (_) => emit(const RenewPidDigidLoginCancelled()),
        onError: (error) => _handleApplicationError(error, emit),
      );
    } else {
      await _handleApplicationError(event.error, emit);
    }
  }

  FutureOr<void> _onRetryPressed(RenewPidRetryPressed event, Emitter<RenewPidState> emit) async =>
      add(const RenewPidLoginWithDigidClicked());

  FutureOr<void> _onStopPressed(RenewPidStopPressed event, Emitter<RenewPidState> emit) async {
    unawaited(_cancelSessionUseCase.invoke());
    emit(const RenewPidStopped());
  }
}
