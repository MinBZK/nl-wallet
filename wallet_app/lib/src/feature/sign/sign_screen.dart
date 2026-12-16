import 'package:fimber/fimber.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:material_ui/material_ui.dart';

import '../../domain/model/attribute/attribute.dart';
import '../../navigation/wallet_routes.dart';
import '../../util/cast_util.dart';
import '../../util/extension/build_context_extension.dart';
import '../../util/extension/string_extension.dart';
import '../common/screen/placeholder_screen.dart';
import '../common/sheet/confirm_action_sheet.dart';
import '../common/widget/button/animated_visibility_back_button.dart';
import '../common/widget/button/animated_visibility_close_button.dart';
import '../common/widget/centered_loading_indicator.dart';
import '../common/widget/fake_paging_animated_switcher.dart';
import '../common/widget/utility/pin_validation_status_provider.dart';
import '../common/widget/wallet_app_bar.dart';
import '../error/error_page.dart';
import '../organization/approve/organization_approve_page.dart';
import '../organization/detail/organization_detail_screen.dart';
import 'argument/sign_screen_argument.dart';
import 'bloc/sign_bloc.dart';
import 'page/check_agreement_page.dart';
import 'page/confirm_agreement_page.dart';
import 'page/sign_confirm_pin_page.dart';
import 'page/sign_stopped_page.dart';
import 'page/sign_success_page.dart';

class SignScreen extends StatelessWidget {
  static SignScreenArgument getArgument(RouteSettings settings) {
    final args = settings.arguments;
    try {
      return tryCast<SignScreenArgument>(args) ?? SignScreenArgument.fromJson(args! as Map<String, dynamic>);
    } catch (exception, stacktrace) {
      Fimber.e('Failed to decode $args', ex: exception, stacktrace: stacktrace);
      throw UnsupportedError('Make sure to pass in [SignScreenArgument] when opening the SignScreen');
    }
  }

  const SignScreen({super.key});

  @override
  Widget build(BuildContext context) {
    final progress = context.watch<SignBloc>().state.stepperProgress;
    return PinValidationStatusProvider(
      builder: (context) => Scaffold(
        appBar: WalletAppBar(
          leading: _buildBackButton(context),
          automaticallyImplyLeading: false,
          title: Text.rich(context.l10n.signScreenTitle.toTextSpan(context)),
          actions: [
            AnimatedVisibilityCloseButton(
              visible: !context.watch<PinValidationStatus>().isInProgress,
              onPressed: () => _stopSigning(context),
            ),
          ],
          progress: progress,
        ),
        body: PopScope(
          canPop: false,
          onPopInvokedWithResult: (didPop, result) {
            if (didPop) {
              return;
            }
            final bloc = context.read<SignBloc>();
            if (bloc.state.canGoBack) {
              _onBackPressed(context);
            } else {
              _stopSigning(context);
            }
          },
          child: SafeArea(
            child: _buildPage(),
          ),
        ),
      ),
    );
  }

  Widget? _buildBackButton(BuildContext context) {
    final state = context.watch<SignBloc>().state;
    if (!state.canGoBack) return null;
    return AnimatedVisibilityBackButton(
      key: ValueKey(state.runtimeType),
      visible: !context.watch<PinValidationStatus>().isInProgress,
      onPressed: () => _onBackPressed(context),
    );
  }

  /// Navigate back within the flow.
  void _onBackPressed(BuildContext context) {
    if (context.read<PinValidationStatus>().isInProgress) return;
    context.read<SignBloc>().add(const SignBackPressed());
  }

