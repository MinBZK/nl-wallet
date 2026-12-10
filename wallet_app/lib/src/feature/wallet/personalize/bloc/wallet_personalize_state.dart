part of 'wallet_personalize_bloc.dart';

// The last steps of the onboarding are: DigiD (-5), DigiD verified (-4), provide the PIN to retrieve the PID (-3), review
// the retrieved PID (-2), provide the PIN to add it to the wallet (-1) and success (0). See also [OnboardingHelper].
sealed class WalletPersonalizeState extends Equatable {
  FlowProgress? get stepperProgress => null;

  bool get canGoBack => false;

  bool get didGoBack => false;

  const WalletPersonalizeState();

  @override
  List<Object?> get props => [stepperProgress, didGoBack, canGoBack];
}

class WalletPersonalizeInitial extends WalletPersonalizeState {
  @override
  final bool didGoBack;

  const WalletPersonalizeInitial({this.didGoBack = false});

  @override
  FlowProgress get stepperProgress =>
      FlowProgress(currentStep: OnboardingHelper.totalSteps - 5, totalSteps: OnboardingHelper.totalSteps);
}

class WalletPersonalizeLoadingIssuanceUrl extends WalletPersonalizeState {
  const WalletPersonalizeLoadingIssuanceUrl();
}

class WalletPersonalizeConnectDigid extends WalletPersonalizeState {
  final String authUrl;

  const WalletPersonalizeConnectDigid(this.authUrl);

  @override
  List<Object?> get props => [...super.props, authUrl];
}

class WalletPersonalizeAuthenticating extends WalletPersonalizeState {
  const WalletPersonalizeAuthenticating();
}

/// Shown when the user successfully authenticates with DigiD.
class WalletPersonalizeDigidVerified extends WalletPersonalizeState {
  @override
  final bool didGoBack;

  const WalletPersonalizeDigidVerified({this.didGoBack = false});

  @override
  FlowProgress get stepperProgress =>
      FlowProgress(currentStep: OnboardingHelper.totalSteps - 4, totalSteps: OnboardingHelper.totalSteps);
}

/// Asks for the PIN to retrieve the PID.
class WalletPersonalizeConfirmPinToRetrieve extends WalletPersonalizeState {
  const WalletPersonalizeConfirmPinToRetrieve();

  @override
  FlowProgress get stepperProgress =>
      FlowProgress(currentStep: OnboardingHelper.totalSteps - 3, totalSteps: OnboardingHelper.totalSteps);

  @override
  bool get canGoBack => true;
}

/// Shows the attributes of the retrieved PID. The PID is only added to the wallet after the user accepts it and
/// confirms with their PIN again.
class WalletPersonalizeCheckData extends WalletPersonalizeState {
  final List<Attribute> availableAttributes;
  @override
  final bool didGoBack;

  const WalletPersonalizeCheckData({required this.availableAttributes, this.didGoBack = false});

  @override
  FlowProgress get stepperProgress =>
      FlowProgress(currentStep: OnboardingHelper.totalSteps - 2, totalSteps: OnboardingHelper.totalSteps);

  @override
  List<Object?> get props => [availableAttributes, ...super.props];
}

/// Asks for the PIN to add the retrieved PID to the wallet.
class WalletPersonalizeConfirmPin extends WalletPersonalizeState {
  /// Used to return to [WalletPersonalizeCheckData] when user presses back
  final List<Attribute> attributes;

  const WalletPersonalizeConfirmPin(this.attributes);

  @override
  FlowProgress get stepperProgress =>
      FlowProgress(currentStep: OnboardingHelper.totalSteps - 1, totalSteps: OnboardingHelper.totalSteps);

  @override
  bool get canGoBack => true;

  @override
  List<Object?> get props => [attributes, ...super.props];
}

class WalletPersonalizeSuccess extends WalletPersonalizeState {
  final List<WalletCard> addedCards;
  final bool userCanTransfer;

  const WalletPersonalizeSuccess({required this.addedCards, required this.userCanTransfer});

  @override
  FlowProgress get stepperProgress =>
      FlowProgress(currentStep: OnboardingHelper.totalSteps, totalSteps: OnboardingHelper.totalSteps);

  @override
  List<Object?> get props => [addedCards, userCanTransfer, ...super.props];
}

class WalletPersonalizeDigidCancelled extends WalletPersonalizeState {
  const WalletPersonalizeDigidCancelled();
}

class WalletPersonalizeLoadInProgress extends WalletPersonalizeState {
  @override
  final FlowProgress? stepperProgress;

  const WalletPersonalizeLoadInProgress(this.stepperProgress);
}

class WalletPersonalizeAddingCards extends WalletPersonalizeState {
  @override
  final FlowProgress? stepperProgress;

  const WalletPersonalizeAddingCards(this.stepperProgress);
}

class WalletPersonalizeError extends WalletPersonalizeState implements ErrorState {
  @override
  final ApplicationError error;

  const WalletPersonalizeError({required this.error});

  @override
  List<Object?> get props => [error, ...super.props];
}

/// Specific for errors during digid stage (non standard error ui)
class WalletPersonalizeDigidFailure extends WalletPersonalizeState implements ErrorState {
  @override
  final ApplicationError error;

  const WalletPersonalizeDigidFailure({required this.error});

  @override
  List<Object?> get props => [error, ...super.props];
}
