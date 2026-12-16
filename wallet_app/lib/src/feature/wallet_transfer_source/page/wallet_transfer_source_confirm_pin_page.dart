import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:material_ui/material_ui.dart';

import '../../../domain/usecase/transfer/cancel_wallet_transfer_usecase.dart';
import '../../../domain/usecase/transfer/confirm_wallet_transfer_usecase.dart';
import '../../../util/extension/build_context_extension.dart';
import '../../common/widget/pin_header.dart';
import '../../pin/bloc/pin_bloc.dart';
import '../../pin/pin_page.dart';

class WalletTransferSourceConfirmPinPage extends StatelessWidget {
  /// Callback for when the correct pin is provided
  final OnPinValidatedCallback onPinConfirmed;

  /// Callback for when confirming pin fails with an unrecoverable error
  final OnPinErrorCallback onPinConfirmationFailed;

  /// When provided, replaces the default behaviour of the 'Forgot PIN?' button (in-page & dialog)
  final VoidCallback? onForgotPinPressed;

  @visibleForTesting
  final PinBloc? bloc;

  const WalletTransferSourceConfirmPinPage({
    required this.onPinConfirmed,
    required this.onPinConfirmationFailed,
    this.onForgotPinPressed,
    this.bloc,
    super.key,
  });

  @override
  Widget build(BuildContext context) {
    return BlocProvider<PinBloc>(
      create: (BuildContext context) => bloc ?? PinBloc(context.read<ConfirmWalletTransferUseCase>()),
      child: PinPage(
        headerBuilder: (context, attempts, isFinalRound) =>
            PinHeader(title: context.l10n.walletTransferSourceConfirmPinPageTitle),
        onPinValidated: onPinConfirmed,
        onPinError: onPinConfirmationFailed,
        onStateChanged: (context, state) {
          if (state is PinValidateTimeout) context.read<CancelWalletTransferUseCase>().invoke();
          if (state is PinValidateBlocked) context.read<CancelWalletTransferUseCase>().invoke();
          return false;
        },
        onForgotPinPressed: onForgotPinPressed,
      ),
    );
  }
}
