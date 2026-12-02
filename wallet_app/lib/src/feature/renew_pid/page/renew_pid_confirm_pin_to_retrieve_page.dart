import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:material_ui/material_ui.dart';

import '../../../domain/model/attribute/attribute.dart';
import '../../../domain/usecase/pid/issue_pid_for_review_usecase.dart';
import '../../../util/extension/build_context_extension.dart';
import '../../common/widget/pin_header.dart';
import '../../pin/bloc/pin_bloc.dart';
import '../../pin/pin_page.dart';

/// Asks for the PIN to retrieve the pid.
class RenewPidConfirmPinToRetrievePage extends StatelessWidget {
  final OnPinValidatedCallback<List<Attribute>> onPidRetrieved;

  /// Called with true while the pid is being retrieved, i.e. after the pin has been entered.
  final ValueChanged<bool>? onRetrievalStatusChanged;

  /// Callback for when retrieving the pid fails with an unrecoverable error.
  final OnPinErrorCallback onRetrievePidFailed;

  @visibleForTesting
  final PinBloc? bloc;

  const RenewPidConfirmPinToRetrievePage({
    required this.onPidRetrieved,
    required this.onRetrievePidFailed,
    this.onRetrievalStatusChanged,
    this.bloc,
    super.key,
  });

  @override
  Widget build(BuildContext context) {
    return BlocProvider<PinBloc>(
      create: (BuildContext context) => bloc ?? PinBloc(context.read<IssuePidForReviewUseCase>()),
      child: PinPage(
        headerBuilder: (context, attempts, isFinalRound) => PinHeader(title: context.l10n.renewPidConfirmPinPageTitle),
        onStateChanged: (context, state) {
          // On success the pid has been retrieved but not been processed yet, so it's still considered to be retrieving.
          onRetrievalStatusChanged?.call(state is PinValidateInProgress || state is PinValidateSuccess);
          return false;
        },
        onPinValidated: (result) => onPidRetrieved(result as List<Attribute>),
        onPinError: onRetrievePidFailed,
      ),
    );
  }
}
