import 'package:fimber/fimber.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:material_ui/material_ui.dart';

import '../../domain/model/bloc/error_state.dart';
import '../../domain/model/result/application_error.dart';
import '../../domain/usecase/app/check_is_app_initialized_usecase.dart';
import '../../navigation/wallet_routes.dart';
import '../../util/extension/build_context_extension.dart';
import '../../util/helper/dialog_helper.dart';
import '../../wallet_assets.dart';
import '../common/dialog/stop_to_reset_pin_dialog.dart';
import '../common/page/generic_loading_page.dart';
import '../common/page/terminal_page.dart';
import '../common/sheet/error_details_sheet.dart';
import '../common/widget/button/animated_visibility_back_button.dart';
import '../common/widget/button/animated_visibility_close_button.dart';
import '../common/widget/button/primary_button.dart';
import '../common/widget/button/tertiary_button.dart';
import '../common/widget/fake_paging_animated_switcher.dart';
import '../common/widget/page_illustration.dart';
import '../common/widget/text/title_text.dart';
import '../common/widget/utility/pin_validation_status_provider.dart';
import '../common/widget/utility/scroll_offset_provider.dart';
import '../common/widget/wallet_app_bar.dart';
import '../error/error_page.dart';
import '../forgot_pin/forgot_pin_screen.dart';
import 'bloc/wallet_transfer_source_bloc.dart';
import 'page/wallet_transfer_source_confirm_pin_page.dart';
import 'page/wallet_transfer_source_transfer_success_page.dart';
import 'page/wallet_transfer_source_transferring_page.dart';
import 'widget/wallet_transfer_source_stop_sheet.dart';

class WalletTransferSourceScreen extends StatefulWidget {
  const WalletTransferSourceScreen({super.key});

  @override
  State<WalletTransferSourceScreen> createState() => _WalletTransferSourceScreenState();
}

class _WalletTransferSourceScreenState extends State<WalletTransferSourceScreen> {
  @override
  Widget build(BuildContext context) {
    return ScrollOffsetProvider(
      child: PinValidationStatusProvider(
        builder: (context) => Scaffold(
          appBar: WalletAppBar(
            title: _buildTitle(context),
            leading: _buildBackButton(context),
            automaticallyImplyLeading: false,
            actions: [
              _buildCloseButton(context),
            ],
            progress: context.bloc.state.stepperProgress,
          ),
          body: BlocConsumer<WalletTransferSourceBloc, WalletTransferSourceState>(
            listener: (context, state) {
              context.read<ScrollOffset>().reset(); // Rest the scrollOffset used by fading title on page transitions
              DialogHelper.dismissOpenDialogs(context); // Dismiss potentially open stop sheet on page transitions
            },
            builder: (context, state) {
              final Widget page = switch (state) {
                WalletTransferInitial() => _buildLoadingPage(context),
                WalletTransferLoading() => _buildLoadingPage(context),
                WalletTransferCancelling() => _buildCancellingPage(context),
                WalletTransferIntroduction() => _buildIntroductionPage(context),
                WalletTransferConfirmPin() => _buildConfirmPinPage(context),
                WalletTransferTransferring() => _buildTransferringPage(context),
                WalletTransferSuccess() => _buildSuccessPage(context),
                WalletTransferStopped() => _buildWalletStopped(context, state),
                WalletTransferError(:final error) => _buildErrorPage(context, error),
                WalletTransferFailed() => _buildFailedPage(context, state),
              };
              return FakePagingAnimatedSwitcher(
                animateBackwards: state.didGoBack,
                child: PopScope(
                  key: ValueKey(state.runtimeType),
                  canPop: _canPop(state),
                  onPopInvokedWithResult: (didPop, result) {
                    if (!didPop) _onPopInvoked(context, state);
                  },
                  child: page,
                ),
              );
            },
          ),
        ),
      ),
    );
  }

  Widget _buildLoadingPage(BuildContext context) {
    return GenericLoadingPage(
      title: context.l10n.walletTransferScreenLoadingTitle,
      description: context.l10n.walletTransferScreenLoadingDescription,
      onCancel: () => _showStopSheet(context),
    );
  }

  Widget _buildCancellingPage(BuildContext context) {
    return GenericLoadingPage(
      title: context.l10n.walletTransferScreenCancellingTitle,
      description: context.l10n.walletTransferScreenCancellingDescription,
    );
  }

