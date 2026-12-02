part of 'renew_pid_bloc.dart';

abstract class RenewPidEvent extends Equatable {
  const RenewPidEvent();

  @override
  List<Object?> get props => [];
}

class RenewPidLoginWithDigidClicked extends RenewPidEvent {
  const RenewPidLoginWithDigidClicked();
}

class RenewPidContinuePidRenewal extends RenewPidEvent {
  final String authUrl;

  const RenewPidContinuePidRenewal(this.authUrl);

  @override
  List<Object?> get props => [authUrl];
}

/// The user wants to continue from [RenewPidDigidVerified] to entering their PIN.
class RenewPidContinueToPinPressed extends RenewPidEvent {
  const RenewPidContinueToPinPressed();
}

/// Notifies whether the PID is currently being retrieved with the entered PIN.
class RenewPidRetrievalStatusChanged extends RenewPidEvent {
  final bool isRetrieving;

  const RenewPidRetrievalStatusChanged({required this.isRetrieving});

  @override
  List<Object?> get props => [isRetrieving];
}

/// The PID was retrieved after entering the PIN.
class RenewPidPidRetrieved extends RenewPidEvent {
  final List<Attribute> attributes;

  const RenewPidPidRetrieved(this.attributes);

  @override
  List<Object?> get props => [attributes];
}

class RenewPidAttributesRejected extends RenewPidEvent {
  const RenewPidAttributesRejected();
}

class RenewPidAttributesConfirmed extends RenewPidEvent {
  final List<Attribute> attributes;

  const RenewPidAttributesConfirmed(this.attributes);

  @override
  List<Object?> get props => [attributes];
}

class RenewPidPinConfirmed extends RenewPidEvent {}

class RenewPidPinConfirmationFailed extends RenewPidEvent {
  final ApplicationError error;

  const RenewPidPinConfirmationFailed({required this.error});

  @override
  List<Object?> get props => [error];
}

class RenewPidLaunchDigidUrlFailed extends RenewPidEvent {
  final ApplicationError error;

  const RenewPidLaunchDigidUrlFailed({required this.error});

  @override
  List<Object?> get props => [error];
}

class RenewPidLoginWithDigidFailed extends RenewPidEvent {
  final ApplicationError error;

  final bool cancelledByUser;

  const RenewPidLoginWithDigidFailed({required this.error, this.cancelledByUser = false});

  @override
  List<Object?> get props => [error, cancelledByUser];
}

class RenewPidRetryPressed extends RenewPidEvent {
  const RenewPidRetryPressed();
}

class RenewPidStopPressed extends RenewPidEvent {
  const RenewPidStopPressed();
}

class RenewPidBackPressed extends RenewPidEvent {
  const RenewPidBackPressed();
}