  Widget _buildPage() {
    return BlocBuilder<SignBloc, SignState>(
      builder: (context, state) {
        final Widget result = switch (state) {
          SignLoadInProgress() => _buildLoading(),
          SignCheckOrganization() => _buildCheckOrganization(context, state),
          SignCheckAgreement() => _buildCheckAgreement(context, state),
          SignConfirmAgreement() => _buildConfirmAgreement(context, state),
          SignConfirmPin() => _buildConfirmPin(context, state),
          SignError() => _buildError(context),
          SignStopped() => _buildStopped(context, state),
          SignSuccess() => _buildSuccess(context, state),
        };
        return FakePagingAnimatedSwitcher(
          animateBackwards: state.didGoBack,
          animate: !_shouldSkipPagingAnimation(state),
          child: result,
        );
      },
    );
  }

  Widget _buildLoading() => const CenteredLoadingIndicator();

  Widget _buildError(BuildContext context) => ErrorPage.generic(context, style: .close);

  Widget _buildCheckOrganization(BuildContext context, SignCheckOrganization state) {
    return OrganizationApprovePage(
      onDeclinePressed: () => _stopSigning(context),
      onAcceptPressed: () => context.read<SignBloc>().add(const SignOrganizationApproved()),
      organization: state.relyingParty,
      purpose: ApprovalPurpose.sign,
      onShowDetailsPressed: () {
        OrganizationDetailScreen.showPreloaded(
          context,
          state.relyingParty,
          sharedDataWithOrganizationBefore: false,
        );
      },
    );
  }

  Widget _buildCheckAgreement(BuildContext context, SignCheckAgreement state) {
    return CheckAgreementPage(
      onDecline: () => _stopSigning(context),
      onAccept: () => context.read<SignBloc>().add(const SignAgreementChecked()),
      organization: state.relyingParty,
      trustProvider: state.trustProvider,
      document: state.document,
    );
  }

  Widget _buildConfirmAgreement(BuildContext context, SignConfirmAgreement state) {
    if (state.requestedAttributes.any((attribute) => attribute is! DataAttribute)) {
      throw UnimplementedError('Not supported, mocks are solely based on data in PID atm.');
    }
    return ConfirmAgreementPage(
      requestedAttributes: state.requestedAttributes.whereType<DataAttribute>().toList(),
      relyingParty: state.relyingParty,
      trustProvider: state.trustProvider,
      onDeclinePressed: () => _stopSigning(context),
      onAcceptPressed: () => context.read<SignBloc>().add(const SignAgreementApproved()),
    );
  }

  Widget _buildConfirmPin(BuildContext context, SignConfirmPin state) {
    return SignConfirmPinPage(
      onPinValidated: (_) => context.read<SignBloc>().add(const SignPinConfirmed()),
    );
  }

  Widget _buildStopped(BuildContext context, SignStopped state) {
    return SignStoppedPage(
      onClosePressed: () => Navigator.pop(context),
      onGiveFeedbackPressed: () => PlaceholderScreen.showGeneric(context),
    );
  }

  Widget _buildSuccess(BuildContext context, SignSuccess state) {
    return SignSuccessPage(
      organizationName: state.relyingParty.displayName,
      onClosePressed: () => Navigator.pop(context),
      onHistoryPressed: () => Navigator.restorablePushNamed(
        context,
        WalletRoutes.walletHistoryRoute,
      ),
    );
  }

  Future<void> _stopSigning(BuildContext context) async {
    if (context.read<PinValidationStatus>().isInProgress) return;
    final bloc = context.read<SignBloc>();
    if (bloc.state.showStopConfirmation) {
      final stopped = await ConfirmActionSheet.show(
        context,
        title: context.l10n.signScreenCancelSheetTitle,
        description: context.l10n.signScreenCancelSheetDescription,
        confirmButton: ConfirmSheetButtonStyle(
          cta: context.l10n.signScreenCancelSheetPositiveCta,
          color: context.colorScheme.error,
        ),
        cancelButton: ConfirmSheetButtonStyle(cta: context.l10n.signScreenCancelSheetNegativeCta),
      );
      if (stopped) bloc.add(const SignStopRequested());
    } else {
      Navigator.pop(context);
    }
  }

  bool _shouldSkipPagingAnimation(SignState state) => !state.didGoBack && state is SignCheckOrganization;
}