  Widget _buildIntroductionPage(BuildContext context) {
    return TerminalPage(
      title: context.l10n.walletTransferSourceScreenIntroductionTitle,
      description: context.l10n.walletTransferSourceScreenIntroductionDescription,
      illustration: const PageIllustration(asset: WalletAssets.svg_move_source_confirm),
      primaryButton: PrimaryButton(
        text: Text(context.l10n.walletTransferSourceScreenIntroductionCta),
        onPressed: () => context.bloc.add(const WalletTransferAgreeEvent()),
        key: const Key('primaryButtonCta'),
      ),
      secondaryButton: TertiaryButton(
        text: Text(context.l10n.generalStop),
        icon: const Icon(Icons.block_flipped),
        onPressed: () => _showStopSheet(context),
        key: const Key('secondaryButtonCta'),
      ),
    );
  }

  Widget _buildConfirmPinPage(BuildContext context) {
    return WalletTransferSourceConfirmPinPage(
      onPinConfirmed: (_) => context.bloc.add(const WalletTransferPinConfirmedEvent()),
      onPinConfirmationFailed: (BuildContext context, ErrorState state) =>
          context.bloc.add(WalletTransferPinConfirmationFailed(state.error)),
      onForgotPinPressed: () => _showStopSheet(context, reason: .pinRecovery),
    );
  }

  Widget _buildTransferringPage(BuildContext context) {
    return WalletTransferSourceTransferringPage(
      onStopPressed: () => _showStopSheet(context),
    );
  }

  Widget _buildSuccessPage(BuildContext context) {
    return WalletTransferSourceTransferSuccessPage(
      onCtaPressed: () => _navigateToSplashScreen(context),
    );
  }

  Widget _buildWalletStopped(BuildContext context, WalletTransferStopped state) {
    switch (state.reason) {
      case WalletStopRequestReason.generic:
        return TerminalPage(
          title: context.l10n.walletTransferScreenStoppedTitle,
          description: context.l10n.walletTransferSourceScreenStoppedDescription,
          illustration: const PageIllustration(asset: WalletAssets.svg_stopped),
          primaryButton: PrimaryButton(
            text: Text(context.l10n.generalClose),
            icon: const Icon(Icons.close_outlined),
            onPressed: () => _closeTransferScreen(context),
            key: const Key('primaryButtonCta'),
          ),
        );

      case WalletStopRequestReason.pinRecovery:
        return TerminalPage(
          title: context.l10n.walletTransferScreenStoppedTitle,
          description: context.l10n.walletTransferSourceScreenStoppedForgotPinVariantDescription,
          illustration: const PageIllustration(asset: WalletAssets.svg_stopped),
          primaryButton: PrimaryButton(
            text: Text(context.l10n.walletTransferSourceScreenStoppedForgotPinCta),
            icon: const Icon(Icons.arrow_forward),
            onPressed: () => ForgotPinScreen.show(context),
            key: const Key('primaryButtonCta'),
          ),
          secondaryButton: TertiaryButton(
            text: Text(context.l10n.generalClose),
            icon: const Icon(Icons.close_outlined),
            onPressed: () => _closeTransferScreen(context),
            key: const Key('secondaryButtonCta'),
          ),
        );
    }
  }

  Widget _buildErrorPage(BuildContext context, ApplicationError error) {
    return ErrorPage.fromError(
      context,
      error,
      onPrimaryActionPressed: () => _closeTransferScreen(context),
      style: ErrorCtaStyle.close,
    );
  }

  Widget _buildFailedPage(BuildContext context, WalletTransferFailed state) {
    return TerminalPage(
      title: context.l10n.walletTransferScreenFailedTitle,
      description: context.l10n.walletTransferScreenFailedDescription,
      illustration: const PageIllustration(asset: WalletAssets.svg_error_general),
      // Because flipButtonOrder was true: primary ⇄ secondary.
      primaryButton: TertiaryButton(
        text: Text(context.l10n.generalShowDetailsCta),
        icon: const Icon(Icons.info_outline_rounded),
        onPressed: () => ErrorDetailsSheet.show(context, error: state.error),
        key: const Key('secondaryButtonCta'),
      ),
      secondaryButton: PrimaryButton(
        text: Text(context.l10n.generalClose),
        icon: const Icon(Icons.close),
        onPressed: () => _closeTransferScreen(context),
        key: const Key('primaryButtonCta'),
      ),
    );
  }

