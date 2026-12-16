import 'dart:async';

import 'package:fimber/fimber.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:material_ui/material_ui.dart';
import 'package:url_launcher/url_launcher.dart';

import '../../../environment.dart';
import '../../data/service/navigation_service.dart';
import '../../domain/model/bloc/error_state.dart';
import '../../domain/model/navigation/navigation_request.dart';
import '../../domain/model/result/application_error.dart';
import '../../util/extension/build_context_extension.dart';
import '../../util/extension/navigator_state_extension.dart';
import '../../util/launch_util.dart';
import '../../wallet_assets.dart';
import '../../wallet_constants.dart';
import '../../wallet_core/error/core_error.dart';
import '../common/dialog/stop_digid_login_dialog.dart';
import '../common/page/generic_loading_page.dart';
import '../common/widget/button/animated_visibility_back_button.dart';
import '../common/widget/button/icon/close_icon_button.dart';
import '../common/widget/fake_paging_animated_switcher.dart';
import '../common/widget/text/title_text.dart';
import '../common/widget/utility/pin_validation_status_provider.dart';
import '../common/widget/utility/scroll_offset_provider.dart';
import '../common/widget/wallet_app_bar.dart';
import '../error/error_page.dart';
import '../mock_digid/mock_digid_screen.dart';
import 'bloc/renew_pid_bloc.dart';
import 'page/renew_pid_check_details_page.dart';
import 'page/renew_pid_confirm_pin_page.dart';
import 'page/renew_pid_confirm_pin_to_retrieve_page.dart';
import 'page/renew_pid_digid_mismatch_page.dart';
import 'page/renew_pid_digid_verified_page.dart';
import 'page/renew_pid_initial_page.dart';
import 'page/renew_pid_login_cancelled_page.dart';
import 'page/renew_pid_stopped_page.dart';
import 'page/renew_pid_success_page.dart';
import 'renew_pid_stop_sheet.dart';

const _kOpeningDigidStateKey = Key('opening_digid');

class RenewPidScreen extends StatelessWidget {
  const RenewPidScreen({super.key});

  @override
  Widget build(BuildContext context) {
    return ScrollOffsetProvider(
      child: BlocListener<RenewPidBloc, RenewPidState>(
        listener: (BuildContext context, RenewPidState state) {
          context.read<ScrollOffset>().reset(); // Reset provided scrollOffset between pages
          StopDigidLoginDialog.closeOpenDialog(context); // Close StopDigiD dialog in case of state changes
          if (state is RenewPidAwaitingDigidAuthentication) _loginWithDigid(context, state.authUrl);
        },
        child: PinValidationStatusProvider(
          builder: (context) => Scaffold(
            appBar: _buildAppBar(context),
            body: _buildBody(context),
          ),
        ),
      ),
    );
  }

  PreferredSizeWidget _buildAppBar(BuildContext context) {
    final state = context.watch<RenewPidBloc>().state;
    return WalletAppBar(
      leading: state.canGoBack
          ? AnimatedVisibilityBackButton(
              key: ValueKey(state.runtimeType),
              visible: !context.watch<PinValidationStatus>().isInProgress,
              onPressed: () => _onBackPressed(context),
            )
          : null,
      automaticallyImplyLeading: false,
      actions: [
        if (_showCloseButton(state)) CloseIconButton(onPressed: () => _stopRenewPid(context)),
      ],
      title: _buildTitle(context, state),
      progress: state.stepperProgress,
    );
  }

