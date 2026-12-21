import 'dart:async';

import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:material_ui/material_ui.dart';

import '../../data/service/announcement_service.dart';
import '../../domain/model/flow_progress.dart';
import '../../domain/model/result/application_error.dart';
import '../../navigation/wallet_routes.dart';
import '../../util/extension/build_context_extension.dart';
import '../../wallet_assets.dart';
import '../../wallet_constants.dart';
import '../common/page/generic_loading_page.dart';
import '../common/page/terminal_page.dart';
import '../common/widget/button/animated_visibility_back_button.dart';
import '../common/widget/button/primary_button.dart';
import '../common/widget/button/tertiary_button.dart';
import '../common/widget/fake_paging_animated_switcher.dart';
import '../common/widget/page_illustration.dart';
import '../common/widget/text/title_text.dart';
import '../common/widget/utility/pin_validation_status_provider.dart';
import '../common/widget/utility/scroll_offset_provider.dart';
import '../common/widget/wallet_app_bar.dart';
import '../error/error_page.dart';
import '../error/error_screen.dart';
import '../pin/pin_setup_page.dart';
import '../pin_dialog/pin_confirmation_error_dialog.dart';
import '../pin_dialog/pin_validation_error_dialog.dart';
import 'bloc/change_pin_bloc.dart';
import 'page/enter_current_pin_page.dart';

const kTotalNrOfPages = 4;
const _kSelectNewPinPageKey = ValueKey('select_new_pin_page');
const _kConfirmNewPinPageKey = ValueKey('confirm_new_pin_page');

class ChangePinScreen extends StatelessWidget {
  const ChangePinScreen({super.key});

  @override
  Widget build(BuildContext context) {
    return ScrollOffsetProvider(
      child: PinValidationStatusProvider(
        builder: (context) => PopScope(
          canPop: !context.watch<PinValidationStatus>().isInProgress,
          child: Scaffold(
            appBar: WalletAppBar(
              title: _buildTitle(context),
              progress: _buildFlowProgress(context),
              leading: _buildLeading(context),
            ),
            key: const Key('changePinScreen'),
            body: SafeArea(
              child: BlocConsumer<ChangePinBloc, ChangePinState>(
                listener: _listenerForState,
                builder: _builderForState,
              ),
            ),
          ),
        ),
      ),
    );
  }

  Future<void> _listenerForState(BuildContext context, ChangePinState state) async {
    final bloc = context.bloc;
    unawaited(_runAnnouncements(context, state));
    switch (state) {
      case ChangePinError(:final error):
        ErrorScreen.show(context, error, secured: false, style: ErrorCtaStyle.retry);
      case ChangePinSelectNewPinFailed():
        await PinValidationErrorDialog.show(
          context,
          state.reason,
        ).then((_) => bloc.add(PinBackspacePressed()));
      case ChangePinConfirmNewPinFailed():
        await PinConfirmationErrorDialog.show(context, retryAllowed: state.retryAllowed).then((_) {
          bloc.add(state.retryAllowed ? PinBackspacePressed() : ChangePinRetryPressed());
        });
      default:
        break;
    }
  }

  Widget _builderForState(BuildContext context, ChangePinState state) {
    final Widget result = switch (state) {
      ChangePinInitial() => _buildEnterCurrentPinPage(context),
      ChangePinSelectNewPinInProgress() => _buildSelectNewPinPage(
        context,
        enteredDigits: state.enteredDigits,
      ),
      ChangePinSelectNewPinFailed() => _buildSelectNewPinPage(context, enteredDigits: kPinDigits),
      ChangePinConfirmNewPinInProgress() => _buildConfirmNewPinPage(
        context,
        enteredDigits: state.enteredDigits,
      ),
      ChangePinConfirmNewPinFailed() => _buildConfirmNewPinPage(context, enteredDigits: kPinDigits),
      ChangePinUpdating() => _buildChangePinUpdating(context),
      ChangePinCompleted() => _buildChangePinSuccess(context),
      ChangePinError(:final error) => _buildChangePinFailed(context, error),
    };
    return FakePagingAnimatedSwitcher(
      animateBackwards: state.didGoBack,
      child: result,
    );
  }

  FlowProgress? _buildFlowProgress(BuildContext context) {
    final state = context.watch<ChangePinBloc>().state;
    return switch (state) {
      ChangePinInitial() => const FlowProgress(currentStep: 1, totalSteps: kTotalNrOfPages),
      ChangePinSelectNewPinInProgress() => const FlowProgress(currentStep: 2, totalSteps: kTotalNrOfPages),
      ChangePinSelectNewPinFailed() => const FlowProgress(currentStep: 2, totalSteps: kTotalNrOfPages),
      ChangePinConfirmNewPinInProgress() => const FlowProgress(currentStep: 3, totalSteps: kTotalNrOfPages),
      ChangePinConfirmNewPinFailed() => const FlowProgress(currentStep: 3, totalSteps: kTotalNrOfPages),
      ChangePinUpdating() => const FlowProgress(currentStep: 3, totalSteps: kTotalNrOfPages),
      ChangePinCompleted() => const FlowProgress(currentStep: kTotalNrOfPages, totalSteps: kTotalNrOfPages),
      ChangePinError() => null,
    };
  }

