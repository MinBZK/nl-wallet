import 'package:material_ui/material_ui.dart';

import '../../../domain/model/attribute/attribute.dart';
import '../../../domain/model/organization.dart';
import '../../../util/extension/build_context_extension.dart';
import '../../../util/extension/string_extension.dart';
import '../../../wallet_assets.dart';
import '../../common/builder/request_detail_common_builders.dart';
import '../../common/screen/placeholder_screen.dart';
import '../../common/widget/attribute/data_attribute_row.dart';
import '../../common/widget/button/confirm/confirm_buttons.dart';
import '../../common/widget/button/list_button.dart';
import '../../common/widget/button/primary_button.dart';
import '../../common/widget/button/secondary_button.dart';
import '../../common/widget/policy/policy_row.dart';
import '../../common/widget/spacer/sliver_sized_box.dart';
import '../../common/widget/text/title_text.dart';
import '../../common/widget/wallet_scrollbar.dart';

class ConfirmAgreementPage extends StatelessWidget {
  final VoidCallback onDeclinePressed;
  final VoidCallback onAcceptPressed;
  final Organization relyingParty;
  final Organization trustProvider;
  final List<DataAttribute> requestedAttributes;

  const ConfirmAgreementPage({
    required this.onDeclinePressed,
    required this.onAcceptPressed,
    required this.relyingParty,
    required this.trustProvider,
    required this.requestedAttributes,
    super.key,
  });

  @override
  Widget build(BuildContext context) {
    return WalletScrollbar(
      child: CustomScrollView(
        scrollCacheExtent: context.screenReaderListCacheExtent,
        slivers: <Widget>[
          const SliverSizedBox(height: 8),
          SliverToBoxAdapter(child: _buildHeaderSection(context)),
          SliverList(delegate: _getDataAttributesDelegate()),
          const SliverSizedBox(height: 16),
          SliverToBoxAdapter(child: _buildDataIncorrectButton(context)),
          const SliverSizedBox(height: 16),
          SliverToBoxAdapter(
            child: PolicyRow(
              icon: Icons.security_outlined,
              title: context.l10n.generalPolicyDataIsSignature,
            ),
          ),
          SliverToBoxAdapter(
            child: RequestDetailCommonBuilders.buildPolicy(
              context,
              organization: relyingParty,
              side: DividerSide.bottom,
            ),
          ),
          const SliverSizedBox(height: 16),
          SliverToBoxAdapter(child: _buildTrustProvider(context)),
          const SliverToBoxAdapter(child: Divider(height: 32)),
          SliverFillRemaining(
            hasScrollBody: false,
            fillOverscroll: true,
            child: Container(
              alignment: Alignment.bottomCenter,
              child: ConfirmButtons(
                primaryButton: PrimaryButton(
                  key: const Key('acceptButton'),
                  onPressed: onAcceptPressed,
                  text: Text.rich(context.l10n.confirmAgreementPageConfirmCta.toTextSpan(context)),
                  icon: null,
                ),
                secondaryButton: SecondaryButton(
                  key: const Key('rejectButton'),
                  onPressed: onDeclinePressed,
                  icon: const Icon(Icons.block_flipped),
                  text: Text.rich(context.l10n.confirmAgreementPageCancelCta.toTextSpan(context)),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildHeaderSection(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 24),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Image.asset(
            WalletAssets.illustration_sign_2,
            fit: BoxFit.cover,
            width: double.infinity,
          ),
          const SizedBox(height: 32),
          TitleText(context.l10n.confirmAgreementPageTitle),
        ],
      ),
    );
  }

  SliverChildBuilderDelegate _getDataAttributesDelegate() {
    return SliverChildBuilderDelegate(
      (context, index) => Padding(
        padding: const EdgeInsets.symmetric(vertical: 8),
        child: DataAttributeRow(attribute: requestedAttributes[index]),
      ),
      childCount: requestedAttributes.length,
    );
  }

  Widget _buildDataIncorrectButton(BuildContext context) {
    return ListButton(
      onPressed: () => PlaceholderScreen.showGeneric(context),
      text: Text.rich(context.l10n.confirmAgreementPageDataIncorrectCta.toTextSpan(context)),
    );
  }

  Widget _buildTrustProvider(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 16),
      child: Row(
        children: [
          Expanded(
            child: Text(
              context.l10n.confirmAgreementPageSignProvider(trustProvider.displayName),
              style: context.textTheme.bodyLarge,
            ),
          ),
        ],
      ),
    );
  }
}