  Widget _buildTitle(BuildContext context, RenewPidState state) {
    String title;
    switch (state) {
      case RenewPidInitial():
        title = context.l10n.renewPidIntroPageTitle;
      case RenewPidCheckData():
        title = context.l10n.renewPidCheckDetailsPageTitle;
      case RenewPidSuccess():
        title = context.l10n.renewPidSuccessPageTitle;
      case RenewPidError(:final error):
        title = ErrorPage.titleFromError(context, error);
      case RenewPidConfirmPin():
      case RenewPidConfirmPinToRetrieve():
      case RenewPidLoadingDigidUrl():
      case RenewPidAwaitingDigidAuthentication():
      case RenewPidVerifyingDigidAuthentication():
      case RenewPidUpdatingCards():
        return const SizedBox.shrink();
      case RenewPidDigidLoginCancelled():
        title = context.l10n.renewPidDigidLoginCancelledTitle;
      case RenewPidDigidMismatch():
        title = context.l10n.renewPidDigidMismatchPageTitle;
      case RenewPidDigidVerified():
        title = context.l10n.renewPidDigidVerifiedPageTitle;
      case RenewPidStopped():
        title = context.l10n.renewPidStoppedTitle;
    }
    return TitleText(title);
  }

  Widget _buildBody(BuildContext context) {
    return BlocBuilder<RenewPidBloc, RenewPidState>(
      builder: (context, state) {
        final Widget result = switch (state) {
          RenewPidInitial() => _buildInitialPage(context),
          RenewPidLoadingDigidUrl() => _buildLoadingDigidUrlPage(context),
          RenewPidAwaitingDigidAuthentication() => _buildAwaitingDigidAuthenticationPage(context),
          RenewPidVerifyingDigidAuthentication() => _buildVerifyingDigidAuthenticationPage(context),
          RenewPidCheckData() => _buildCheckDataPage(context, state),
          RenewPidConfirmPinToRetrieve() => _buildConfirmPinToRetrievePage(context),
          RenewPidConfirmPin() => _buildConfirmPinPage(context, state),
          RenewPidUpdatingCards() => _buildUpdatingCardsPage(context),
          RenewPidSuccess() => _buildSuccessPage(context, state),
          RenewPidDigidMismatch() => _buildDigidMismatchPage(context),
          RenewPidDigidVerified() => _buildDigidVerifiedPage(context),
          RenewPidDigidLoginCancelled() => _buildDigidLoginCancelledPage(context),
          RenewPidStopped() => _buildStoppedPage(context),
          RenewPidError(:final error) => _buildErrorPage(context, error),
        };
        return PopScope(
          canPop: _canPop(state),
          child: FakePagingAnimatedSwitcher(
            animateBackwards: state.didGoBack,
            child: result,
          ),
          onPopInvokedWithResult: (didPop, result) {
            if (!didPop) _onPopInvoked(context, state);
          },
        );
      },
    );
  }

  Widget _buildInitialPage(BuildContext context) {
    return RenewPidInitialPage(
      onPrimaryPressed: () => context.bloc.add(const RenewPidLoginWithDigidClicked()),
      onSecondaryButtonPressed: _launchDigidWebsite,
    );
  }

  Widget _buildLoadingDigidUrlPage(BuildContext context) {
    return GenericLoadingPage(
      key: _kOpeningDigidStateKey,
      title: context.l10n.renewPidLoadingDigidUrlTitle,
      description: context.l10n.renewPidLoadingDigidUrlDescription,
      onCancel: () => _stopRenewPid(context),
      cancelCta: context.l10n.generalStop,
    );
  }

  Widget _buildAwaitingDigidAuthenticationPage(BuildContext context) {
    return GenericLoadingPage(
      key: _kOpeningDigidStateKey,
      title: context.l10n.renewPidOpeningDigidTitle,
      description: context.l10n.renewPidOpeningDigidDescription,
      contextImage: Image.asset(WalletAssets.logo_wallet, height: 64, width: 64),
      onCancel: () => _stopRenewPid(context),
      cancelCta: context.l10n.renewPidOpeningDigidStopCta,
      loadingIndicator: const SizedBox.shrink(),
    );
  }

  Widget _buildVerifyingDigidAuthenticationPage(BuildContext context) {
    return GenericLoadingPage(
      title: context.l10n.renewPidVerifyingDigidTitle,
      description: context.l10n.renewPidVerifyingDigidDescription,
      contextImage: Image.asset(WalletAssets.logo_wallet, height: 64, width: 64),
    );
  }

