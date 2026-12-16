import 'dart:async';

import 'package:equatable/equatable.dart';
import 'package:fimber/fimber.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../../environment.dart';
import '../../../domain/model/attribute/attribute.dart';
import '../../../domain/model/bloc/error_state.dart';
import '../../../domain/model/card/wallet_card.dart';
import '../../../domain/model/disclosure/disclose_card_request.dart';
import '../../../domain/model/disclosure/disclosure_session_type.dart';
import '../../../domain/model/flow_progress.dart';
import '../../../domain/model/issuance/start_issuance_result.dart';
import '../../../domain/model/organization.dart';
import '../../../domain/model/result/application_error.dart';
import '../../../domain/usecase/issuance/commit_issued_cards_usecase.dart';
import '../../../domain/usecase/issuance/continue_issuance_usecase.dart';
import '../../../domain/usecase/issuance/start_issuance_usecase.dart';
import '../../../domain/usecase/session/cancel_session_usecase.dart';
import '../../../util/cast_util.dart';
import '../../../util/extension/list_extension.dart';
import '../argument/issuance_screen_argument.dart';

part 'issuance_event.dart';
part 'issuance_state.dart';

class IssuanceBloc extends Bloc<IssuanceEvent, IssuanceState> {
  final StartIssuanceUseCase _startIssuanceUseCase;
  final ContinueIssuanceUseCase _continueIssuanceUseCase;
  final CancelSessionUseCase _cancelSessionUseCase;
  final CommitIssuedCardsUseCase _commitIssuedCardsUseCase;

  StartIssuanceResult? _startIssuanceResult;

  /// The issuer, set when the user is asked to confirm it.
  Organization? _issuer;

  Organization? get relyingParty => _startIssuanceResult?.relyingParty ?? _issuer;

  bool get isCrossDeviceFlow {
    assert(_startIssuanceResult != null, '_startIssuanceResult should be set to correctly fetch isCrossDeviceFlow');
    return _startIssuanceResult?.sessionType == DisclosureSessionType.crossDevice;
  }

  /// A cached version of the user's card selection, used when navigating back and forth from the selection page.
  List<DiscloseCardRequest>? _cardRequestsSelectionCache;

  IssuanceBloc(
    this._startIssuanceUseCase,
    this._continueIssuanceUseCase,
    this._cancelSessionUseCase,
    this._commitIssuedCardsUseCase,
  ) : super(const IssuanceInitial()) {
    on<IssuanceSessionStarted>(_onSessionStarted);
    on<IssuanceBackPressed>(_onIssuanceBackPressed);
    on<IssuanceOrganizationApproved>(_onIssuanceOrganizationApproved);
    on<IssuanceIssuerApproved>(_onIssuanceIssuerApproved);
    on<IssuanceShareRequestedAttributesDeclined>(_onIssuanceShareRequestedAttributesDeclined);
    on<IssuancePinForDisclosureConfirmed>(_onPinConfirmedForDisclosure);
    on<IssuancePinToRetrieveCardsConfirmed>(_onPinConfirmedToRetrieveCards);
    on<IssuanceRetrievedCardsApproved>(_onRetrievedCardsApproved);
    on<IssuanceConfirmPinFailed>(_onIssuanceConfirmPinFailed);
    on<IssuanceStopRequested>(_onIssuanceStopRequested);
    on<IssuanceAlternativeCardSelected>(_onAlternativeCardSelected);
    on<IssuanceSessionContinued>(_onSessionContinued);
  }

  Future<void> _onSessionStarted(IssuanceSessionStarted event, Emitter<IssuanceState> emit) async {
    // Cancel any potential ongoing (disclosure based) issuance session, needed for when the user taps an issuance
    // deeplink during an active issuance (or disclosure) session (e.g. by switching back to the browser).
    await _cancelSessionUseCase.invoke();
    final startResult = await _startIssuanceUseCase.invoke(
      event.issuanceUri,
      isQrCode: event.isQrCode,
      type: event.type,
    );

    /// Handle [error]/[ready to disclose]/[missing attributes] cases.
    await startResult.process(
      onError: (error) => _handleApplicationError(error, emit),
      onSuccess: (result) {
        _startIssuanceResult = result;
        switch (result) {
          case StartIssuanceReadyToDisclose():
            emit(
              IssuanceCheckOrganization(
                organization: result.relyingParty,
                cardRequests: result.cardRequests,
                purpose: result.requestPurpose,
              ),
            );
          case StartIssuanceMissingAttributes():
            emit(
              IssuanceMissingAttributes(
                organization: result.relyingParty,
                missingAttributes: result.missingAttributes,
              ),
            );
          case StartIssuanceAuthorizationRequired(:final authUrl):
            emit(IssuanceAuthenticateWithIssuer(authUrl: authUrl));
          case StartIssuanceAuthorized(:final issuer):
            _emitConfirmIssuer(issuer, emit);
        }
      },
    );
  }

