import 'package:clock/clock.dart';
import 'package:collection/collection.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/app_image_data.dart';
import 'package:wallet/src/domain/model/card/status/card_status.dart';
import 'package:wallet/src/feature/common/widget/button/tertiary_button.dart';
import 'package:wallet/src/feature/common/widget/card/card_holograph.dart';
import 'package:wallet/src/feature/common/widget/card/card_logo.dart';
import 'package:wallet/src/feature/common/widget/card/mock_card_background.dart';
import 'package:wallet/src/feature/common/widget/card/status/card_status_info_label.dart';
import 'package:wallet/src/feature/common/widget/card/wallet_card_item.dart';
import 'package:wallet/src/feature/common/widget/svg_or_image.dart';
import 'package:wallet/src/wallet_assets.dart';
import 'package:wallet_mock/mock.dart';

import '../../../../../wallet_app_test_widget.dart';
import '../../../../mocks/wallet_mock_data.dart';
import '../../../../test_util/golden_utils.dart';
import '../../../../test_util/test_utils.dart';

const _kLightTextColor = Color(0xFFFFFFFF);
const _kDarkTextColor = Color(0xFF152A62);

void _voidCallback() {}

/// This test also (indirectly) verifies:
/// [ShowDetailsCta], [CardLogo], [CardHolograph] and [CardStatusInfoLabel]
void main() {
  setUp(TestUtils.mockSensorsPlugin);

  group('goldens', () {
    testGoldens(
      'Card with simple rendering is rendered as expected light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          surfaceSize: const Size(328, 198),
          Builder(
            builder: (context) {
              return WalletCardItem.fromWalletCard(context, WalletMockData.simpleRenderingCard);
            },
          ),
        );
        await screenMatchesGolden('wallet_card_item/simple_rendering.light');
      },
    );

    testGoldens(
      'Cards adapt based on provided brightness light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const Column(
            spacing: 16,
            children: [
              WalletCardItem(
                title: 'Dark Card',
                subtitle: 'subtitle',
                background: MockCardBackground(attestationType: MockAttestationTypes.address),
                logo: CardLogo(logo: AppAssetImage(WalletAssets.logo_card_rijksoverheid)),
                textColor: _kLightTextColor,
                onPressed: _voidCallback,
              ),
              WalletCardItem(
                title: 'Light Card',
                subtitle: 'subtitle',
                background: MockCardBackground(attestationType: MockAttestationTypes.pid),
                logo: CardLogo(logo: AppAssetImage(WalletAssets.logo_card_rijksoverheid)),
                textColor: _kDarkTextColor,
                onPressed: _voidCallback,
              ),
            ],
          ),
          surfaceSize: const Size(330, 406),
        );
        await screenMatchesGolden('wallet_card_item/brightness.light');
      },
    );

    /// The max 50 char limit is not enforced in code. It's simply
    /// the maximum length we are currently using to verify the UI
    /// and is thus the max length we currently guarantee to support.
    testGoldens(
      'Card scales vertically with content light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const Column(
            spacing: 16,
            children: [
              WalletCardItem(
                title: '50 characters looooooong title is consider the max',
                subtitle: '50 characters loong subtitle is considered the max',
                background: MockCardBackground(attestationType: MockAttestationTypes.address),
                logo: CardLogo(logo: AppAssetImage(WalletAssets.logo_card_rijksoverheid)),
                textColor: _kLightTextColor,
                onPressed: _voidCallback,
              ),
              MediaQuery(
                data: MediaQueryData(textScaler: TextScaler.linear(3.2)),
                child: WalletCardItem(
                  title: '50 characters looooooong title is consider the max',
                  subtitle: '50 characters loong subtitle is considered the max',
                  background: MockCardBackground(attestationType: MockAttestationTypes.pid),
                  logo: CardLogo(logo: AppAssetImage(WalletAssets.logo_card_rijksoverheid)),
                  textColor: _kDarkTextColor,
                  onPressed: _voidCallback,
                ),
              ),
            ],
          ),
          surfaceSize: const Size(330, 1584),
        );
        await screenMatchesGolden('wallet_card_item/scaling.light');
      },
    );

    testGoldens(
      'Subtitles are rendered when provided light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const Column(
            spacing: 16,
            children: [
              WalletCardItem(
                title: 'TITLE',
                subtitle: 'SUBTITLE',
                textColor: _kDarkTextColor,
                background: MockCardBackground(attestationType: MockAttestationTypes.pid),
                logo: CardLogo(logo: AppAssetImage(WalletAssets.logo_card_rijksoverheid)),
                onPressed: _voidCallback,
              ),
              WalletCardItem(
                title: 'TITLE',
                subtitle: 'SUBTITLE',
                textColor: _kDarkTextColor,
                onPressed: _voidCallback,
                background: MockCardBackground(attestationType: MockAttestationTypes.pid),
              ),
              WalletCardItem(
                title: 'TITLE - NO SUBTITLE',
                textColor: _kDarkTextColor,
                background: MockCardBackground(attestationType: MockAttestationTypes.pid),
                logo: CardLogo(logo: AppAssetImage(WalletAssets.logo_card_rijksoverheid)),
                onPressed: _voidCallback,
              ),
              WalletCardItem(
                title: 'TITLE - NO SHOW DETAILS',
                textColor: _kDarkTextColor,
                background: MockCardBackground(attestationType: MockAttestationTypes.pid),
                logo: CardLogo(logo: AppAssetImage(WalletAssets.logo_card_rijksoverheid)),
              ),
            ],
          ),
          surfaceSize: const Size(330, 824),
        );

        await screenMatchesGolden('wallet_card_item/content.light');
      },
    );

    testGoldens(
      'Status is rendered - light',
      (tester) async {
        await withClock(Clock.fixed(DateTime(2025, 1, 1)), () async {
          await tester.pumpWidgetWithAppWrapper(
            Builder(
              builder: (context) {
                return Column(
                  spacing: 16,
                  children: WalletMockData.cardStatusList
                      .mapIndexed(
                        (index, status) => WalletCardItem.fromWalletCard(
                          context,
                          WalletMockData.card.copyWith(status: status),
                          onPressed: index % 2 != 0 ? null : () => {},
                        ),
                      )
                      .toList(),
                );
              },
            ),
            surfaceSize: const Size(330, 1444),
          );

          await screenMatchesGolden('wallet_card_item/status.light');
        });
      },
    );

    testGoldens(
      'Status is rendered - dark',
      (tester) async {
        await withClock(Clock.fixed(DateTime(2025, 1, 1)), () async {
          await tester.pumpWidgetWithAppWrapper(
            brightness: Brightness.dark,
            Builder(
              builder: (context) {
                return Column(
                  spacing: 16,
                  children: WalletMockData.cardStatusList
                      .mapIndexed(
                        (index, status) => WalletCardItem.fromWalletCard(
                          context,
                          WalletMockData.card.copyWith(status: status),
                          onPressed: index % 2 != 0 ? null : () => {},
                        ),
                      )
                      .toList(),
                );
              },
            ),
            surfaceSize: const Size(330, 1444),
          );

          await screenMatchesGolden('wallet_card_item/status.dark');
        });
      },
    );

    testGoldens(
      'Status scaling is rendered light',
      (tester) async {
        await withClock(Clock.fixed(DateTime(2025, 1, 1)), () async {
          await tester.pumpWidgetWithAppWrapper(
            Builder(
              builder: (context) {
                return MediaQuery(
                  data: const MediaQueryData(textScaler: TextScaler.linear(2)),
                  child: Column(
                    spacing: 16,
                    children: WalletMockData.cardStatusList
                        .mapIndexed(
                          (index, status) => WalletCardItem.fromWalletCard(
                            context,
                            WalletMockData.card.copyWith(status: status),
                            onPressed: () => {},
                          ),
                        )
                        .toList(),
                  ),
                );
              },
            ),
            surfaceSize: const Size(330, 2200),
          );

          await screenMatchesGolden('wallet_card_item/status.scaling.light');
        });
      },
    );

    testGoldens(
      'Verify holograph is rendered as expected light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const WalletCardItem(
            title: 'Holograph',
            textColor: _kLightTextColor,
            background: MockCardBackground(attestationType: MockAttestationTypes.address),
            logo: CardLogo(logo: AppAssetImage(WalletAssets.logo_card_rijksoverheid)),
            holograph: CardHolograph(holograph: WalletAssets.svg_rijks_card_holo, brightness: Brightness.dark),
          ),
          surfaceSize: const Size(328, 198),
        );

        await screenMatchesGolden('wallet_card_item/holograph.light');
      },
    );
  });

  group('widgets', () {
    testWidgets('should show the title & subtitle', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        WalletCardItem(
          title: 'title',
          background: const SvgOrImage(asset: WalletAssets.svg_rijks_card_bg_dark),
          onPressed: () {},
          ctaAnimation: CtaAnimation.visible,
          logo: const SvgOrImage(asset: WalletAssets.logo_card_rijksoverheid),
          subtitle: 'subtitle1',
        ),
      );
      expect(find.text('title'), findsOneWidget);
      expect(find.text('subtitle1'), findsOneWidget);
    });

    testWidgets('should expose the footer as a separate, tappable button', (tester) async {
      var cardPressed = false;
      var footerPressed = false;
      await tester.pumpWidgetWithAppWrapper(
        WalletCardItem(
          title: 'title',
          onPressed: () => cardPressed = true,
          footer: TertiaryButton(text: const Text('footer'), onPressed: () => footerPressed = true),
        ),
      );

      // Skips the invisible copy that reserves the footer's height.
      final footer = find.text('footer').hitTestable();

      expect(tester.getSemantics(footer), isSemantics(label: 'footer', isButton: true));
      await tester.tap(footer);
      expect(footerPressed, isTrue);
      expect(cardPressed, isFalse);
    });

    testWidgets('should leave the subtitle and status uncovered by the footer at large text sizes', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) => WalletCardItem.fromWalletCard(
            context,
            WalletMockData.card.copyWith(status: CardStatusValidSoon(validFrom: WalletMockData.validFrom)),
            footer: const TertiaryButton(text: Text('footer'), onPressed: _voidCallback),
          ),
        ),
        textScaleSize: 2,
      );

      final footerTop = tester.getRect(find.byType(TertiaryButton).hitTestable()).top;

      expect(tester.getRect(find.text('Subtitle')).bottom, lessThanOrEqualTo(footerTop));
      // .last skips the Opacity copy in the card content that reserves the label's height.
      expect(tester.getRect(find.byType(CardStatusInfoLabel).last).bottom, lessThanOrEqualTo(footerTop));
    });

    testWidgets('should show the title and subtitle in the shuttle card', (tester) async {
      final testCard = WalletMockData.simpleRenderingCard;
      await tester.pumpWidgetWithAppWrapper(
        WalletCardItem.buildShuttleCard(
          const AlwaysStoppedAnimation(0),
          testCard,
        ),
      );

      expect(find.text(testCard.metadata.first.name), findsOneWidget);
      expect(find.text(testCard.metadata.first.rawSummary ?? ''), findsOneWidget);
    });
  });
}