  Widget _buildCheckDataPage(BuildContext context, RenewPidCheckData state) {
    return RenewPidCheckDetailsPage(
      attributes: state.availableAttributes,
      onAcceptPressed: () => context.bloc.add(RenewPidAttributesConfirmed(state.availableAttributes)),
      onRejectPressed: () => context.bloc.add(const RenewPidAttributesRejected()),
    );
  }

  Widget _buildConfirmPinToRetrievePage(BuildContext context) {
    return RenewPidConfirmPinToRetrievePage(
      onPidRetrieved: (attributes) => context.bloc.add(RenewPidPidRetrieved(attributes)),
      onRetrievePidFailed: (BuildContext context, ErrorState state) => context.bloc.add(
        RenewPidPinConfirmationFailed(error: state.error),
      ),
    );
  }

  Widget _buildConfirmPinPage(BuildContext context, RenewPidConfirmPin state) {
    return RenewPidConfirmPinPage(
      onPidAccepted: (_) => context.bloc.add(RenewPidPinConfirmed()),
      onAcceptPidFailed: (BuildContext context, ErrorState state) => context.bloc.add(
        RenewPidPinConfirmationFailed(error: state.error),
      ),
    );
  }

  Widget _buildUpdatingCardsPage(BuildContext context) {
    return GenericLoadingPage(
      title: context.l10n.renewPidUpdatingCardsTitle,
      description: context.l10n.renewPidUpdatingCardsDescription,
    );
  }

  Widget _buildSuccessPage(BuildContext context, RenewPidSuccess state) {
    return RenewPidSuccessPage(
      cards: state.addedCards,
      onPrimaryPressed: () => Navigator.of(context).resetToDashboard(),
    );
  }

  Widget _buildDigidMismatchPage(BuildContext context) {
    return RenewPidDigidMismatchPage(
      onPrimaryPressed: () => context.bloc.add(const RenewPidRetryPressed()),
      onSecondaryButtonPressed: _launchDigidWebsite,
    );
  }

  Widget _buildDigidVerifiedPage(BuildContext context) {
    return RenewPidDigidVerifiedPage(
      onContinuePressed: () => context.bloc.add(const RenewPidContinueToPinPressed()),
      onStopPressed: () => _stopRenewPid(context),
    );
  }

  Widget _buildDigidLoginCancelledPage(BuildContext context) {
    return RenewPidLoginCancelledPage(
      onPrimaryPressed: () => context.bloc.add(const RenewPidRetryPressed()),
      onSecondaryButtonPressed: _launchDigidWebsite,
    );
  }

  Widget _buildStoppedPage(BuildContext context) {
    return RenewPidStoppedPage(onPrimaryPressed: () => Navigator.pop(context));
  }

  Widget _buildErrorPage(BuildContext context, ApplicationError error) {
    return ErrorPage.fromError(
      context,
      error,
      onPrimaryActionPressed: () => context.bloc.add(const RenewPidRetryPressed()),
      style: ErrorCtaStyle.retry,
    );
  }

  void _onPopInvoked(BuildContext context, RenewPidState state) {
    if (state.canGoBack) {
      _onBackPressed(context);
    } else {
      _stopRenewPid(context);
    }
  }

  /// Navigate back within the flow.
  void _onBackPressed(BuildContext context) {
    if (context.read<PinValidationStatus>().isInProgress) return;
    context.bloc.add(const RenewPidBackPressed());
  }

  /// Decide whether the user is allowed to pop the screen in the current state.
  /// When false the (os level) back gestures are disabled.
  bool _canPop(RenewPidState state) {
    switch (state) {
      case RenewPidInitial():
      case RenewPidSuccess():
      case RenewPidDigidLoginCancelled():
      case RenewPidError():
      case RenewPidDigidMismatch():
      case RenewPidStopped():
        return true;
      case RenewPidLoadingDigidUrl():
      case RenewPidAwaitingDigidAuthentication():
      case RenewPidVerifyingDigidAuthentication():
      case RenewPidDigidVerified():
      case RenewPidCheckData():
      case RenewPidConfirmPin():
      case RenewPidConfirmPinToRetrieve():
      case RenewPidUpdatingCards():
        return false;
    }
  }

