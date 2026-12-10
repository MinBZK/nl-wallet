import 'dart:async';

import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:material_ui/material_ui.dart';

import '../../../domain/usecase/demo/is_demo_transfer_enabled_usecase.dart';
import '../../../domain/usecase/demo/set_demo_transfer_enabled_usecase.dart';
import '../../../util/extension/build_context_extension.dart';
import '../../../wallet_constants.dart';
import '../../common/widget/button/bottom_back_button.dart';
import '../../common/widget/paragraphed_list.dart';
import '../../common/widget/setting/switch_setting_row.dart';
import '../../common/widget/text/body_text.dart';
import '../../common/widget/text/title_text.dart';
import '../../common/widget/wallet_app_bar.dart';
import '../../common/widget/wallet_scrollbar.dart';

/// Lets the user choose which optional flows to try out in the demo version of the app.
class DemoSettingsScreen extends StatefulWidget {
  const DemoSettingsScreen({super.key});

  @override
  State<DemoSettingsScreen> createState() => _DemoSettingsScreenState();
}

class _DemoSettingsScreenState extends State<DemoSettingsScreen> {
  bool _enableTransfer = false;

  @override
  void initState() {
    super.initState();
    context.read<IsDemoTransferEnabledUseCase>().invoke().then((result) {
      final enabled = result.value;
      if (mounted && enabled != null) setState(() => _enableTransfer = enabled);
    });
  }

  void _onTransferChanged(bool enabled) {
    setState(() => _enableTransfer = enabled);
    unawaited(context.read<SetDemoTransferEnabledUseCase>().invoke(enabled: enabled));
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: WalletAppBar(title: TitleText(context.l10n.demoSettingsScreenTitle)),
      body: SafeArea(
        child: Column(
          children: [
            Expanded(
              child: WalletScrollbar(
                child: ListView(
                  children: [
                    Padding(
                      padding: kDefaultTitlePadding,
                      child: TitleText(context.l10n.demoSettingsScreenTitle),
                    ),
                    Padding(
                      padding: const EdgeInsets.only(left: 16, right: 16, bottom: 24),
                      child: BodyText(context.l10n.demoSettingsScreenDescription),
                    ),
                    const Divider(),
                    _buildTransferSection(context),
                    SwitchSettingRow(
                      label: Text(context.l10n.demoSettingsScreenTransferToggle),
                      value: _enableTransfer,
                      onChanged: _onTransferChanged,
                      dividerSide: .both,
                    ),
                    const SizedBox(height: 24),
                  ],
                ),
              ),
            ),
            const BottomBackButton(),
          ],
        ),
      ),
    );
  }

  Widget _buildTransferSection(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 24),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Semantics(
            header: true,
            child: Text(context.l10n.demoSettingsScreenTransferTitle, style: context.textTheme.titleMedium),
          ),
          const SizedBox(height: 8),
          ParagraphedList.splitContent(context.l10n.demoSettingsScreenTransferDescription),
        ],
      ),
    );
  }
}