  void _onAlternativeCardSelected(IssuanceAlternativeCardSelected event, Emitter<IssuanceState> emit) {
    final state = this.state;
    assert(state is IssuanceCheckOrganization, 'BloC in invalid state for card manipulation');
    if (state is IssuanceCheckOrganization) {
      final updatedState = state.updateWith(event.updatedCardRequest);
      // We store a copy of the altered user selection, so that the selection is kept when navigating away from this state.
      _cardRequestsSelectionCache = updatedState.cardRequests;
      emit(updatedState);
    }
  }

  Future<void> _onIssuanceBackPressed(IssuanceBackPressed event, Emitter<IssuanceState> emit) async {
    final state = this.state;
    final startIssuanceResult = _startIssuanceResult;

    // Shortcut back behaviour, as [_startIssuanceResult] is not necessarily set
    // in the credential-offer flow (i.e. IssuanceSessionContinued)
    if (state is IssuanceProvidePinToRetrieveCards) {
      emit(IssuanceConfirmIssuer(organization: state.organization, afterBackPressed: true));
      return;
    }

    // Unknown state, nothing to navigate back to.
    if (startIssuanceResult == null) return;

    switch (state) {
      case IssuanceProvidePinForDisclosure() when startIssuanceResult is StartIssuanceReadyToDisclose:
        emit(
          IssuanceCheckOrganization(
            organization: startIssuanceResult.relyingParty,
            cardRequests: _cardRequestsSelectionCache ?? startIssuanceResult.cardRequests,
            purpose: startIssuanceResult.requestPurpose,
            afterBackPressed: true,
          ),
        );
      default:
        assert(!state.canGoBack, 'State indicates user can navigate back, but state not updated');
        Fimber.w('State ${state.runtimeType} does not support back navigation');
    }
  }

  Future<void> _onIssuanceOrganizationApproved(IssuanceOrganizationApproved event, Emitter<IssuanceState> emit) async {
    final state = this.state;
    if (state is! IssuanceCheckOrganization) throw UnsupportedError('Incorrect state to ${state.runtimeType}');
    final result = _startIssuanceResult;
    if (result == null) throw UnsupportedError('Bloc in incorrect state (no data loaded)');
    switch (result) {
      case StartIssuanceReadyToDisclose():
        emit(IssuanceProvidePinForDisclosure(selectedIndices: result.cardRequests.selectedIndices));
      case StartIssuanceMissingAttributes():
        emit(
          IssuanceMissingAttributes(
            organization: _startIssuanceResult!.relyingParty!,
            missingAttributes: result.missingAttributes,
          ),
        );
      case StartIssuanceAuthorizationRequired():
      case StartIssuanceAuthorized():
        final error = UnsupportedError(
          'Can not navigate with ${result.runtimeType} result from ${state.runtimeType} state',
        );
        await _handleApplicationError(GenericError('Unexpected flow', sourceError: error), emit);
    }
  }

  void _onIssuanceIssuerApproved(IssuanceIssuerApproved event, Emitter<IssuanceState> emit) {
    final state = this.state;
    if (state is! IssuanceConfirmIssuer) throw UnsupportedError('Incorrect state to ${state.runtimeType}');
    // There are no cards to show yet, they are retrieved after entering the PIN and reviewed afterwards.
    emit(IssuanceProvidePinToRetrieveCards(organization: state.organization));
  }

  void _emitConfirmIssuer(Organization organization, Emitter<IssuanceState> emit) {
    _issuer = organization;
    emit(IssuanceConfirmIssuer(organization: organization));
  }

  Future<void> _onIssuanceShareRequestedAttributesDeclined(
    IssuanceShareRequestedAttributesDeclined event,
    Emitter<IssuanceState> emit,
  ) async => _stopIssuance(emit);