  Widget _buildLeading(BuildContext context) {
    return BlocBuilder<ChangePinBloc, ChangePinState>(
      builder: (context, state) {
        final isUpdatingOrCompleted = state is ChangePinUpdating || state is ChangePinCompleted;
        final isValidatingPin = context.watch<PinValidationStatus>().isInProgress;
        return AnimatedVisibilityBackButton(
          visible: !isUpdatingOrCompleted && !isValidatingPin,
          onPressed: () {
            if (context.read<PinValidationStatus>().isInProgress) return;
            final isInitialOrCompleted = state is ChangePinInitial || state is ChangePinCompleted;
            if (isInitialOrCompleted) {
              Navigator.pop(context);
            } else {
              context.bloc.add(ChangePinBackPressed());
            }
          },
        );
      },
    );
  }

  Widget _buildEnterCurrentPinPage(BuildContext context) {
    return EnterCurrentPinPage(
      onPinValidated: (pin) => context.bloc.add(ChangePinCurrentPinValidated(pin)),
    );
  }

  Widget _buildSelectNewPinPage(BuildContext context, {required int enteredDigits}) {
    return PinSetupPage(
      key: _kSelectNewPinPageKey,
      title: context.l10n.changePinScreenSelectNewPinTitle,
      enteredDigits: enteredDigits,
      onKeyPressed: (digit) => context.bloc.add(PinDigitPressed(digit)),
      onBackspacePressed: () => context.bloc.add(PinBackspacePressed()),
      onBackspaceLongPressed: () => context.bloc.add(PinClearPressed()),
    );
  }

  Widget _buildConfirmNewPinPage(BuildContext context, {required int enteredDigits}) {
    return PinSetupPage(
      key: _kConfirmNewPinPageKey,
      title: context.l10n.changePinScreenConfirmNewPinTitle,
      enteredDigits: enteredDigits,
      onKeyPressed: (digit) => context.bloc.add(PinDigitPressed(digit)),
      onBackspacePressed: () => context.bloc.add(PinBackspacePressed()),
      onBackspaceLongPressed: () => context.bloc.add(PinClearPressed()),
    );
  }

  /// This is more a placeholder/fallback over anything else.
  /// Whenever the user is hit with a [ChangePinError] or [ChangePinNetworkError]
  /// this is built, but the listener should trigger the [ErrorScreen] while the bloc resets
  /// the flow so the user can try again. That said, to be complete we need to build something
  /// in this state, hence this method is kept around.
  Widget _buildChangePinFailed(BuildContext context, ApplicationError error) {
    return ErrorPage.fromError(
      context,
      error,
      style: ErrorCtaStyle.retry,
      onPrimaryActionPressed: () => context.bloc.add(ChangePinRetryPressed()),
    );
  }

  Widget _buildChangePinUpdating(BuildContext context) {
    return GenericLoadingPage(
      title: context.l10n.changePinScreenUpdatingTitle,
      description: context.l10n.changePinScreenUpdatingDescription,
    );
  }

  Widget _buildChangePinSuccess(BuildContext context) {
    return TerminalPage(
      title: context.l10n.changePinScreenSuccessTitle,
      description: context.l10n.changePinScreenSuccessDescription,
      illustration: const PageIllustration(asset: WalletAssets.svg_pin_set),
      primaryButton: PrimaryButton(
        text: Text(context.l10n.changePinScreenToOverviewCta),
        onPressed: () => Navigator.pushNamedAndRemoveUntil(
          context,
          WalletRoutes.dashboardRoute,
          ModalRoute.withName(WalletRoutes.splashRoute),
        ),
        key: const Key('primaryButtonCta'),
      ),
      secondaryButton: TertiaryButton(
        text: Text(context.l10n.changePinScreenToSettingsCta),
        onPressed: () => Navigator.pop(context),
        key: const Key('secondaryButtonCta'),
      ),
    );
  }

  Future<void> _runAnnouncements(BuildContext context, ChangePinState state) async {
    final AnnouncementService announcementService = context.read();
    if (!announcementService.announcementsEnabled) return; // Early return optimization
    final l10n = context.l10n;
    await Future.delayed(kDefaultAnnouncementDelay);

    if (state is ChangePinSelectNewPinInProgress) {
      if (state.afterBackspacePressed) {
        await announcementService.announceEnteredDigits(l10n, state.enteredDigits);
      } else if (state.enteredDigits > 0 && state.enteredDigits < kPinDigits) {
        await announcementService.announceEnteredDigits(l10n, state.enteredDigits);
      }
    }
    if (state is ChangePinConfirmNewPinInProgress) {
      if (state.afterBackspacePressed) {
        await announcementService.announceEnteredDigits(l10n, state.enteredDigits);
      } else if (state.enteredDigits == 0) {
        await announcementService.announce(l10n.setupSecurityScreenWCAGPinChosenAnnouncement);
      } else if (state.enteredDigits > 0 && state.enteredDigits < kPinDigits) {
        await announcementService.announceEnteredDigits(l10n, state.enteredDigits);
      }
    }
  }

  Widget _buildTitle(BuildContext context) {
    final state = context.watch<ChangePinBloc>().state;
    switch (state) {
      case ChangePinCompleted():
        return TitleText(context.l10n.changePinScreenSuccessTitle);
      case ChangePinInitial():
      case ChangePinSelectNewPinInProgress():
      case ChangePinSelectNewPinFailed():
      case ChangePinConfirmNewPinInProgress():
      case ChangePinConfirmNewPinFailed():
      case ChangePinUpdating():
      case ChangePinError():
        return const TitleText('');
    }
  }
}

extension _ChangePinScreenExtensions on BuildContext {
  ChangePinBloc get bloc => read<ChangePinBloc>();
}
