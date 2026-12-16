import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/feature/common/page/terminal_page.dart';
import 'package:wallet/src/feature/common/widget/button/primary_button.dart';
import 'package:wallet/src/feature/common/widget/button/tertiary_button.dart';
import 'package:wallet/src/feature/common/widget/page_illustration.dart';
import 'package:wallet/src/wallet_assets.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../test_util/golden_utils.dart';

void main() {
  group('goldens', () {
    testGoldens('TerminalScreen - general error (uses old golden from .legacy factory) light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        TerminalPage(
          title: 'Title',
          description: 'Description',
          illustration: const PageIllustration(asset: WalletAssets.svg_digid),
          primaryButton: PrimaryButton(
            text: const Text('PRIMARY'),
            onPressed: () {},
            key: const Key('primaryButtonCta'),
          ),
          secondaryButton: TertiaryButton(
            text: const Text('SECONDARY'),
            icon: const Icon(Icons.arrow_outward_rounded),
            onPressed: () {},
            key: const Key('secondaryButtonCta'),
          ),
        ),
      );
      await screenMatchesGolden('terminal/legacy.light');
    });

    testGoldens('TerminalPage - 0 buttons light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const TerminalPage(
          title: 'Title',
          description: 'Description',
          illustration: PageIllustration(asset: WalletAssets.svg_digid),
        ),
      );
      await screenMatchesGolden('terminal/0_buttons.light');
    });

    testGoldens('TerminalPage - 1 button light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        TerminalPage(
          title: 'Title',
          description: 'Description',
          illustration: const PageIllustration(asset: WalletAssets.svg_digid),
          primaryButton: PrimaryButton(
            text: const Text('PRIMARY'),
            onPressed: () {},
          ),
        ),
      );
      await screenMatchesGolden('terminal/1_button.light');
    });

    testGoldens('TerminalPage - 2 buttons light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        TerminalPage(
          title: 'Title',
          description: 'Description',
          illustration: const PageIllustration(asset: WalletAssets.svg_digid),
          primaryButton: PrimaryButton(
            text: const Text('PRIMARY'),
            onPressed: () {},
          ),
          secondaryButton: TertiaryButton(
            text: const Text('SECONDARY'),
            onPressed: () {},
          ),
        ),
      );
      await screenMatchesGolden('terminal/2_buttons.light');
    });

    testGoldens('TerminalPage - 2 buttons - horizontal light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        TerminalPage(
          title: 'Title',
          description: 'Description',
          illustration: const PageIllustration(asset: WalletAssets.svg_digid),
          primaryButton: PrimaryButton(
            text: const Text('PRIMARY'),
            onPressed: () {},
          ),
          secondaryButton: TertiaryButton(
            text: const Text('SECONDARY'),
            onPressed: () {},
          ),
          preferVerticalButtonLayout: false,
        ),
      );
      await screenMatchesGolden('terminal/2_buttons_horizontal.light');
    });

    testGoldens('TerminalPage - 2 buttons - horizontal dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        TerminalPage(
          title: 'Title',
          description: 'Description',
          illustration: const PageIllustration(asset: WalletAssets.svg_digid),
          primaryButton: PrimaryButton(
            text: const Text('PRIMARY'),
            onPressed: () {},
          ),
          secondaryButton: TertiaryButton(
            text: const Text('SECONDARY'),
            onPressed: () {},
          ),
        ),
        brightness: .dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('terminal/2_buttons.dark.landscape');
    });
  });

  group('widgets', () {
    testWidgets('should render bullet points', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const TerminalPage(
          title: 'Title',
          description: 'Description',
          bulletPoints: ['First', 'Second'],
        ),
      );

      expect(find.text('First'), findsOneWidget);
      expect(find.text('Second'), findsOneWidget);
    });
  });
}