  bool _showCloseButton(RenewPidState state) {
    switch (state) {
      case RenewPidAwaitingDigidAuthentication():
      case RenewPidDigidVerified():
      case RenewPidCheckData():
      case RenewPidConfirmPin():
      case RenewPidConfirmPinToRetrieve():
      case RenewPidSuccess():
      case RenewPidLoadingDigidUrl():
      case RenewPidVerifyingDigidAuthentication():
      case RenewPidUpdatingCards():
        return false;
      case RenewPidInitial():
      case RenewPidDigidLoginCancelled():
      case RenewPidError():
      case RenewPidDigidMismatch():
      case RenewPidStopped():
        return true;
    }
  }

  /// Stop the renew PID flow, this methods checks the current state to make
  /// sure the correct stop action (dialog/sheet/pop) will be executed.
  Future<void> _stopRenewPid(BuildContext context) async {
    final state = context.bloc.state;
    if (state is RenewPidAwaitingDigidAuthentication) {
      // This is a special case, for which we show the stop dialog
      unawaited(_showStopDigidLoginDialog(context));
    } else if (state is RenewPidStopped) {
      Navigator.pop(context);
    } else {
      if (await RenewPidStopSheet.show(context) && context.mounted) {
        context.bloc.add(const RenewPidStopPressed());
      }
    }
  }

  /// Show a stop login dialog, only shown when the app is in the [RenewPidAwaitingDigidAuthentication] state.
  /// When user confirms the stop action the login with DigiD session is aborted.
  Future<void> _showStopDigidLoginDialog(BuildContext context) async {
    if (context.bloc.state is! RenewPidAwaitingDigidAuthentication) return; // Sanity check to avoid race conditions.
    final cancelled = await StopDigidLoginDialog.show(context);
    if (cancelled && context.mounted) {
      context.bloc.add(
        RenewPidLoginWithDigidFailed(
          cancelledByUser: true,
          error: GenericError('aborted_by_user', sourceError: Exception('Login cancelled')),
        ),
      );
    }
  }

  /// Initiates the (external) DigiD login by launching the provided authUrl
  Future<void> _loginWithDigid(BuildContext context, String authUrl) async {
    if (Environment.mockRepositories) {
      await _performMockLogin(context);
    } else {
      try {
        await launchUrl(Uri.parse(authUrl), mode: LaunchMode.externalApplication);
      } catch (ex) {
        final error = GenericError('Failed to launch digid url', sourceError: ex);
        if (context.mounted) {
          context.bloc.add(RenewPidLaunchDigidUrlFailed(error: error));
        } else {
          Fimber.e('Failed to notify bloc', ex: error);
        }
      }
    }
  }

  /// Initiate the mock digid login and and trigger [PidRenewalNavigationRequest] on success
  Future<void> _performMockLogin(BuildContext context) async {
    assert(Environment.mockRepositories, 'Mock login is intended for mock builds only');
    final success = await MockDigidScreen.mockLogin(context);
    if (success && context.mounted) {
      await context.read<NavigationService>().handleNavigationRequest(NavigationRequest.pidRenewal('mock'));
    } else if (context.mounted) {
      context.bloc.add(
        const RenewPidLoginWithDigidFailed(
          error: RedirectUriError(redirectError: RedirectError.loginRequired, sourceError: 'mock'),
        ),
      );
    }
  }

  /// Launches the DigiD help page in the external browser
  void _launchDigidWebsite() => launchUrlStringCatching(kDigidWebsiteUrl, mode: LaunchMode.externalApplication);
}

extension _RenewPidScreenExtensions on BuildContext {
  RenewPidBloc get bloc => read<RenewPidBloc>();
}
