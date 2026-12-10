import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/feature/introduction/introduction_screen.dart';

import '../../../wallet_app_test_widget.dart';
import '../../test_extension/common_finders_extension.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/test_utils.dart';

/// Note: The page indicator placement misbehaves when rendering multiple instances of the [IntroductionScreen]
/// in the same golden. To verify it's normal placement the [page_1.stepper.light] test is added.
void main() {
  group('goldens', () {
    testGoldens('ltc12 Page 1 light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(const IntroductionScreen());
      await tester.pumpAndSettle();

      await screenMatchesGolden('page_1.light');
    });

    testGoldens('ltc12 Page 1 light - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(const IntroductionScreen(), surfaceSize: iphoneXSizeLandscape);
      await tester.pumpAndSettle();

      await screenMatchesGolden('page_1.light.landscape');
    });

    testGoldens('ltc12 Page 2 light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(const IntroductionScreen());
      await _skipPage(tester);

      await screenMatchesGolden('page_2.light');
    });

    testGoldens('ltc12 Page 3 light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IntroductionScreen(),
      );
      await _skipPage(tester);
      await _skipPage(tester);

      await screenMatchesGolden('page_3.light');
    });

    testGoldens('ltc12 Page 3 light - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IntroductionScreen(),
        surfaceSize: iphoneXSizeLandscape,
      );
      await _skipPage(tester);
      await _skipPage(tester);

      await screenMatchesGolden('page_3.light.landscape');
    });

    testGoldens('ltc12 Page 1 dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IntroductionScreen(),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('page_1.dark');
    });

    testGoldens('ltc12 Page 1 individual to render portrait and thus show stepper correctly light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(const IntroductionScreen());
      await screenMatchesGolden('page_1.stepper.light');
    });
  });

  group('widgets', () {
    testWidgets('ltc12 should show the title and description of page 1', (WidgetTester tester) async {
      await tester.pumpWidgetWithAppWrapper(const IntroductionScreen());

      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.introductionPage1Title), findsAtLeast(1));
      expect(find.text(l10n.introductionPage1Description), findsOneWidget);
    });

    testWidgets('ltc12 should initially show the pause icon on the play/pause button', (WidgetTester tester) async {
      await tester.pumpWidgetWithAppWrapper(const IntroductionScreen());

      expect(find.byIcon(Icons.pause_outlined), findsOneWidget);
    });

    testWidgets('ltc12 should show the play icon on the play/pause button after tapping it', (
      WidgetTester tester,
    ) async {
      await tester.pumpWidgetWithAppWrapper(const IntroductionScreen());

      await tester.tap(find.byIcon(Icons.pause_outlined));
      await tester.pumpAndSettle();

      expect(find.byIcon(Icons.play_arrow_rounded), findsOneWidget);
    });

    testWidgets('ltc12 should show the title and description of page 2', (WidgetTester tester) async {
      const Key key = Key('introduction');
      await tester.pumpWidgetWithAppWrapper(const IntroductionScreen(key: key));

      await _skipPage(tester);

      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.introductionPage2Title), findsAtLeast(1));
      expect(find.text(l10n.introductionPage2Description), findsOneWidget);
    });

    testWidgets('ltc12 should show the title and description of page 3', (WidgetTester tester) async {
      const Key key = Key('introduction');
      await tester.pumpWidgetWithAppWrapper(const IntroductionScreen(key: key));

      await _skipPage(tester);
      await _skipPage(tester);

      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.introductionPage3Title), findsAtLeast(1));
      expect(find.text(l10n.introductionPage3Description), findsOneWidget);
    });
  });
}

Future<void> _skipPage(WidgetTester tester) async {
  final l10n = await TestUtils.englishLocalizations;
  final finder = find.descendant(
    of: find.root,
    matching: find.text(l10n.introductionNextPageCta),
  );
  expect(finder, findsOneWidget);

  await tester.tap(finder);
  await tester.pumpAndSettle();
}