  Widget? _buildBackButton(BuildContext context) {
    final state = context.watch<WalletTransferSourceBloc>().state;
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
    context.bloc.add(const WalletTransferBackPressedEvent());
  }

  Widget _buildCloseButton(BuildContext context) {
    final state = context.watch<WalletTransferSourceBloc>().state;
    switch (state) {
      case WalletTransferInitial():
      case WalletTransferLoading():
      case WalletTransferIntroduction():
      case WalletTransferConfirmPin():
        return AnimatedVisibilityCloseButton(
          visible: !context.watch<PinValidationStatus>().isInProgress,
          onPressed: () => _showStopSheet(context),
        );
      case WalletTransferTransferring():
      case WalletTransferCancelling():
      case WalletTransferSuccess():
      case WalletTransferStopped():
      case WalletTransferError():
      case WalletTransferFailed():
        return const SizedBox.shrink();
    }
  }

  Future<void> _showStopSheet(BuildContext context, {WalletStopRequestReason reason = .generic}) async {
    if (context.read<PinValidationStatus>().isInProgress) return;
    bool stopConfirmed = false;
    switch (reason) {
      case WalletStopRequestReason.generic:
        stopConfirmed = await WalletTransferSourceStopSheet.show(context);
      case WalletStopRequestReason.pinRecovery:
        stopConfirmed = await StopToResetPinDialog.show(context, .transfer);
    }
    if (stopConfirmed && context.mounted) context.bloc.add(WalletTransferStopRequestedEvent(reason: reason));
  }

  Future<void> _closeTransferScreen(BuildContext context) async {
    // Sanity check to avoid race condition described in PVW-5095
    final initialized = await context.read<IsWalletInitializedUseCase>().invoke();
    if (!context.mounted) return;
    if (initialized) {
      Navigator.pop(context);
    } else {
      _navigateToSplashScreen(context);
    }
  }

  // Remove all routes and start splash route
  void _navigateToSplashScreen(BuildContext context) {
    Navigator.of(context).pushNamedAndRemoveUntil(
      WalletRoutes.splashRoute,
      ModalRoute.withName(WalletRoutes.splashRoute),
    );
  }

  bool _canPop(WalletTransferSourceState state) {
    return switch (state) {
      WalletTransferInitial() => true,
      WalletTransferStopped() => true,
      WalletTransferError() => true,
      WalletTransferFailed() => true,
      _ => false,
    };
  }

  void _onPopInvoked(BuildContext context, WalletTransferSourceState state) {
    switch (state) {
      case WalletTransferInitial():
      case WalletTransferLoading():
      case WalletTransferIntroduction():
      case WalletTransferTransferring():
        _showStopSheet(context);
      case WalletTransferConfirmPin():
        _onBackPressed(context);
      case WalletTransferSuccess():
        _navigateToSplashScreen(context);
      default:
        Fimber.d('Unhandled onPopInvoked for state: ${state.runtimeType}');
    }
  }

  Widget _buildTitle(BuildContext context) {
    final state = context.watch<WalletTransferSourceBloc>().state;
    return switch (state) {
      WalletTransferInitial() => const SizedBox.shrink(),
      WalletTransferLoading() => const SizedBox.shrink(),
      WalletTransferIntroduction() => TitleText(context.l10n.walletTransferSourceScreenIntroductionTitle),
      WalletTransferConfirmPin() => const SizedBox.shrink(),
      WalletTransferTransferring() => TitleText(context.l10n.walletTransferSourceScreenTransferringTitle),
      WalletTransferSuccess() => TitleText(context.l10n.walletTransferSourceScreenSuccessTitle),
      WalletTransferStopped() => TitleText(context.l10n.walletTransferScreenStoppedTitle),
      WalletTransferError(:final error) => TitleText(ErrorPage.titleFromError(context, error)),
      WalletTransferFailed() => TitleText(context.l10n.walletTransferScreenFailedTitle),
      WalletTransferCancelling() => const SizedBox.shrink(),
    };
  }
}

extension _WalletTransferSourceScreenExtension on BuildContext {
  WalletTransferSourceBloc get bloc => read();
}
