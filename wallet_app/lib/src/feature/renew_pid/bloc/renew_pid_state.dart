part of 'renew_pid_bloc.dart';

// The steps are: DigiD (1), provide the PIN to retrieve the PID (2), review the retrieved PID (3), provide the PIN to
// add it to the wallet (4) and success (5).
const kRenewPidSteps = 5;

sealed class RenewPidState extends Equatable {
  FlowProgress? get stepperProgress => null;

  bool get canGoBack => false;

  bool get didGoBack => false;

  const RenewPidState();

  @override
  List<Object?> get props => [stepperProgress, didGoBack, canGoBack];
}

class RenewPidInitial extends RenewPidState {
  @override
  final bool didGoBack;

  const RenewPidInitial({this.didGoBack = false});

  @override
  FlowProgress get stepperProgress => const FlowProgress(currentStep: 1, totalSteps: kRenewPidSteps);
}

class RenewPidLoadingDigidUrl extends RenewPidState {
  const RenewPidLoadingDigidUrl();

  @override
  FlowProgress get stepperProgress => const FlowProgress(currentStep: 1, totalSteps: kRenewPidSteps);
}

class RenewPidAwaitingDigidAuthentication extends RenewPidState {
  final String authUrl;

  const RenewPidAwaitingDigidAuthentication(this.authUrl);

  @override
  FlowProgress get stepperProgress => const FlowProgress(currentStep: 1, totalSteps: kRenewPidSteps);

  @override
  List<Object?> get props => [...super.props, authUrl];
}

class RenewPidVerifyingDigidAuthentication extends RenewPidState {
  const RenewPidVerifyingDigidAuthentication();

  @override
  FlowProgress get stepperProgress => const FlowProgress(currentStep: 1, totalSteps: kRenewPidSteps);
}

class RenewPidDigidMismatch extends RenewPidState {
  const RenewPidDigidMismatch();
}

class RenewPidStopped extends RenewPidState {
  const RenewPidStopped();
}

/// Shown when the user successfully authenticates with DigiD.
class RenewPidDigidVerified extends RenewPidState {
  const RenewPidDigidVerified({this.didGoBack = false});

  @override
  final bool didGoBack;

  @override
  FlowProgress get stepperProgress => const FlowProgress(currentStep: 2, totalSteps: kRenewPidSteps);
}

/// Asks for the PIN to retrieve the PID.
class RenewPidConfirmPinToRetrieve extends RenewPidState {
  /// True while the PID is being retrieved. Navigating back is disabled to make sure the result is not lost.
  final bool isRetrieving;

  const RenewPidConfirmPinToRetrieve({this.isRetrieving = false});

  @override
  FlowProgress get stepperProgress => const FlowProgress(currentStep: 2, totalSteps: kRenewPidSteps);

  @override
  bool get canGoBack => !isRetrieving;

  @override
  List<Object?> get props => [isRetrieving, ...super.props];
}

/// Shows the attributes of the retrieved PID. The PID is only added to the wallet after the user accepts it and
/// confirms with their PIN again.
class RenewPidCheckData extends RenewPidState {
  final List<Attribute> availableAttributes;
  @override
  final bool didGoBack;

  const RenewPidCheckData({required this.availableAttributes, this.didGoBack = false});

  @override
  FlowProgress get stepperProgress => const FlowProgress(currentStep: 3, totalSteps: kRenewPidSteps);

  @override
  List<Object?> get props => [availableAttributes, ...super.props];
}

/// Asks for the PIN to add the retrieved PID to the wallet.
class RenewPidConfirmPin extends RenewPidState {
  /// Used to return to [RenewPidCheckData] when user presses back
  final List<Attribute> attributes;

  const RenewPidConfirmPin(this.attributes);

  @override
  FlowProgress get stepperProgress => const FlowProgress(currentStep: 4, totalSteps: kRenewPidSteps);

  @override
  bool get canGoBack => true;

  @override
  List<Object?> get props => [attributes, ...super.props];
}

class RenewPidUpdatingCards extends RenewPidState {
  @override
  FlowProgress get stepperProgress => const FlowProgress(currentStep: 4, totalSteps: kRenewPidSteps);

  const RenewPidUpdatingCards();
}

class RenewPidSuccess extends RenewPidState {
  final List<WalletCard> addedCards;

  const RenewPidSuccess(this.addedCards);

  @override
  FlowProgress get stepperProgress => const FlowProgress(currentStep: kRenewPidSteps, totalSteps: kRenewPidSteps);

  @override
  List<Object?> get props => [addedCards, ...super.props];
}

class RenewPidDigidLoginCancelled extends RenewPidState {
  const RenewPidDigidLoginCancelled();
}

class RenewPidError extends RenewPidState implements ErrorState {
  @override
  final ApplicationError error;

  const RenewPidError({required this.error});

  @override
  List<Object?> get props => [error, ...super.props];
}