  Future<void> _onPinConfirmedForDisclosure(
    IssuancePinForDisclosureConfirmed event,
    Emitter<IssuanceState> emit,
  ) async {
    emit(IssuanceLoadInProgress(state.stepperProgress));
    await Future.delayed(Duration(seconds: Environment.mockRepositories ? 2 : 0));

    if (event.cards.isEmpty) {
      final relyingParty = _startIssuanceResult?.relyingParty;
      assert(relyingParty != null, 'Relying party should be available after disclosing successfully');
      emit(IssuanceNoCardsRetrieved(organization: relyingParty!));
    } else {
      emit(IssuanceReviewRetrievedCards(cards: event.cards));
    }
  }

  Future<void> _onPinConfirmedToRetrieveCards(
    IssuancePinToRetrieveCardsConfirmed event,
    Emitter<IssuanceState> emit,
  ) async {
    final state = tryCast<IssuanceProvidePinToRetrieveCards>(this.state);
    if (state == null) throw StateError('Bloc in invalid state: ${this.state.runtimeType}');

    emit(IssuanceLoadInProgress(state.stepperProgress));
    await Future.delayed(Duration(seconds: Environment.mockRepositories ? 2 : 0));

    if (event.cards.isEmpty) {
      emit(IssuanceNoCardsRetrieved(organization: state.organization));
    } else {
      emit(IssuanceReviewRetrievedCards(cards: event.cards));
    }
  }

  Future<void> _onRetrievedCardsApproved(IssuanceRetrievedCardsApproved event, Emitter<IssuanceState> emit) async {
    final state = tryCast<IssuanceReviewRetrievedCards>(this.state);
    if (state == null) throw StateError('Bloc in invalid state: ${this.state.runtimeType}');

    emit(IssuanceLoadInProgress(state.stepperProgress));
    final result = await _commitIssuedCardsUseCase.invoke();
    await result.process(
      onSuccess: (_) => emit(IssuanceCompleted(addedCards: state.cards)),
      onError: (error) => _handleApplicationError(error, emit),
    );
  }

  Future<void> _onIssuanceStopRequested(IssuanceStopRequested event, Emitter<IssuanceState> emit) async =>
      _stopIssuance(emit);

  Future<void> _stopIssuance(Emitter<IssuanceState> emit) async {
    final cancelResult = await _cancelSessionUseCase.invoke();
    await cancelResult.process(
      onSuccess: (returnUrl) => emit(IssuanceStopped(returnUrl: returnUrl)),
      onError: (error) => _handleApplicationError(error, emit),
    );
  }

  Future<void> _onIssuanceConfirmPinFailed(IssuanceConfirmPinFailed event, Emitter<IssuanceState> emit) =>
      _handleApplicationError(event.error, emit);

  Future<void> _handleApplicationError(ApplicationError error, Emitter<IssuanceState> emit) async {
    emit(IssuanceLoadInProgress(state.stepperProgress));
    switch (error) {
      case SessionError(state: SessionState.expired):
        _handleSessionExpiredError(emit, error);
      case ExternalScannerError():
        emit(IssuanceExternalScannerError(error: error));
      default:
        // Call cancelSession to avoid stale session and to try and provide more context (e.g. returnUrl).
        final cancelResult = await _cancelSessionUseCase.invoke();
        final String? returnUrl = tryCast<GenericError>(error)?.redirectUrl ?? cancelResult.value;
        emit(IssuanceError(error: error, returnUrl: returnUrl));
    }
  }

  void _handleSessionExpiredError(Emitter<IssuanceState> emit, SessionError error) {
    assert(error.state == SessionState.expired, 'Unexpected error state');
    final isCrossDevice = _startIssuanceResult?.sessionType == DisclosureSessionType.crossDevice;
    emit(
      IssuanceSessionExpired(
        error: error,
        canRetry: error.canRetry,
        isCrossDevice: isCrossDevice,
        returnUrl: error.returnUrl,
      ),
    );
  }

  Future<void> _onSessionContinued(IssuanceSessionContinued event, Emitter<IssuanceState> emit) async {
    final result = await _continueIssuanceUseCase.invoke(event.authorizationUri);
    await result.process(
      onSuccess: (issuer) => _emitConfirmIssuer(issuer, emit),
      onError: (error) => _handleApplicationError(error, emit),
    );
  }

  @override
  Future<void> close() async {
    _startIssuanceResult = null;
    _issuer = null;
    _cardRequestsSelectionCache = null;
    // If state == IssuanceAuthenticateWithIssuer this is the old (about to be replaced) IssuanceBloc.
    if (state is! IssuanceAuthenticateWithIssuer) await _cancelSessionUseCase.invoke();
    await super.close();
  }
}
