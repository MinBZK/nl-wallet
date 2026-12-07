import 'package:material_ui/material_ui.dart';

import '../../../../util/extension/build_context_extension.dart';
import '../../../../util/extension/string_extension.dart';
import '../../../../wallet_assets.dart';
import '../../../common/page/terminal_page.dart';
import '../../../common/widget/button/primary_button.dart';
import '../../../common/widget/button/secondary_button.dart';
import '../../../common/widget/page_illustration.dart';

/// Shown after the user successfully authenticates with DigiD
class WalletPersonalizeDigidVerifiedPage extends StatelessWidget {
  final VoidCallback onContinuePressed;
  final VoidCallback onStopPressed;

  const WalletPersonalizeDigidVerifiedPage({
    required this.onContinuePressed,
    required this.onStopPressed,
    super.key,
  });

  @override
  Widget build(BuildContext context) {
    return TerminalPage(
      title: context.l10n.walletPersonalizeDigidVerifiedPageTitle,
      description: context.l10n.walletPersonalizeDigidVerifiedPageDescription,
      illustration: const PageIllustration(asset: WalletAssets.svg_pilot_version),
      primaryButton: PrimaryButton(
        onPressed: onContinuePressed,
        text: Text.rich(context.l10n.walletPersonalizeDigidVerifiedPageContinueCta.toTextSpan(context)),
      ),
      secondaryButton: SecondaryButton(
        onPressed: onStopPressed,
        text: Text.rich(context.l10n.walletPersonalizeDigidVerifiedPageStopCta.toTextSpan(context)),
        icon: const Icon(Icons.block_flipped),
      ),
    );
  }
}
