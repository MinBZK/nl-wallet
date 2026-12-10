import 'dart:ui';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/domain/model/card/status/card_status.dart';
import 'package:wallet/src/feature/common/widget/card/shared_attributes_card.dart';

import '../../../../../wallet_app_test_widget.dart';
import '../../../../mocks/wallet_mock_data.dart';
import '../../../../test_util/golden_utils.dart';
import '../../../../test_util/test_utils.dart';

const _defaultTestSurfaceSize = Size(328, 206);
const _expiredFooterTestSurfaceSize = Size(328, 243);
const _largeTestSurfaceSize = Size(328, 261);
const _extraLargeTestSurfaceSize = Size(328, 316);
const _noCtaTestSurfaceSize = Size(328, 140);

void main() {
  group('widgets', () {
    testWidgets('should show the card title', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        SharedAttributesCard(card: WalletMockData.card, attributes: WalletMockData.card.attributes),
      );

      // Check if the card title is shown
      final titleFinder = find.textContaining(WalletMockData.card.title.testValue);

      expect(titleFinder, findsOneWidget);
    });

    testWidgets('should include the correct shared attributes count in the card title', (tester) async {
      final sharedAttributes = [
        WalletMockData.textDataAttribute,
        WalletMockData.textDataAttribute,
        WalletMockData.textDataAttribute,
        WalletMockData.textDataAttribute,
        WalletMockData.textDataAttribute,
      ];
      await tester.pumpWidgetWithAppWrapper(
        SharedAttributesCard(card: WalletMockData.card, attributes: sharedAttributes),
      );

      // Check if the card title includes the correct amount
      final titleFinder = find.textContaining(sharedAttributes.length.toString());

      expect(titleFinder, findsOneWidget);
    });

    testWidgets('should show the shared attribute titles', (tester) async {
      final sharedAttributes = [
        DataAttribute.untranslated(
          key: 'key1',
          label: 'First label',
          value: const StringValue('Value1'),
        ),
        DataAttribute.untranslated(
          key: 'key2',
          label: 'Second label',
          value: const StringValue('Value2'),
        ),
      ];
      await tester.pumpWidgetWithAppWrapper(
        SharedAttributesCard(card: WalletMockData.card, attributes: sharedAttributes),
      );

      // Check if the attribute labels are shown
      for (final attribute in sharedAttributes) {
        final attributeFinder = find.text(attribute.label.testValue);
        expect(attributeFinder, findsOneWidget);
      }
    });

    testWidgets('should validate click listener', (tester) async {
      bool listenerTriggered = false;
      await tester.pumpWidgetWithAppWrapper(
        SharedAttributesCard(
          card: WalletMockData.card,
          attributes: WalletMockData.card.attributes,
          onPressed: () => listenerTriggered = true,
        ),
      );

      // Tap the arrow icon
      final arrowFinder = find.bySubtype<Icon>();
      await tester.tap(arrowFinder);

      // Validate the onTap listener was called
      expect(listenerTriggered, isTrue);
    });

    testWidgets('should expose the card as a single named button, without a nested unnamed View button', (
      tester,
    ) async {
      final semanticsHandle = tester.ensureSemantics();
      final l10n = await TestUtils.englishLocalizations;
      await tester.pumpWidgetWithAppWrapper(
        SharedAttributesCard(
          card: WalletMockData.card,
          attributes: WalletMockData.card.attributes,
          onPressed: () {},
        ),
      );

      final buttonFinder = find.semantics.byFlag(SemanticsFlag.isButton);

      expect(buttonFinder, findsOne);
      final button = buttonFinder.evaluate().single;
      expect(button, isSemantics(isButton: true, isFocusable: true, hasTapAction: true));
      expect(button.label, startsWith(l10n.sharedAttributesCardTitle(WalletMockData.card.title.testValue, 1)));
      expect(button.label, endsWith(l10n.sharedAttributesCardCtaSemanticsLabel(WalletMockData.card.title.testValue)));
      semanticsHandle.dispose();
    });

    testWidgets('should hide the View call-to-action when showCta is false', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        SharedAttributesCard(
          card: WalletMockData.card,
          attributes: WalletMockData.card.attributes,
          showCta: false,
        ),
      );

      // The View label and forward arrow should be absent.
      expect(find.byIcon(Icons.arrow_forward), findsNothing);
      // The card title and attributes should still render.
      expect(find.textContaining(WalletMockData.card.title.testValue), findsOneWidget);
    });
  });

  group('goldens', () {
    testGoldens(
      'shared attributes without CTA light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          surfaceSize: _noCtaTestSurfaceSize,
          Container(
            height: _noCtaTestSurfaceSize.height,
            width: _noCtaTestSurfaceSize.width,
            padding: const EdgeInsets.only(bottom: 8) /* to allow shadow to render */,
            child: SharedAttributesCard(
              card: WalletMockData.card,
              attributes: WalletMockData.card.attributes,
              showCta: false,
            ),
          ),
        );
        await screenMatchesGolden('shared_attributes/no_cta.light');
      },
    );

    testGoldens(
      'shared attributes without CTA dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          surfaceSize: _noCtaTestSurfaceSize,
          Container(
            height: _noCtaTestSurfaceSize.height,
            width: _noCtaTestSurfaceSize.width,
            padding: const EdgeInsets.only(bottom: 8),
            child: SharedAttributesCard(
              card: WalletMockData.card,
              attributes: WalletMockData.card.attributes,
              showCta: false,
            ),
          ),
          brightness: Brightness.dark,
        );
        await screenMatchesGolden('shared_attributes/no_cta.dark');
      },
    );

    testGoldens(
      'shared attributes with simple rendering card light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          surfaceSize: _defaultTestSurfaceSize,
          Container(
            height: _defaultTestSurfaceSize.height,
            width: _defaultTestSurfaceSize.width,
            padding: const EdgeInsets.only(bottom: 8) /* to allow shadow to render */,
            child: SharedAttributesCard(
              card: WalletMockData.simpleRenderingCard,
              attributes: WalletMockData.simpleRenderingCard.attributes + WalletMockData.simpleRenderingCard.attributes,
              onPressed: () {},
            ),
          ),
        );
        await screenMatchesGolden('shared_attributes/simple.light');
      },
    );

    testGoldens(
      'shared attributes with mock rendering card dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          surfaceSize: _defaultTestSurfaceSize,
          Container(
            height: _defaultTestSurfaceSize.height,
            width: _defaultTestSurfaceSize.width,
            padding: const EdgeInsets.only(bottom: 8) /* to allow shadow to render */,
            child: SharedAttributesCard(
              card: WalletMockData.card,
              attributes: WalletMockData.card.attributes,
              onPressed: () {},
            ),
          ),
          brightness: Brightness.dark,
        );
        await screenMatchesGolden('shared_attributes/mock.dark');
      },
    );

    testGoldens(
      'shared attributes with expired footer light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          surfaceSize: _expiredFooterTestSurfaceSize,
          Container(
            height: _expiredFooterTestSurfaceSize.height,
            width: _expiredFooterTestSurfaceSize.width,
            padding: const EdgeInsets.only(bottom: 8) /* to allow shadow to render */,
            child: SharedAttributesCard(
              card: WalletMockData.cardWithStatus(
                CardStatusExpired(validUntil: WalletMockData.validUntil),
              ),
              attributes: WalletMockData.card.attributes,
              onPressed: () {},
            ),
          ),
        );
        await screenMatchesGolden('shared_attributes/expired_footer.light');
      },
    );

    testGoldens(
      'shared attributes with expired footer - focused dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          surfaceSize: _expiredFooterTestSurfaceSize,
          Container(
            height: _expiredFooterTestSurfaceSize.height,
            width: _expiredFooterTestSurfaceSize.width,
            padding: const EdgeInsets.only(bottom: 8) /* to allow shadow to render */,
            child: SharedAttributesCard(
              card: WalletMockData.cardWithStatus(
                CardStatusExpired(validUntil: WalletMockData.validUntil),
              ),
              attributes: WalletMockData.card.attributes,
              onPressed: () {},
            ),
          ),
          brightness: Brightness.dark,
        );
        await tester.sendKeyEvent(LogicalKeyboardKey.tab);
        await tester.pumpAndSettle();

        await screenMatchesGolden('shared_attributes/expired_footer.dark.focused');
      },
    );

    testGoldens(
      'shared attributes with expired footer dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          surfaceSize: _expiredFooterTestSurfaceSize,
          Container(
            height: _expiredFooterTestSurfaceSize.height,
            width: _expiredFooterTestSurfaceSize.width,
            padding: const EdgeInsets.only(bottom: 8) /* to allow shadow to render */,
            child: SharedAttributesCard(
              card: WalletMockData.cardWithStatus(
                CardStatusExpired(validUntil: WalletMockData.validUntil),
              ),
              attributes: WalletMockData.card.attributes,
              onPressed: () {},
              //showOutdatedFooter: true,
            ),
          ),
          brightness: Brightness.dark,
        );
        await screenMatchesGolden('shared_attributes/expired_footer.dark');
      },
    );

    testGoldens(
      'shared attributes with change card button and expired footer light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          surfaceSize: _extraLargeTestSurfaceSize,
          Container(
            height: _extraLargeTestSurfaceSize.height,
            width: _extraLargeTestSurfaceSize.width,
            padding: const EdgeInsets.only(bottom: 8) /* to allow shadow to render */,
            child: SharedAttributesCard(
              card: WalletMockData.cardWithStatus(
                CardStatusExpired(validUntil: WalletMockData.validUntil),
              ),
              attributes: WalletMockData.card.attributes,
              onPressed: () {},
              onChangeCardPressed: () {},
            ),
          ),
        );
        await screenMatchesGolden('shared_attributes/change_card_expired_footer.light');
      },
    );

    testGoldens(
      'shared attributes with undetermined footer light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          surfaceSize: _largeTestSurfaceSize,
          Container(
            height: _largeTestSurfaceSize.height,
            width: _largeTestSurfaceSize.width,
            padding: const EdgeInsets.only(bottom: 8) /* to allow shadow to render */,
            child: SharedAttributesCard(
              card: WalletMockData.cardWithStatus(
                const CardStatusUndetermined(),
              ),
              attributes: WalletMockData.card.attributes,
              onPressed: () {},
            ),
          ),
        );
        await screenMatchesGolden('shared_attributes/undetermined_footer.light');
      },
    );

    testGoldens(
      'shared attributes with change card button light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          surfaceSize: _largeTestSurfaceSize,
          Container(
            height: _largeTestSurfaceSize.height,
            width: _largeTestSurfaceSize.width,
            padding: const EdgeInsets.only(bottom: 8) /* to allow shadow to render */,
            child: SharedAttributesCard(
              card: WalletMockData.card,
              attributes: WalletMockData.card.attributes,
              onPressed: () {},
              onChangeCardPressed: () {},
            ),
          ),
        );
        await screenMatchesGolden('shared_attributes/change_card.light');
      },
    );

    testGoldens(
      'shared attributes with change card button dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          surfaceSize: _largeTestSurfaceSize,
          Container(
            height: _largeTestSurfaceSize.height,
            width: _largeTestSurfaceSize.width,
            padding: const EdgeInsets.only(bottom: 8),
            child: SharedAttributesCard(
              card: WalletMockData.card,
              attributes: WalletMockData.card.attributes,
              onPressed: () {},
              onChangeCardPressed: () {},
            ),
          ),
          brightness: Brightness.dark,
        );
        await screenMatchesGolden('shared_attributes/change_card.dark');
      },
    );

    testGoldens(
      'shared attributes with simple rendering card - focused light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          surfaceSize: _defaultTestSurfaceSize,
          Container(
            height: _defaultTestSurfaceSize.height,
            width: _defaultTestSurfaceSize.width,
            padding: const EdgeInsets.only(bottom: 8) /* to allow shadow to render */,
            child: SharedAttributesCard(
              card: WalletMockData.simpleRenderingCard,
              attributes: WalletMockData.simpleRenderingCard.attributes + WalletMockData.simpleRenderingCard.attributes,
              onPressed: () {},
            ),
          ),
        );
        await tester.sendKeyEvent(LogicalKeyboardKey.tab);
        await tester.pumpAndSettle();

        await screenMatchesGolden('shared_attributes/simple.light.focused');
      },
    );

    testGoldens(
      'shared attributes with change card button - focus on top section light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          surfaceSize: _largeTestSurfaceSize,
          Container(
            height: _largeTestSurfaceSize.height,
            width: _largeTestSurfaceSize.width,
            padding: const EdgeInsets.only(bottom: 8) /* to allow shadow to render */,
            child: SharedAttributesCard(
              card: WalletMockData.simpleRenderingCard,
              attributes: WalletMockData.simpleRenderingCard.attributes,
              onPressed: () {},
              onChangeCardPressed: () {},
            ),
          ),
        );
        await tester.sendKeyEvent(LogicalKeyboardKey.tab);
        await tester.pumpAndSettle();

        await screenMatchesGolden('shared_attributes/change_card.top.light.focused');
      },
    );

    testGoldens(
      'shared attributes with change card button - focus on bottom section light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          surfaceSize: _largeTestSurfaceSize,
          Container(
            height: _largeTestSurfaceSize.height,
            width: _largeTestSurfaceSize.width,
            padding: const EdgeInsets.only(bottom: 8) /* to allow shadow to render */,
            child: SharedAttributesCard(
              card: WalletMockData.simpleRenderingCard,
              attributes: WalletMockData.simpleRenderingCard.attributes,
              onPressed: () {},
              onChangeCardPressed: () {},
            ),
          ),
        );
        await tester.sendKeyEvent(LogicalKeyboardKey.tab);
        await tester.sendKeyEvent(LogicalKeyboardKey.tab);
        await tester.pumpAndSettle();

        await screenMatchesGolden('shared_attributes/change_card.bottom.light.focused');
      },
    );
  });
}
