import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/feature/common/screen/placeholder_screen.dart';
import 'package:wallet/src/wallet_assets.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../test_util/golden_utils.dart';
import '../../../test_util/test_utils.dart';

void main() {
  group('widgets', () {
    testWidgets('should render headline and description in the placeholder screen', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const PlaceholderScreen(
          headline: 'H',
          description: 'D',
        ),
      );

      // Setup finders
      final headlineFinder = find.text('H', findRichText: true);
      final descriptionFinder = find.text('D', findRichText: true);

      // Verify all expected widgets show up once
      expect(headlineFinder, findsOneWidget);
      expect(descriptionFinder, findsOneWidget);
    });

    testWidgets('should show the generic placeholder on showGeneric', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) {
            return TextButton(
              child: const Text('generic'),
              onPressed: () => PlaceholderScreen.showGeneric(context, secured: false),
            );
          },
        ),
      );
      await tester.tap(find.text('generic', findRichText: true));
      await tester.pumpAndSettle();

      final l10n = await TestUtils.englishLocalizations;

      // Expect generic placeholder copy
      expect(find.text(l10n.placeholderScreenHeadline, findRichText: true), findsAtLeast(1));
      expect(find.text(l10n.placeholderScreenGenericDescription, findRichText: true), findsOneWidget);
    });

    testWidgets('should show the contract placeholder on showContract', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) {
            return TextButton(
              child: const Text('contract'),
              onPressed: () => PlaceholderScreen.showContract(context, secured: false),
            );
          },
        ),
      );
      await tester.tap(find.text('contract', findRichText: true));
      await tester.pumpAndSettle();

      final l10n = await TestUtils.englishLocalizations;

      // Expect generic placeholder copy
      expect(find.text(l10n.placeholderScreenHeadline, findRichText: true), findsAtLeast(1));
      expect(find.text(l10n.placeholderScreenContractDescription, findRichText: true), findsOneWidget);
    });
  });

  group('goldens', () {
    testGoldens('PlaceholderScreen - custom light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const PlaceholderScreen(
          headline: 'Custom Headline',
          description:
              'Custom Description that is long enough to wrap to multiple lines.\n\nAnd span over multiple paragraphs.',
          illustration: WalletAssets.svg_error_card_blocked,
        ),
      );
      await screenMatchesGolden('placeholder/custom.light');
    });

    testGoldens('PlaceholderScreen - custom - dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const PlaceholderScreen(
          headline: 'Custom Headline',
          description:
              'Custom Description that is long enough to wrap to multiple lines.\n\nAnd span over multiple paragraphs.',
          illustration: WalletAssets.svg_error_card_blocked,
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('placeholder/custom.dark.landscape');
    });

    testGoldens('PlaceholderScreen - showGeneric light', (tester) async {
      final l10n = await TestUtils.englishLocalizations;
      await tester.pumpWidgetWithAppWrapper(
        PlaceholderScreen(
          headline: l10n.placeholderScreenHeadline,
          description: l10n.placeholderScreenGenericDescription,
          illustration: WalletAssets.svg_blocked_final,
        ),
      );

      await screenMatchesGolden('placeholder/generic.light');
    });

    testGoldens('PlaceholderScreen - showContract light', (tester) async {
      final l10n = await TestUtils.englishLocalizations;
      await tester.pumpWidgetWithAppWrapper(
        PlaceholderScreen(
          headline: l10n.placeholderScreenHeadline,
          description: l10n.placeholderScreenContractDescription,
          illustration: WalletAssets.svg_signed,
        ),
      );

      await screenMatchesGolden('placeholder/contract.light');
    });
  });
}
